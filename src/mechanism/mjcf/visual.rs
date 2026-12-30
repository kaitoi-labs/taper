//! Inlined display triangles keep the MJCF portable. Use one mesh per shared solid and handedness.
use super::{axes, metres, xml};
use crate::{
    design::{Effect, Length},
    eval::Scene,
    mesh::{self, Resolution},
    Result,
};
use std::{collections::BTreeMap, fmt::Write, sync::Arc};

pub struct Art {
    pub assets: String,
    pub bodies: Vec<String>,
}
pub fn encode(
    scene: &Scene,
    count: usize,
    owner: impl Fn(&str) -> (usize, super::Point),
) -> Result<Art> {
    let res = Resolution::by_chord(scene, Length::nanometres(32_000)?)?;
    let mut meshes = BTreeMap::new();
    let mut finishes = BTreeMap::new();
    let mut out = Art {
        assets: String::new(),
        bodies: vec![String::new(); count],
    };
    for p in scene.parts() {
        let reflected = p.frame.reflected;
        let next = meshes.len();
        let id = *meshes
            .entry((Arc::as_ptr(&p.solid), reflected))
            .or_insert(next);
        if id == next {
            let mesh = mesh::tessellate(&p.solid, res)?;
            let s = &mut out.assets;
            write!(
                s,
                "    <mesh name=\"v{id}\" scale=\"0.001 0.001 0.001\" inertia=\"shell\" vertex=\""
            )
            .unwrap();
            for [mut x, y, z] in mesh.vertices {
                if reflected {
                    x = -x;
                }
                write!(s, "{x} {y} {z} ").unwrap();
            }
            s.push_str("\" face=\"");
            for [a, mut b, mut c] in mesh.faces {
                if reflected {
                    std::mem::swap(&mut b, &mut c);
                }
                write!(s, "{a} {b} {c} ").unwrap();
            }
            s.push_str("\"/>\n");
        }
        let (body, origin) = owner(&p.path);
        let target = &mut out.bodies[body];
        let point = super::relative(p.frame.point(p.at), origin);
        let mut basis = p.frame.axes;
        if reflected {
            basis[0] = basis[0].map(|v| -v);
        }
        let (metal, rough, opacity) = match p.finish {
            None => (12, 50, 100),
            Some(f) if f.texture.is_none() && f.gradient.is_none() && f.ior_milli == 1500 => {
                let alpha = match f.effect {
                    None => 100,
                    Some((Effect::Opacity, value)) => value,
                    _ => return Err(format!("unsupported finish effect on {}", p.path)),
                };
                (f.metallic, f.roughness, alpha)
            }
            _ => {
                return Err(format!(
                    "unsupported optical or textured finish on {}",
                    p.path
                ))
            }
        };
        let next = finishes.len();
        let mat = *finishes
            .entry((p.color, metal, rough, opacity))
            .or_insert(next);
        if mat == next {
            let [r, g, b] = p.color.map(|v| f64::from(v) / 255.);
            let [m, rgh, alpha] = [metal, rough, opacity].map(|v| f64::from(v) / 100.);
            writeln!(out.assets,r#"    <material name="f{mat}" rgba="{r} {g} {b} {alpha}" metallic="{m}" roughness="{rgh}"/>"#).unwrap();
        }
        writeln!(target,r#"      <geom class="visual" name="{}" mesh="v{id}" pos="{}" xyaxes="{}" material="f{mat}"/>"#,xml(&p.path),metres(point),axes(basis)).unwrap();
    }
    Ok(out)
}
