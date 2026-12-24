//! Optional object-space fields. Sample in local millimetres and transport
//! the result through existing UV charts. No triangles change in the solid.
use super::*;
use crate::{
    design::{Program, Recipe},
    mesh::finish::{Texel, Tile, PREVIEW_SIDE},
};

pub(crate) struct ObjectMap {
    pub tile: Tile,
    pub uv: Vec<Corners>,
}
type Maps = BTreeMap<(Recipe, Option<usize>), (u8, ObjectMap)>;

// Display maps use the same object key and budget as their exported counterparts.
// Regular export tiles stay in the caller's edit cache. Object maps are rebuilt
// because a shape index is valid only within a single batch.
pub(crate) fn material_maps(
    scene: &Scene,
    batch: &Batch,
    small: bool,
    mut cancelled: impl FnMut() -> bool,
) -> Result<Maps> {
    let mut maps = Maps::new();
    if !small && !scene.has_materials() {
        return Ok(maps);
    }
    let mut requests = BTreeMap::new();
    for (part, &index) in scene.parts().iter().zip(&batch.indices) {
        if let Some(crate::design::Pattern::Procedural(r)) =
            part.finish.and_then(|f| f.texture).map(|t| t.pattern)
        {
            let id = requests.len() as u8 + 1;
            requests.entry((r, r.shape(index))).or_insert((id, part));
            if requests.len() > 16 {
                return Err("at most 16 distinct material maps".into());
            }
        }
    }
    for ((recipe, index), (id, part)) in requests {
        if cancelled() {
            return Err("preview cancelled".into());
        }
        let map = if let Some(index) = index {
            ObjectMap::new(scene, part, &batch.shapes[index], recipe, small)?
        } else if small {
            ObjectMap {
                tile: recipe.bake(true, scene.material(recipe).map(AsRef::as_ref)),
                uv: vec![],
            }
        } else {
            continue;
        };
        maps.insert((recipe, index), (id, map));
    }
    Ok(maps)
}
impl ObjectMap {
    fn new(scene: &Scene, part: &Instance, mesh: &Mesh, r: Recipe, small: bool) -> Result<Self> {
        let side = if small { PREVIEW_SIDE } else { 512 };
        let cells: Vec<_> = mesh.faces.iter().map(|&[a, b, c]| [a, b, c, a]).collect();
        let surface = Surface::new(mesh, &cells);
        let mut charts = surface.charts()?;
        let mut trial = surface.strips(part, &charts, true);
        // A sub-nanometre difference in a mirrored chart can swap the packing
        // order across targets. Stabilize only the material packing bounds.
        for layout in std::iter::once(&mut charts).chain(trial.iter_mut()) {
            for island in &mut layout.islands {
                island.size = island.size.map(|s| (s * 1e9).round() * 1e-9);
            }
        }
        let uv = pack::pack(&[charts], &[trial], &[0], side, &scene.isolate(part), true)?.remove(0);
        let program = scene.material(r).ok_or("missing object material")?;
        let tile = surface.raster(&uv, side, program, r)?;
        Ok(Self { tile, uv })
    }
}

// Angle weighting avoids making surface orientation depend on the diagonal
// used to split a flat quad. The two bend masks measure signed changes in
// adjacent face normals, not ambient occlusion or physical dirt.
impl Surface<'_> {
    fn attributes(&self) -> Vec<[f64; 5]> {
        let mut out = vec![[0_f64; 5]; self.mesh.vertices.len()];
        for (i, cell) in self.cells.iter().enumerate() {
            let p = self.points(i);
            let n = self.normals[i];
            for k in 0..3 {
                let dir = unit(sub(p[(k + 1) % 3], p[k]));
                let angle = dot(dir, unit(sub(p[(k + 2) % 3], p[k])))
                    .clamp(-1., 1.)
                    .acos();
                let v = &mut out[cell[k] as usize];
                for j in 0..3 {
                    v[j] += angle * n[j];
                }
                if let Some(&other) = self.normals.get(self.adjacent[i][k]) {
                    let sharp = dot(dir, cross(n, other));
                    let channel = if sharp < 0. { 3 } else { 4 };
                    for vertex in [cell[k], cell[(k + 1) % 3]] {
                        let f = &mut out[vertex as usize][channel];
                        *f = f.max(sharp.abs());
                    }
                }
            }
        }
        for a in &mut out {
            let n = unit([a[0], a[1], a[2]]);
            a[..3].copy_from_slice(&n);
        }
        out
    }

    fn raster(&self, uv: &[Corners], side: usize, program: &Program, r: Recipe) -> Result<Tile> {
        let attrs = self.attributes();
        let mut pixels = vec![Texel::default(); side * side];
        let mut heights = vec![0.; side * side];
        let mut covered = vec![false; side * side];
        let mut remaining = 32_000_000usize;
        for (face, coords) in self.mesh.faces.iter().zip(uv) {
            let [a, b, c, _] = coords.map(|p| p.map(|q| f64::from(q) * side as f64 - 0.5));
            let det = turn(a, b, c);
            if det.abs() < 1e-14 {
                continue;
            }
            let range = |k: usize| {
                (a[k].min(b[k]).min(c[k]).ceil() as usize)
                    ..=((a[k].max(b[k]).max(c[k]) as usize).min(side - 1))
            };
            let xs = range(0);
            let ys = range(1);
            remaining = remaining
                .checked_sub(xs.clone().count() * ys.clone().count())
                .ok_or("object material raster budget exceeded")?;
            let [i, j, k] = face.map(|t| t as usize);
            for y in ys {
                for x in xs.clone() {
                    let index = y * side + x;
                    if covered[index] {
                        continue;
                    }
                    let pt = [x as f64, y as f64];
                    let s = turn(b, c, pt) / det;
                    let t = turn(c, a, pt) / det;
                    let w = 1. - s - t;
                    if s.min(t).min(w) < -1e-7 {
                        continue;
                    }
                    let p = &self.mesh.vertices;
                    let [x, y, z]: Point = from_fn(|l| s * p[i][l] + t * p[j][l] + w * p[k][l]);
                    let field = |l: usize| s * attrs[i][l] + t * attrs[j][l] + w * attrs[k][l];
                    let [nx, ny, nz] = unit(from_fn(field));
                    let sample =
                        program.sample(0., 0., r.seed, &[x, y, z, nx, ny, nz, field(3), field(4)]);
                    pixels[index] = Texel {
                        color: sample.color,
                        rough: sample.rough,
                        metal: sample.metal,
                        normal: [0; 3],
                        emission: sample.emission,
                    };
                    heights[index] = sample.height * f64::from(r.relief) / 100.;
                    covered[index] = true;
                }
            }
        }
        // Fill the packer's gutters before computing normal differences.
        for _ in 0..4 {
            let old = covered.clone();
            for i in side..covered.len() - side {
                if !old[i] {
                    if let Some(j) = [i - 1, i + 1, i - side, i + side]
                        .into_iter()
                        .find(|&j| old[j])
                    {
                        pixels[i] = pixels[j];
                        heights[i] = heights[j];
                        covered[i] = true;
                    }
                }
            }
        }
        Ok(Tile::from_heights(side, side, pixels, heights))
    }
}
