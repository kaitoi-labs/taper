//! Orthographic CPU preview from the same tessellation used for mesh export.
use crate::{
    design::{Effect, Finish, Point},
    eval::Scene,
    mesh::{cross, dot, sub},
    output::{placed, Batch},
    Result,
};
pub(crate) const DEFAULT_SIZE: [usize; 2] = [900, 600];

fn project(p: Point, view: u32) -> Point {
    let [x, y, z] = p;
    match view {
        1 => return [x, -z, -y],
        2 => return [-x, -z, y],
        3 => return [-y, -z, -x],
        4 => return [y, -z, x],
        5 => return [x, -y, z],
        _ => (),
    }
    let (s, c) = 0.38_f64.sin_cos();
    let (t, u) = 0.78_f64.sin_cos();
    let y = -s * p[0] + c * p[1];
    [c * p[0] + s * p[1], -t * y - u * p[2], -u * y + t * p[2]]
}
fn edge(a: Point, b: Point, p: Point) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

// Restrict a wide triangle to the columns it can cover in a strip of
// scanlines. Include the full row heights, leaving half a pixel of margin
// around sample centers. Nearly degenerate projections use the full box.
fn columns(
    [a, b, c]: [Point; 3],
    area: f64,
    xs: &std::ops::Range<usize>,
    rows: &std::ops::Range<usize>,
) -> std::ops::Range<usize> {
    if xs.len() < 16 || area.abs() < 0.001 {
        return xs.clone();
    }
    let (bottom, top) = (rows.start as f64, rows.end as f64);
    let (mut lo, mut hi) = (xs.end, xs.start);
    for (p, q) in [(a, b), (b, c), (c, a)] {
        let (p, q) = if p[1] <= q[1] { (p, q) } else { (q, p) };
        if q[1] < bottom || p[1] > top {
            continue;
        }
        let x = |y| p[0] + (q[0] - p[0]) * ((y - p[1]) / (q[1] - p[1]));
        let l = if p[1] < bottom { x(bottom) } else { p[0] };
        let r = if q[1] > top { x(top) } else { q[0] };
        lo = lo.min(l.min(r).floor() as usize);
        hi = hi.max(l.max(r).ceil() as usize);
    }
    xs.start.max(lo)..xs.end.min(hi)
}

// A neutral studio light for judging a finish. Hosts choose their own
// environment when displaying the exported metallic/roughness material.
fn studio(rgb: [u8; 3], emitter: [u8; 3], f: Finish, n: Point, back: [u8; 3]) -> [u8; 3] {
    let inv = 1. / dot(n, n).sqrt().max(1e-12);
    let [x, y, z] = n.map(|v| v * inv);
    let m = f.metallic as f64 / 100.;
    let r = f.roughness as f64 / 100.;
    let fill = 0.54 + 0.51 * (-0.44 * x - 0.68 * y + 0.58 * z).max(0.);
    let shine = (1. - 0.76 * r)
        * (-0.25 * x - 0.38 * y + 0.89056 * z)
            .clamp(0., 1.)
            .powf(5. + 80. * (1. - r).powi(2));
    let band = (1. - r) * (-((2. * x * z - 0.62) / (0.12 + 0.48 * r)).powi(2)).exp();
    // Relative normal-incidence reflectance. At the default index
    // the dielectric reflects 4%. Preserve metal and coat highlights.
    let index = f64::from(f.ior_milli);
    let relative = (5. * (index - 1000.) / (index + 1000.)).powi(2);
    let gloss = (0.78 * shine + 0.55 * band) * (1. + (1. - m) * (relative - 1.));
    std::array::from_fn(|i| {
        let c = f64::from(rgb[i]);
        let b = f64::from(back[i]);
        let base = c * fill * (1. - 0.24 * m) + gloss * (56. + m * c);
        let Some((kind, v)) = f.effect else {
            return base.round() as u8;
        };
        let s = f64::from(v) / 100.;
        let rim = (1. - z.abs().min(1.)).powi(5);
        let light = match kind {
            Effect::Glass => {
                base * (1. - s)
                    + s * ((0.85 + 0.15 * c / 255.) * b * (1. - rim) + 155. * rim + 65. * gloss)
            }
            Effect::Opacity => s * base + (1. - s) * b,
            Effect::Glow => base.hypot(s.sqrt() * f64::from(emitter[i])),
            Effect::Coat => base + s * (96. * (shine.powi(3) + band.powi(3)) + 90. * rim),
        };
        light.round() as u8
    })
}
fn translucent(f: Option<Finish>) -> bool {
    matches!(
        f.and_then(|f| f.effect),
        Some((Effect::Glass | Effect::Opacity, _))
    )
}
pub(crate) fn render(scene: &Scene, batch: &Batch) -> Result<Vec<u8>> {
    view(
        scene,
        batch,
        0,
        false,
        &crate::producer::Producer::default(),
    )
}
pub(crate) fn view(
    scene: &Scene,
    batch: &Batch,
    angle: u32,
    legacy: bool,
    producer: &crate::producer::Producer,
) -> Result<Vec<u8>> {
    Ok(raster(
        scene,
        batch,
        (angle, legacy),
        producer,
        DEFAULT_SIZE,
        None,
        &|| false,
    )?
    .0)
}

