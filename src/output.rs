//! Delivery adapters. All work is done in memory before publishing one file.
pub use crate::step::StepLayout;
mod atlas;
pub(crate) use atlas::paint::material_maps;
mod reuse;
pub use reuse::MeshCache;
mod caps;
mod obj;
use obj::{arity, cell, obj, polygons};
mod glb;
use glb::glb;
mod assembly;
mod contact;
mod loops;
mod proximity;
mod seams;
mod seats;
use crate::{
    design::Point,
    eval::{Instance, Scene},
    mesh::{cross, dot, sampled, sub, Layout, Mesh, Resolution, Sampling},
    producer::Producer,
    step, Result,
};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::Arc,
};

pub const DEFAULT_SEGMENTS: usize = 160;
pub enum Format {
    Preview { segments: usize },
    Step,
    Glb { segments: usize },
    Obj { segments: usize },
    Stl { segments: usize },
}
/// A delivery may retain just one placed body of the evaluated assembly.
/// Selection never edits the design or removes an assembly fit check.
pub struct Target<'a> {
    source: &'a Scene,
    cache: Option<&'a mut MeshCache>,
    atlas: Option<usize>,
    only: Option<(usize, Box<Scene>)>,
}
impl<'a> From<&'a Scene> for Target<'a> {
    fn from(source: &'a Scene) -> Self {
        Self {
            source,
            cache: None,
            only: None,
            atlas: None,
        }
    }
}
impl<'a> Target<'a> {
    /// Use the exact path reported by inspect, including any site key.
    /// Compute chord resolution on the original assembly before selection.
    pub fn part(source: &'a Scene, path: &str) -> Result<Self> {
        let mut found = source
            .parts()
            .iter()
            .enumerate()
            .filter(|(_, p)| p.path == path);
        let (index, part) = found
            .next()
            .ok_or_else(|| format!("unknown part {path}. Use an exact part name from inspect."))?;
        if found.next().is_some() {
            return Err(format!("ambiguous part {path}"));
        }
        Ok(Self {
            source,
            atlas: None,
            cache: None,
            only: Some((index, Box::new(source.isolate(part)))),
        })
    }

    /// Reuse local samples from the last export in this editing session.
    /// Recheck assembly constraints and material attributes on every export.
    pub fn with_cache(mut self, cache: &'a mut MeshCache) -> Self {
        self.cache = Some(cache);
        self
    }

    /// Pack unique UV islands for mesh export, with four texels of padding per edge.
    pub fn with_atlas(mut self, size: usize) -> Result<Self> {
        if !(256..=16384).contains(&size) || !size.is_power_of_two() {
            return Err("atlas size must be a power of two from 256 to 16384".into());
        }
        self.atlas = Some(size);
        Ok(self)
    }

    fn scene(&self) -> &Scene {
        self.only.as_ref().map_or(self.source, |(_, s)| s)
    }

    fn build(
        &self,
        quality: Resolution,
        frames: &[bool],
        mode: Sampling,
        cache: Option<&mut MeshCache>,
    ) -> Result<Batch> {
        // Fit tolerances depend on both sides of the fit, their transforms
        // and the rounding performed by each format. Compact wires also need
        // their neighbors to make the same clearance decision as the assembly.
        if let Some((i, _)) = self.only.as_ref().filter(|(i, _)| {
            matches!(mode, Sampling::Assembly | Sampling::Lightweight)
                || !self.source.fits().is_empty()
                || (mode == Sampling::Compact
                    && quality.adaptive.is_some()
                    && matches!(&*self.source.parts()[*i].solid, crate::eval::Solid::Tube(_)))
        }) {
            let mut full = build(self.source, quality, frames, mode, cache)?;
            let mesh = full.shapes.swap_remove(full.indices[*i]);
            return Ok(Batch {
                print: full
                    .print
                    .remove(&full.indices[*i])
                    .map(|m| (0, m))
                    .into_iter()
                    .collect(),
                paint: BTreeMap::new(),
                refined: vec![full.refined[full.indices[*i]]],
                shapes: vec![mesh],
                indices: vec![0],
                adaptive_rounds: full.adaptive_rounds,
            });
        }
        build(self.scene(), quality, frames, mode, cache)
    }
}

