//! Position indices stay welded. Only the normal index splits at creases.
//! Keep a sparse exception table for corners on hard edges.
use super::*;
use crate::{eval::Solid, mesh::shading};
use std::fmt::Write;

/// Normal indices are global in OBJ. Share directions across instances,
/// releasing the lookup between parts on very dense assemblies.
#[derive(Default)]
pub(super) struct Directions {
    ids: HashMap<[i32; 3], u32>,
    next: u32,
}

pub(super) struct Corners {
    normal: Vec<u32>,
    split: HashMap<(u32, u32), u32>,
}

impl Corners {
    pub(super) fn emit(
        out: &mut String,
        part: &Instance,
        m: &Mesh,
        directions: &mut Directions,
        adaptive: bool,
        refined: Refinement,
    ) -> Option<Self> {
        match &*part.solid {
            Solid::Route(r) if r.is_fair() => {}
            Solid::Cylinder { .. } => {}
            Solid::Extrude(p) if p.boundary.has_arcs() => {}
            Solid::Revolve(r) if r.untrimmed() || refined == Refinement::Plate => {}
            _ => return None,
        }
        let f = shading::mesh_finish(part, adaptive);
        if f.crease == 0 {
            return None;
        }
        let mut shaded = shading::smooth(m, f.crease, f.planes, &part.solid, adaptive);
        // On prismatic cuts the surviving wall arcs own the normals.
        // Keep the upper faces and pocket floors on their split indices.
        if let Solid::Revolve(body) = &*part.solid {
            if let Some(trim) = body.boundary.as_ref().filter(|_| f.crease >= 35) {
                trim.shade_arcs(&shaded.mesh, &mut shaded.normals);
            }
        }
        let Directions { ids, next } = directions;
        if ids.len() > 32768 {
            ids.clear();
        }
        let index: Vec<_> = shaded
            .normals
            .iter()
            .map(|&v| {
                let unit = part.frame.vector(v);
                let key = unit.map(|x| (x * 1e7).round() as i32);
                *ids.entry(key).or_insert_with(|| {
                    let [x, y, z] = key.map(|n| n as f64 / 1e7);
                    writeln!(out, "vn {x} {y} {z}").unwrap();
                    *next += 1;
                    *next
                })
            })
            .collect();
        let mut normal = vec![0; m.vertices.len()];
        let mut split = HashMap::new();
        for (face, corners) in m.faces.iter().zip(&shaded.mesh.faces) {
            for (k, &v) in face.iter().enumerate() {
                let id = index[corners[k] as usize];
                let entry = &mut normal[v as usize];
                if *entry == 0 {
                    *entry = id
                } else if *entry != id {
                    split.insert((v, face[(k + 1) % 3]), id);
                }
            }
        }
        Some(Self { normal, split })
    }

    // A recovered quad retains each of its four oriented perimeter edges.
    pub(super) fn index(&self, a: u32, b: u32) -> u32 {
        self.split
            .get(&(a, b))
            .copied()
            .unwrap_or(self.normal[a as usize])
    }
}
