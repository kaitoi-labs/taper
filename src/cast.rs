//! An opt-in sculpted solid. The pitch belongs to the design. All writers
//! use the same closed boundary, independently of display tessellation.
mod field;
mod net;
pub(crate) mod skin;
mod treatment;
use crate::{
    design::{Casting, Length, Point},
    eval::{Instance, Scene, Solid},
    mesh::{self, cross, dot, sub, Mesh, Resolution},
    Result,
};
use std::{collections::BTreeSet, sync::Arc};

#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub(crate) plan: Casting,
    pub(crate) points: Vec<Point>,
    pub(crate) facets: Vec<[u32; 3]>,
    pub(crate) decisions: usize,
    pub(crate) volume: f64,
    pub(crate) skin: Option<skin::Skin>,
}
impl Body {
    pub(crate) fn surface(&self) -> Mesh {
        Mesh {
            vertices: self.points.clone(),
            faces: self.facets.clone(),
        }
    }
}

fn add(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] + b[i])
}
fn scale(a: Point, f: f64) -> Point {
    a.map(|v| v * f)
}
fn norm2(a: Point) -> f64 {
    dot(a, a)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Join,
    Intersect,
    Cut,
}

struct Operand {
    mesh: Mesh,
    mode: Mode,
    width: f64,
    edge: bool,
}

pub(crate) fn resolve(
    scene: &Scene,
    plan: &Casting,
    name: &str,
) -> Result<(Instance, BTreeSet<String>)> {
    let step = plan.pitch.positive("cast pitch")?.mm();
    let blend = plan.blend.mm() / step;
    if !(0.0..=12.).contains(&blend) || plan.subdivide > 2 || plan.members.is_empty() {
        return Err(
            "cast needs members, blend from 0 to 12 pitches and up to two subdivisions".into(),
        );
    }
    for (path, width) in &plan.member_blends {
        if !plan.members[1..].contains(path) || &plan.members[0] == path {
            return Err(format!(
                "blend on {path} needs a cast member after the first"
            ));
        }
        if !(0..=12 * plan.pitch.nm()).contains(&width.nm()) {
            return Err(format!("blend on {path} must be from 0 to 12 pitches"));
        }
    }
    let adapt = plan.adapt.mm();
    if adapt < 0. || adapt > step / 4. || (adapt > 0. && plan.subdivide == 0) {
        return Err(
            "cast adapt needs subdivision and a flatness threshold up to a quarter pitch".into(),
        );
    }
    if plan.smooth.nm() != 0 && plan.smooth.nm() < 10_000 {
        return Err("cast smooth must be at least 10um, or zero for facets".into());
    }
    let treatment = treatment::Treatment::new(plan, step)?;
    let mut used = BTreeSet::new();
    let mut parts = vec![];
    let mut exact = vec![];
    let mut color = plan.color;
    let mut faces = 0;
    // The source sampling accuracy is local. Unrelated objects and the
    // user's export layout must never change the shape of a casting.
    let chord = Length::nanometres((plan.pitch.nm() / 12).clamp(1, 100_000))?;
    for (mode, keys) in [
        (Mode::Join, &plan.members),
        (Mode::Intersect, &plan.intersect),
        (Mode::Cut, &plan.cutters),
    ] {
        for key in keys {
            let before = parts.len();
            let width = plan.member_blends.get(key);
            for p in scene
                .parts()
                .iter()
                .filter(|p| p.path == *key || p.path.split('.').next() == Some(key))
            {
                if !used.insert(p.path.clone()) {
                    return Err(format!("repeated cast input {}", p.path));
                }
                if used.len() > 128 {
                    return Err("cast exceeds 128 inputs".into());
                }
                color.get_or_insert(p.color);
                if plan.smooth.nm() > 0 {
                    let fine = Resolution::by_chord(&scene.isolate(p), Length::nanometres(4_000)?)?;
                    let mut src = mesh::sampled(&p.solid, fine, mesh::Sampling::Assembly)?;
                    for v in &mut src.vertices {
                        *v = p.frame.point(add(*v, p.at))
                    }
                    exact.push((
                        src,
                        mode == Mode::Cut,
                        width.map_or(plan.blend, |w| *w).mm(),
                    ));
                }
                let quality = Resolution::by_chord(&scene.isolate(p), chord)?;
                let mut src = mesh::sampled(&p.solid, quality, mesh::Sampling::Assembly)?;
                faces += src.faces.len();
                if faces > mesh::MAX_TRIANGLES {
                    return Err("cast source exceeds the triangle budget".into());
                }
                for v in &mut src.vertices {
                    *v = p.frame.point(add(*v, p.at))
                }
                parts.push(Operand {
                    mesh: src,
                    mode,
                    width: width.map_or(blend, |w| w.mm() / step),
                    edge: plan.edge_on.is_empty() || plan.edge_on.contains(key),
                });
            }
            if width.is_some() && parts.len() > before + 1 {
                return Err(format!(
                    "blend on {key} needs a single part. Use a full instance path"
                ));
            }
            if before == parts.len() {
                return Err(format!("unknown or already consumed cast input {key}"));
            }
        }
    }
    let (mut surface, decisions) =
        field::sample(parts, step, blend, treatment, plan.subdivide == 0)?
            .extract(plan.subdivide, adapt)?;
    let skin = match plan.smooth.nm() > 0 {
        true => {
            let skin = skin::wrap(
                &skin::Shape::new(&exact),
                &exact,
                &surface,
                plan.smooth.mm(),
            )?;
            surface = skin.mesh();
            Some(skin)
        }
        false => None,
    };
    surface.validate()?;
    for face in &surface.faces {
        let [a, b, c] = face.map(|j| surface.vertices[j as usize]);
        let area2 = norm2(cross(sub(b, a), sub(c, a)));
        if !area2.is_finite() || area2 == 0. {
            return Err("collapsed cast facet. Adjust the scale or pitch".into());
        }
    }
    if plan.shell.nm() > 0 {
        field::shell::check(&surface)?;
    }
    let volume = surface.volume();
    if !volume.is_finite() || volume <= 0. {
        return Err("invalid casting volume".into());
    }
    let body = Body {
        decisions,
        plan: plan.clone(),
        volume,
        skin,
        points: surface.vertices,
        facets: surface.faces,
    };
    Ok((
        Instance {
            frame: crate::frame::IDENTITY,
            parent: None,
            path: name.into(),
            at: [0.; 3],
            color: color.unwrap(),
            finish: None,
            solid: Arc::new(Solid::Cast(Box::new(body))),
        },
        used,
    ))
}