/// One corner of an interactive preview triangle in camera space.
/// Right, up, toward viewer. The visible frame has height 2, centred at zero.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DisplayVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub rgba: [u8; 4],
    pub metallic: u8,
    pub roughness: u8,
    pub reserved: [u8; 2],
}

/// Display data in draw order. When indices are absent, each consecutive
/// triple of vertices forms a triangle. Positions use the snapshot camera.
#[derive(Default, Debug)]
pub struct DisplayMesh {
    pub vertices: Vec<DisplayVertex>,
    pub indices: Option<Vec<u32>>,
}

impl DisplayMesh {
    // Keep the previous upper bound on bytes handed to the shell. For
    // ordinary models leave the fast, non-indexed path unchanged.
    fn reserve(&mut self, triangles: usize) -> Option<usize> {
        const LIMIT: usize = 1_500_000;
        let count = triangles.checked_mul(3)?;
        let max_vertices = if count <= LIMIT {
            self.indices = None;
            count
        } else {
            let ids = self.indices.as_mut()?;
            let stride = size_of::<DisplayVertex>();
            let left = (LIMIT * stride).checked_sub(count.checked_mul(size_of::<u32>())?)?;
            ids.try_reserve_exact(count).ok()?;
            left / stride
        };
        self.vertices.try_reserve_exact(max_vertices).ok()?;
        Some(max_vertices)
    }
}