pub fn encode<'a>(scene: impl Into<Target<'a>>, format: Format) -> Result<Vec<u8>> {
    encode_with_layout(scene, format, Layout::default())
}
/// Edit-oriented STEP topology. Some readers integrate across internal
/// spline knots. Use the ordinary STEP writer for independent mass checks.
pub fn encode_grouped_step<'a>(scene: impl Into<Target<'a>>) -> Result<Vec<u8>> {
    encode_step(scene, StepLayout::Grouped)
}

pub fn encode_step<'a>(scene: impl Into<Target<'a>>, layout: StepLayout) -> Result<Vec<u8>> {
    step::encode_with_layout(scene.into().scene(), layout)
}
pub fn encode_with_layout<'a>(
    scene: impl Into<Target<'a>>,
    format: Format,
    layout: Layout,
) -> Result<Vec<u8>> {
    let target = scene.into();
    if matches!(format, Format::Step) {
        layout.check(false)?;
    }
    let (kind, n) = match format {
        Format::Preview { segments } => return encode_preview(target, segments.into(), layout),
        Format::Step => return step::encode(target.scene()),
        Format::Glb { segments } => (MeshFile::Glb, segments),
        Format::Obj { segments } => (MeshFile::Obj, segments),
        Format::Stl { segments } => (MeshFile::Stl, segments),
    };
    encode_mesh(target, kind, n.into(), layout)
}

pub enum MeshFile {
    Glb,
    Obj,
    Stl,
}
pub fn encode_preview<'a>(
    scene: impl Into<Target<'a>>,
    quality: Resolution,
    layout: Layout,
) -> Result<Vec<u8>> {
    layout.check(false)?;
    let mut target = scene.into();
    let cache = target.cache.take();
    let batch = target.build(quality, &[true], layout.sampling(), cache)?;
    crate::preview::render(target.scene(), &batch)
}

/// A display approximation. The world extents are measured from the sampled
/// assembly in millimetres and must not be used to validate a fit.
#[derive(Debug)]
pub struct Snapshot {
    pub design: String,
    pub parts: usize,
    pub size_mm: Point,
    pub ppm: Vec<u8>,
}

/// Render only a still from UTF-8 source. View order is iso, front, back,
/// left, right, top. Cancellation is cooperative between modeling stages
/// and throughout rasterization. Use an isolated worker for hard deadlines.
pub fn snapshot(
    source: &str,
    size: [usize; 2],
    view: u32,
    cancelled: impl Fn() -> bool,
) -> Result<Snapshot> {
    snapshot_impl(source, size, view, None, &cancelled)
}

pub use crate::preview::{DisplayMesh, DisplayVertex};
pub const PREVIEW_SIDE: usize = crate::mesh::finish::PREVIEW_SIDE;

/// Also collect an orbitable triangle list in the same pass. If the model
/// exceeds 500,000 triangles the list is empty and the still remains valid.
pub fn interactive_preview(
    source: &str,
    size: [usize; 2],
    cancelled: impl Fn() -> bool,
) -> Result<(Snapshot, Vec<DisplayVertex>)> {
    let mut mesh = DisplayMesh::default();
    let still = snapshot_impl(source, size, 0, Some(&mut mesh), &cancelled)?;
    Ok((still, mesh.vertices))
}

/// A desktop viewer can accept indexed triangles when a flat stream would
/// exceed the display budget. An empty mesh means to display the still.
pub fn orbit_preview(
    source: &str,
    size: [usize; 2],
    cancelled: impl Fn() -> bool,
) -> Result<(Snapshot, DisplayMesh)> {
    let mut mesh = DisplayMesh {
        indices: Some(Vec::new()),
        ..Default::default()
    };
    let still = snapshot_impl(source, size, 0, Some(&mut mesh), &cancelled)?;
    Ok((still, mesh))
}

fn prepare_preview(
    source: &str,
    resolve: fn(&str) -> Result<Scene>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Scene, Batch)> {
    if source.is_empty() || source.len() > crate::language::MAX_SOURCE_BYTES {
        return Err("expected 1–1048576 UTF-8 bytes".into());
    }
    let check = || {
        if cancelled() {
            Err("preview cancelled")
        } else {
            Ok(())
        }
    };
    check()?;
    let scene = resolve(source)?;
    check()?;
    let batch = Target::from(&scene).build(
        Resolution::automatic(&scene)?,
        &[true],
        Sampling::Assembly,
        None,
    )?;
    check()?;
    Ok((scene, batch))
}

/// File names follow the same camera indices as snapshot.
pub const VIEWS: [&str; 6] = [
    "iso.png",
    "front.png",
    "back.png",
    "left.png",
    "right.png",
    "top.png",
];

/// Each set bit selects one camera. Resolve and tessellate only once.
/// Use the same bounded raster as snapshot without invoking export writers.
pub fn views(source: &str, mask: u32) -> Result<BTreeMap<&'static str, Vec<u8>>> {
    views_with(source, mask, &crate::language::Overrides::new())
}

/// Apply optional overrides before evaluating the preview once.
pub fn views_with(
    source: &str,
    mask: u32,
    settings: &crate::language::Overrides,
) -> Result<BTreeMap<&'static str, Vec<u8>>> {
    render_views(source, mask, settings, crate::revision::resolve).map(|(files, _)| files)
}

/// Views of a draft, with the sizes that gave way. See [`crate::revision::draft`].
pub fn draft_views(
    source: &str,
    mask: u32,
    settings: &crate::language::Overrides,
) -> Result<(Files, Vec<String>)> {
    render_views(source, mask, settings, crate::revision::draft)
}

fn render_views(
    source: &str,
    mask: u32,
    settings: &crate::language::Overrides,
    resolve: fn(&str) -> Result<Scene>,
) -> Result<(Files, Vec<String>)> {
    if mask == 0 || mask >= 1 << VIEWS.len() {
        return Err("invalid view selection".into());
    }
    let edited;
    let source = if settings.is_empty() {
        source
    } else {
        edited = crate::language::edited(source, settings)?;
        &edited
    };
    let (scene, batch) = prepare_preview(source, resolve, &|| false)?;
    let mut files = Files::new();
    let (w, h) = (900, 600);
    for (index, file) in VIEWS.into_iter().enumerate() {
        if mask & (1 << index) == 0 {
            continue;
        }
        let (ppm, _) = crate::preview::raster(
            &scene,
            &batch,
            (index as u32, false),
            &Producer::default(),
            [w, h],
            None,
            &|| false,
        )?;
        // The P6 payload ends in exactly w*h contiguous RGB triples.
        let mut rows = Vec::with_capacity((3 * w + 1) * h);
        for row in ppm[ppm.len() - w * h * 3..].chunks_exact(w * 3) {
            rows.push(0);
            rows.extend_from_slice(row);
        }
        files.insert(file, glb::tile::rgb(w, h, rows, true));
    }
    Ok((files, scene.drafted))
}

fn snapshot_impl(
    source: &str,
    size: [usize; 2],
    view: u32,
    corners: Option<&mut DisplayMesh>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Snapshot> {
    if view > 5 {
        return Err("unknown preview direction".into());
    }
    if !size.iter().all(|v| (1..=2048).contains(v)) || size[0] * size[1] > 1_048_576 {
        return Err("preview requires 1–2048 pixels per side and at most 1048576 pixels".into());
    }
    let (scene, batch) = prepare_preview(source, crate::revision::resolve, cancelled)?;
    let (ppm, size_mm) = crate::preview::raster(
        &scene,
        &batch,
        (view, false),
        &Producer::default(),
        size,
        corners,
        cancelled,
    )?;
    Ok(Snapshot {
        design: scene.name().to_owned(),
        parts: scene.parts().len(),
        size_mm,
        ppm,
    })
}

// The geometry guest calls this with a constant GLB format. Specialize
// that call so the linker can discard OBJ-only mesh operations on WebAssembly.
#[cfg_attr(target_arch = "wasm32", inline(always))]
pub fn encode_mesh<'a>(
    scene: impl Into<Target<'a>>,
    kind: MeshFile,
    quality: Resolution,
    layout: Layout,
) -> Result<Vec<u8>> {
    layout.check(matches!(kind, MeshFile::Obj))?;
    let mut target = scene.into();
    let mut cache = target.cache.take();
    let scene = target.scene();
    let mut b = target.build(
        quality,
        &[matches!(kind, MeshFile::Glb)],
        layout.sampling(),
        cache.as_deref_mut(),
    )?;
    if matches!(kind, MeshFile::Glb) {
        caps::refine(
            scene,
            &mut b,
            quality,
            layout.sampling(),
            target.atlas.is_some(),
        );
    }
    match kind {
        MeshFile::Glb => glb(
            scene,
            &b,
            layout.sampling(),
            None,
            &Producer::default(),
            target.atlas,
            cache,
        ),
        MeshFile::Obj => {
            let native = quality.chord.is_some();
            if matches!(layout, Layout::Shared | Layout::Assembly) {
                if native {
                    seats::align(scene, &mut b, quality, layout.sampling(), false);
                }
                obj::ends::fill(scene, &mut b, quality);
            }
            let strips = b.refine(scene, layout, native)?;
            obj(
                scene,
                &b,
                strips.as_deref(),
                quality.chord,
                target.atlas,
                cache,
            )
        }
        MeshFile::Stl => stl(scene, &b, &Producer::default()),
    }
}