pub(crate) fn raster(
    scene: &Scene,
    batch: &Batch,
    (angle, legacy): (u32, bool),
    producer: &crate::producer::Producer,
    [width, height]: [usize; 2],
    mut corners: Option<&mut DisplayMesh>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Vec<u8>, Point)> {
    let (cols, rows) = (width * 2, height * 2);
    let project = |p| project(p, angle);
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for (obj, &index) in scene.parts().iter().zip(&batch.indices) {
        if cancelled() {
            return Err("preview cancelled".into());
        }
        for &v in &batch.shapes[index].vertices {
            let point = placed(obj, v);
            for k in 0..3 {
                min[k] = min[k].min(point[k]);
                max[k] = max[k].max(point[k]);
            }
            let p = project(point);
            for k in 0..2 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
    }
    let scale = 0.90 * (cols as f64 / (high[0] - low[0])).min(rows as f64 / (high[1] - low[1]));
    let center_z = project(std::array::from_fn(|i| (min[i] + max[i]) * 0.5))[2];
    let mut max_vertices = 0;
    if let Some(buf) = &mut corners {
        let count: usize = batch
            .indices
            .iter()
            .map(|&i| batch.shapes[i].faces.len())
            .sum();
        // Never hand the host a partial mesh. Large scenes retain the still.
        if let Some(limit) = buf.reserve(count) {
            max_vertices = limit;
        } else {
            **buf = DisplayMesh::default();
            corners = None;
        }
    }
    let mut depth = vec![f64::NEG_INFINITY; cols * rows];
    let mut pixels = vec![[234u8, 237, 238]; cols * rows];
    let mut remaining = 400_000_000usize;
    let mut cache = std::collections::BTreeMap::new();
    // Composite the nearest visible optical surface over the opaque
    // pass. Keep an immutable background so part order cannot tint twice.
    let parts = scene.parts().iter().zip(&batch.indices);
    // Shading has already split creases. Reuse an index only within
    // one placement and only when normals are defined per vertex.
    let mut remap = Vec::new();
    let mut background = None;
    for (obj, &index) in parts
        .clone()
        .filter(|(p, _)| !translucent(p.finish))
        .chain(parts.filter(|(p, _)| translucent(p.finish)))
    {
        if translucent(obj.finish) && background.is_none() {
            background = Some(pixels.clone());
        }
        let source = &batch.shapes[index];
        let f = crate::mesh::shading::mesh_finish(obj, batch.adaptive_rounds);
        let implicit_flat = legacy && obj.finish.is_none();
        let shading = (!implicit_flat && f.crease > 0).then(|| {
            cache.entry((index, f.crease, f.planes)).or_insert_with(|| {
                crate::mesh::shading::smooth(
                    source,
                    f.crease,
                    f.planes,
                    &obj.solid,
                    batch.adaptive_rounds,
                )
            })
        });
        let mesh = shading.as_ref().map_or(source, |s| &s.mesh);
        if let Some(buf) = &mut corners {
            if buf.indices.is_some() {
                remap.clear();
                let count = if shading.is_some() {
                    mesh.vertices.len()
                } else {
                    0
                };
                if remap.try_reserve(count).is_err() {
                    **buf = DisplayMesh::default();
                    corners = None;
                } else {
                    remap.resize(count, u32::MAX);
                }
            }
        }
        let ramp = f
            .gradient
            .map(|g| crate::mesh::paint::Ramp::new(g, &mesh.vertices));
        for (i, face) in mesh.faces.iter().enumerate() {
            if i % 1024 == 0 && cancelled() {
                return Err("preview cancelled".into());
            }
            let colors = ramp
                .as_ref()
                .map(|r| face.map(|i| r.at(mesh.vertices[i as usize])));
            let world = face.map(|i| placed(obj, mesh.vertices[i as usize]));
            let normal = cross(sub(world[1], world[0]), sub(world[2], world[0]));
            let normals = shading
                .as_ref()
                .map(|s| face.map(|i| project(obj.frame.vector(s.normals[i as usize]))));
            let flat = project(if obj.frame.reflected {
                normal.map(|v| -v)
            } else {
                normal
            });
            let constant =
                (normals.is_none() && f.effect.is_none() && colors.is_none()).then(|| {
                    if implicit_flat {
                        let d = dot(normal, [-0.42, -0.44, 0.79]) / dot(normal, normal).sqrt();
                        let light =
                            0.62 + 0.49 * (if obj.frame.reflected { -d } else { d }).max(0.);
                        obj.color.map(|v| (light * v as f64).round() as u8)
                    } else {
                        studio(obj.color, obj.color, f, flat, [0; 3])
                    }
                });
            let [a, b, c] = world.map(|p| {
                let [x, y, z] = project(p);
                [
                    (x - (low[0] + high[0]) * 0.5) * scale + cols as f64 / 2.,
                    (y - (low[1] + high[1]) * 0.5) * scale + rows as f64 / 2.,
                    z,
                ]
            });
            if let Some(buf) = &mut corners {
                let opacity = match f.effect {
                    Some((Effect::Glass, v)) => 100 - v,
                    Some((Effect::Opacity, v)) => v,
                    _ => 100,
                };
                let unit = 2. / rows as f64;
                for (j, [x, y, z]) in [a, b, c].into_iter().enumerate() {
                    if let Some(ids) = &mut buf.indices {
                        let next = buf.vertices.len() as u32;
                        if let Some(id) = remap.get_mut(face[j] as usize) {
                            if *id != u32::MAX {
                                ids.push(*id);
                                continue;
                            }
                            *id = next;
                        }
                        if buf.vertices.len() >= max_vertices {
                            **buf = DisplayMesh::default();
                            corners = None;
                            break;
                        }
                        ids.push(next);
                    }
                    let [r, g, b] = colors.map_or(obj.color, |cs| crate::mesh::paint::srgb(cs[j]));
                    let n = normals.map_or(flat, |ns| ns[j]);
                    let norm = dot(n, n).sqrt().max(1e-12);
                    buf.vertices.push(DisplayVertex {
                        position: [
                            (x - cols as f64 * 0.5) * unit,
                            1. - y * unit,
                            (z - center_z) * scale * unit,
                        ]
                        .map(|v| v as f32),
                        normal: [n[0], -n[1], n[2]].map(|v| (v / norm) as f32),
                        rgba: [r, g, b, (u16::from(opacity) * 255 / 100) as u8],
                        metallic: f.metallic,
                        roughness: f.roughness,
                        reserved: [0; 2],
                    });
                }
            }
            let area = edge(a, b, c);
            if area.abs() < 1e-12 {
                continue;
            }
            let span = |i: usize, max: usize| {
                (a[i].min(b[i]).min(c[i]).floor() as usize)
                    ..(a[i].max(b[i]).max(c[i]).ceil() as usize).min(max)
            };
            let xs = span(0, cols);
            let ys = span(1, rows);
            const ROWS: usize = 8;
            for start in (ys.start..ys.end).step_by(ROWS) {
                let rows = start..(start + ROWS).min(ys.end);
                let span = columns([a, b, c], area, &xs, &rows);
                // Charge the clipped strip, including a small floor for
                // edge setup. Long diagonal slivers can leave nearly
                // their entire bounding box empty.
                let work = span.len().max(xs.len().min(8)) * rows.len();
                remaining = remaining
                    .checked_sub(work)
                    .ok_or("preview pixel budget exceeded")?;
                for y in rows {
                    for x in span.clone() {
                        let pt = [x as f64 + 0.5, y as f64 + 0.5, 0.];
                        let u = edge(b, c, pt) / area;
                        let v = edge(c, a, pt) / area;
                        let w = 1. - u - v;
                        let z = u * a[2] + v * b[2] + w * c[2];
                        let i = y * cols + x;
                        if u.min(v).min(w) >= -1e-9 && z > depth[i] {
                            depth[i] = z;
                            pixels[i] = constant.unwrap_or_else(|| {
                                let n = normals.map_or(flat, |[a, b, c]| {
                                    std::array::from_fn(|k| u * a[k] + v * b[k] + w * c[k])
                                });
                                let color = colors.map_or(obj.color, |[a, b, c]| {
                                    crate::mesh::paint::srgb(std::array::from_fn(|k| {
                                        u * a[k] + v * b[k] + w * c[k]
                                    }))
                                });
                                studio(
                                    color,
                                    obj.color,
                                    f,
                                    n,
                                    background.as_ref().map_or([0; 3], |b| b[i]),
                                )
                            })
                        }
                    }
                }
            }
        }
    }
    let credit = if producer.legacy {
        String::new()
    } else {
        format!("# {}\n", producer.credit())
    };
    let mut bytes = format!("P6\n{credit}{width} {height}\n255\n").into_bytes();
    bytes.reserve(width * height * 3);
    for y in (0..rows).step_by(2) {
        for x in (0..cols).step_by(2) {
            let i = y * cols + x;
            for (channel, _) in pixels[i].iter().enumerate() {
                let sum: u16 = [i, i + 1, i + cols, i + cols + 1]
                    .map(|j| u16::from(pixels[j][channel]))
                    .iter()
                    .sum();
                bytes.push(((sum + 2) / 4) as u8);
            }
        }
    }
    if cancelled() {
        return Err("preview cancelled".into());
    }
    Ok((bytes, sub(max, min)))
}