pub(crate) fn historical_views(
    scene: &Scene,
    n: usize,
    mode: Sampling,
    images: &BTreeMap<crate::design::Pattern, Vec<u8>>,
    files: &mut Files,
) -> Result<()> {
    let batch = Target::from(scene).build(n.into(), &[true, false], mode, None)?;
    files.insert(
        "view.glb",
        glb(
            scene,
            &batch,
            Sampling::Grid,
            Some(images),
            &Producer::legacy(),
            None,
            None,
        )?,
    );
    files.insert(
        "preview.ppm",
        crate::preview::view(scene, &batch, 0, true, &Producer::legacy())?,
    );
    Ok(())
}

pub(crate) type Files = BTreeMap<&'static str, Vec<u8>>;
// All placed and instanced formats share the same local geometry. Keep
// both precision checks, as the formats round in different frames.
pub(crate) fn bundle<'a>(
    scene: impl Into<Target<'a>>,
    n: impl Into<Resolution>,
    mode: Sampling,
    archive: Option<(step::Encoding, &Producer)>,
) -> Result<Files> {
    assemble(
        scene.into(),
        n.into(),
        mode,
        archive,
        archive.map(|_| 0),
        StepLayout::Auto,
    )
}

pub(crate) fn assemble(
    mut target: Target<'_>,
    n: Resolution,
    mode: Sampling,
    archive: Option<(step::Encoding, &Producer)>,
    preview: Option<u32>,
    step_layout: StepLayout,
) -> Result<Files> {
    let mut cache = target.cache.take();
    let scene = target.scene();
    let mut files = Files::new();
    let current = Producer::default();
    let producer = archive.map_or(&current, |(_, p)| p);
    if !archive.is_some_and(|(encoding, _)| {
        matches!(encoding.delivery(scene), step::Delivery::Unsupported)
    }) {
        files.insert(
            "solid.step",
            match archive {
                Some((encoding, producer)) => step::write(scene, encoding, producer)?,
                None => step::encode_with_layout(scene, step_layout)?,
            },
        );
    }
    let mut batch = target.build(n, &[true, false], mode, cache.as_deref_mut())?;
    files.insert("print.stl", stl(scene, &batch, producer)?);
    if let Some(view) = preview {
        files.insert(
            "preview.ppm",
            crate::preview::view(scene, &batch, view, false, producer)?,
        );
    }
    // Finish the print and preview outputs before changing the display grid.
    if archive.is_none() {
        caps::refine(scene, &mut batch, n, mode, target.atlas.is_some());
    }
    files.insert(
        "view.glb",
        glb(scene, &batch, mode, None, producer, target.atlas, cache)?,
    );
    Ok(files)
}

#[cfg(all(target_arch = "wasm32", not(feature = "mechanism")))]
pub(crate) fn streams(
    mut target: Target<'_>,
    n: Resolution,
    layout: Layout,
) -> Result<(Vec<u8>, Vec<u8>)> {
    layout.check(false)?;
    let mut cache = target.cache.take();
    let mode = layout.sampling();
    let mut batch = target.build(n, &[true], mode, cache.as_deref_mut())?;
    caps::refine(target.scene(), &mut batch, n, mode, target.atlas.is_some());
    glb::streams(
        target.scene(),
        &batch,
        mode,
        None,
        &Producer::default(),
        target.atlas,
        cache,
    )
}

#[cfg(all(target_arch = "wasm32", not(feature = "mechanism")))]
pub(crate) fn guest(
    target: Target<'_>,
    n: Resolution,
    layout: Layout,
    view: u32,
    step_layout: StepLayout,
) -> Result<Files> {
    assemble(target, n, layout.sampling(), None, Some(view), step_layout)
}

/// Buffered writes may be lost after a crash. Revision storage always uses Sync.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Flush {
    Sync,
    Buffered,
}

pub fn publish(path: &Path, data: &[u8]) -> Result<()> {
    publish_with_flush(path, data, Flush::Sync)
}

/// Write a complete temporary file, then rename it over the destination.
pub fn publish_with_flush(path: &Path, data: &[u8], flush: Flush) -> Result<()> {
    let file = path
        .file_name()
        .ok_or("missing file name")?
        .to_string_lossy();
    let tmp = path.with_file_name(format!(".{file}.{}.tmp", std::process::id()));
    let result = {
        let mut writer = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        writer.write_all(data).and_then(|_| match flush {
            Flush::Sync => writer.sync_all(),
            Flush::Buffered => Ok(()),
        })
    };
    let result = result.and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(|e| e.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Refinement {
    Base,
    Cut,
    Plate,
}
pub(crate) struct Batch {
    // In a multi-format delivery, retain the independent samples for
    // STL. It has no part identities to separate coincident triangles.
    print: BTreeMap<usize, Mesh>,
    // Distinguish locally refined meshes from the ordinary sampling and its fallback.
    refined: Vec<Refinement>,
    paint: BTreeMap<usize, caps::Paint>,
    pub(crate) adaptive_rounds: bool,
    pub(crate) shapes: Vec<Mesh>,
    pub(crate) indices: Vec<usize>,
}
type ObjFaces = Vec<[u32; 4]>;
impl Batch {
    // Refine each shared shape once, charging every placement.
    fn refine(
        &mut self,
        scene: &Scene,
        layout: Layout,
        native: bool,
    ) -> Result<Option<Vec<ObjFaces>>> {
        if !matches!(layout, Layout::Loops | Layout::Seams) {
            return Ok(None);
        }
        let mut count = vec![(0, false); self.shapes.len()];
        for (p, &i) in scene.parts().iter().zip(&self.indices) {
            count[i].0 += 1;
            count[i].1 = native && matches!(p.solid.as_ref(), crate::eval::Solid::Sheet(_));
        }
        let mut strips = Vec::new();
        let mut left = crate::mesh::MAX_TRIANGLES;
        for (m, (n, paired)) in self.shapes.iter_mut().zip(count) {
            if matches!(layout, Layout::Loops) {
                loops::refine(m, left / n, paired)?;
                left -= n * m.faces.len();
            } else {
                let faces = seams::refine(m, left / n)?;
                left -= n * faces.iter().map(|&f| arity(f) - 2).sum::<usize>();
                strips.push(faces);
            }
        }
        Ok(matches!(layout, Layout::Seams).then_some(strips))
    }
}
fn build(
    scene: &Scene,
    quality: Resolution,
    frames: &[bool],
    mode: Sampling,
    mut reuse: Option<&mut MeshCache>,
) -> Result<Batch> {
    let mut refined = false;
    let mut batch = match sample_batch(
        scene,
        quality,
        frames,
        mode,
        Some(&mut refined),
        reuse.as_deref_mut(),
    ) {
        // Repeated placements or a wire clearance correction may consume
        // the remaining triangle budget. Preserve the original export.
        Err(_) if refined => sample_batch(scene, quality, frames, mode, None, reuse),
        result => result,
    }?;
    if quality.chord.is_some()
        && frames.contains(&true)
        && matches!(mode, Sampling::Shared | Sampling::Assembly)
    {
        seats::align(scene, &mut batch, quality, mode, frames.contains(&false));
    }
    Ok(batch)
}

fn sample_batch(
    scene: &Scene,
    quality: Resolution,
    frames: &[bool],
    mode: Sampling,
    mut refined: Option<&mut bool>,
    mut reuse: Option<&mut MeshCache>,
) -> Result<Batch> {
    let assembly =
        matches!(mode, Sampling::Assembly | Sampling::Lightweight) && scene.fits().is_empty();
    let lightweight = assembly && mode == Sampling::Lightweight;
    let mut batch = Batch {
        print: BTreeMap::new(),
        paint: BTreeMap::new(),
        refined: vec![],
        adaptive_rounds: assembly && quality.chord.is_some(),
        shapes: vec![],
        indices: vec![],
    };
    let mut cache = BTreeMap::new();
    let mut next = MeshCache::default();
    let (mode, grids) = if matches!(mode, Sampling::Assembly | Sampling::Lightweight) {
        (Sampling::Compact, assembly::grids(scene, quality)?)
    } else {
        (mode, BTreeMap::new())
    };
    // Only change previously impossible exports. Count every placement,
    // even when the local tube mesh can be shared through the cache.
    let path_cost = |p: &Instance| match &*p.solid {
        crate::eval::Solid::Tube(t) => t.fixed_path_faces(quality.radial),
        _ => None,
    };
    let fit_paths = quality.chord.is_none()
        && (64..=512).contains(&quality.radial)
        && scene
            .parts()
            .iter()
            .filter_map(path_cost)
            .try_fold(crate::mesh::MAX_TRIANGLES, usize::checked_sub)
            .is_none();
    let mut count = 0;
    for p in scene.parts() {
        let id = Arc::as_ptr(&p.solid);
        let index = if let Some(&index) = cache.get(&id) {
            index
        } else {
            let index = batch.shapes.len();
            let (local, sampling) = match grids.get(&id) {
                Some(&radial) => (
                    Resolution {
                        radial,
                        adaptive: quality.chord,
                        ..quality
                    },
                    Sampling::Assembly,
                ),
                None if assembly
                    && quality.chord.is_some()
                    && matches!(
                        &*p.solid,
                        crate::eval::Solid::Extrude(_) | crate::eval::Solid::Route(_)
                    ) =>
                {
                    (quality, Sampling::Assembly)
                }
                None if fit_paths && path_cost(p).is_some() => (quality, Sampling::PathBudget),
                None => (quality, mode),
            };
            let request = reuse::Request {
                quality: local,
                sampling,
                detail: assembly && refined.is_some(),
            };
            let (mesh, detailed) = if let Some(previous) = reuse.as_deref_mut() {
                next.sample(previous, p, request)?
            } else {
                request.sample(p)?
            };
            if let Some(flag) = refined.as_deref_mut() {
                *flag |= detailed;
            }
            batch.refined.push(if detailed {
                Refinement::Cut
            } else {
                Refinement::Base
            });
            batch.shapes.push(mesh);
            cache.insert(id, index);
            index
        };
        count += batch.shapes[index].faces.len();
        if count > crate::mesh::MAX_TRIANGLES {
            return Err("mesh budget exceeded (one million placed triangles)".into());
        }
        batch.indices.push(index);
    }
    // Cache only local samples. Panel, wire and fit decisions depend on neighbors.
    if let Some(slot) = reuse {
        next.atlas = slot.atlas.take();
        next.tiles = std::mem::take(&mut slot.tiles);
        *slot = next;
    }
    assembly::panels(
        scene,
        &mut batch,
        quality,
        assembly && quality.chord.is_some(),
    )?;
    // Only the display path uses local coordinates. Leave OBJ quad
    // grids and STL triangle soups on their original samples.
    if assembly && quality.display && !scene.seats.is_empty() && frames.contains(&true) {
        if let Some(retry) = refined {
            *retry |= contact::coordinate(scene, &mut batch, quality, frames.contains(&false));
        }
    }
    count = batch
        .indices
        .iter()
        .map(|&i| batch.shapes[i].faces.len())
        .sum();
    if count > crate::mesh::MAX_TRIANGLES {
        return Err("assembly exceeds triangle limit".into());
    }
    if mode == Sampling::Compact {
        proximity::protect(scene, &mut batch, quality, count, assembly, lightweight)?;
    }
    if scene.fits().is_empty() {
        return Ok(batch);
    }
    for &local in frames {
        // Use a scene-wide maximum as a conservative, per-boundary positional
        // error. GLB translations are also charged for a float32 reader.
        let mut worst: f64 = 0.;
        for (p, &idx) in scene.parts().iter().zip(&batch.indices) {
            let norm = |point: Point| dot(point, point).sqrt();
            let position_error = |point: Point| {
                let m = metres(point);
                norm(sub(m, rounded(m))) * 1000.
            };
            let mut local_error: f64 = 0.;
            let mut reach: f64 = 0.;
            for &v in &batch.shapes[idx].vertices {
                if local {
                    local_error = local_error.max(position_error(v));
                    reach = reach.max(norm(v));
                } else {
                    let xyz = placed(p, v);
                    worst = worst.max(norm(sub(rounded(xyz), xyz)));
                }
            }
            if local {
                local_error += position_error(p.at);
                reach += norm(p.at);
                let mut group = p.parent;
                while let Some(idx) = group {
                    let node = &scene.groups()[idx];
                    // The Frobenius norm bounds the induced norm of the matrix error.
                    let perturbation = node
                        .local
                        .axes
                        .iter()
                        .map(|&v| {
                            let d = sub(rounded(v), v);
                            dot(d, d)
                        })
                        .sum::<f64>()
                        .sqrt();
                    local_error +=
                        position_error(node.local.origin) + (reach + local_error) * perturbation;
                    reach += norm(node.local.origin);
                    group = node.parent;
                }
                worst = worst.max(local_error);
            }
        }
        for fit in scene.fits() {
            fit.check_mesh(quality.radial, 2. * worst + 1e-9)?;
        }
    }
    Ok(batch)
}
fn rounded(v: Point) -> Point {
    v.map(|x| x as f32 as f64)
}
fn check_triangle(original: [Point; 3], delivered: [Point; 3]) -> Result<Point> {
    let normal = |[a, b, c]: [Point; 3]| cross(sub(b, a), sub(c, a));
    let n = normal(delivered);
    if dot(normal(original), n) <= 0. {
        return Err("f32 conversion collapses or reverses a triangle".into());
    }
    let norm = dot(n, n).sqrt();
    Ok(n.map(|v| v / norm))
}
fn u32s(bytes: &mut Vec<u8>, data: &[u32]) {
    for x in data {
        bytes.extend(x.to_le_bytes())
    }
}
fn floats(bytes: &mut Vec<u8>, v: Point) {
    for x in v {
        bytes.extend((x as f32).to_le_bytes())
    }
}
pub(crate) fn placed(p: &Instance, v: Point) -> Point {
    p.frame.point(std::array::from_fn(|i| v[i] + p.at[i]))
}
fn stl(scene: &Scene, batch: &Batch, producer: &Producer) -> Result<Vec<u8>> {
    let mut bytes = vec![0; 84];
    bytes[..8].copy_from_slice(b"Units mm");
    if !producer.legacy {
        // Binary STL has a fixed 80-byte header. Keep the units and drop
        // the optional link first if a downstream package has a long name.
        let mut credit = format!(" | {}", producer.credit());
        if credit.len() > 72 {
            credit = format!(" | {}", producer.label());
        }
        let n = credit.len().min(72);
        bytes[8..8 + n].copy_from_slice(&credit.as_bytes()[..n]);
    }
    let mut count = 0u32;
    for (p, &i) in scene.parts().iter().zip(&batch.indices) {
        let mesh = batch.print.get(&i).unwrap_or(&batch.shapes[i]);
        for face in &mesh.faces {
            let mut xyz = face.map(|j| placed(p, mesh.vertices[j as usize]));
            if p.frame.reflected {
                xyz.swap(1, 2);
            }
            let v = xyz.map(rounded);
            floats(&mut bytes, check_triangle(xyz, v)?);
            for q in v {
                floats(&mut bytes, q)
            }
            bytes.extend([0; 2]);
            count += 1;
        }
    }
    bytes[80..84].copy_from_slice(&count.to_le_bytes());
    Ok(bytes)
}
fn metres([x, y, z]: Point) -> Point {
    [x / 1000., z / 1000., -y / 1000.]
}
