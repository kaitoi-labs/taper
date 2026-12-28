//! Split only the display vertices at hard edges. Neither the indexed
//! manufacturing mesh nor the analytic solid depends on the lighting.
use super::{cross, dot, sub, Mesh, Point};
use crate::{
    design::Finish,
    eval::{Instance, Solid},
};
use std::collections::HashMap;

/// Give inherently curved stock and explicitly faired lofts a continuous
/// highlight. Keep ordinary polygonal sections faceted by default.
pub(crate) fn display(p: &Instance) -> Finish {
    p.finish.unwrap_or_else(|| {
        let curved = match p.solid.as_ref() {
            Solid::Cast(_)
            | Solid::Grooved(_)
            | Solid::Cylinder { .. }
            | Solid::Revolve(_)
            | Solid::Tube(_)
            | Solid::Sweep(_)
            | Solid::Sheet(_)
            | Solid::Panel(_)
            | Solid::Dish(_) => true,
            Solid::Composite(c) => c.is_barrel(),
            Solid::Shell(s) => s.plan.depth.is_none(),
            Solid::Route(r) => r.corners.is_empty() || r.rolled || r.is_fair(),
            _ => false,
        };
        Finish {
            ior_milli: 1500,
            metallic: 12,
            roughness: 50,
            crease: if curved { 35 } else { 0 },
            planes: false,
            effect: None,
            texture: None,
            gradient: None,
        }
    })
}

pub(crate) fn mesh_finish(p: &Instance, adaptive: bool) -> Finish {
    let mut f = display(p);
    if adaptive && p.finish.is_none() {
        match &*p.solid {
            Solid::Extrude(e) if e.boundary.rounding.is_some() && e.boundary.tools.is_empty() => {
                f.crease = 40;
            }
            // A two-strip round turns nearly 60° at the middle ring.
            // The entire free section is tangent, including both flat ends.
            Solid::Revolve(b) if b.untrimmed() && b.profile().any(|(_, _, c)| c.is_some()) => {
                f.crease = 90;
            }
            _ => {}
        }
    }
    f
}

pub(crate) struct Shaded {
    pub mesh: Mesh,
    pub normals: Vec<Point>,
}
fn next(i: usize) -> usize {
    if i % 3 == 2 {
        i - 2
    } else {
        i + 1
    }
}
fn root(parent: &mut [usize], mut i: usize) -> usize {
    while i != parent[i] {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}
fn unit(v: Point) -> Point {
    let length = dot(v, v).sqrt().max(f64::MIN_POSITIVE);
    v.map(|c| c / length)
}

pub(crate) fn smooth(m: &Mesh, degrees: u8, planes: bool, solid: &Solid, adaptive: bool) -> Shaded {
    // Join corners only through shared edges. Disconnected fans, even
    // at the same position, cannot bleed light into one another.
    let limit = (degrees as f64).to_radians().cos();
    // A steep curved shoulder may be nearly parallel to the plane
    // closing it. The end plane still needs its own lighting normal.
    let end_planes = matches!(solid, Solid::Route(r) if r.is_fair() && (r.crown.is_some() || r.rim().is_some() || matches!(r.source(), crate::sweep::route::Source::Sections(_))));
    // A barrel has vertical generators only on its curved ends. Split
    // the complete trim, even where the two walls meet at a shallow angle.
    let split_vertical =
        matches!(solid, Solid::Panel(_)) || matches!(solid, Solid::Composite(c) if c.is_barrel());
    let cap = |n: Point| {
        if split_vertical {
            n[2].abs() > 1e-10
        } else {
            n[2].abs() > 1. - 1e-12
        }
    };
    let chamfer = match solid {
        Solid::Composite(c) => c.chamfer_edge(),
        _ => None,
    };
    let mut open = HashMap::new();
    let mut parent: Vec<_> = (0..m.faces.len() * 3).collect();
    let mut normals = Vec::with_capacity(m.faces.len());
    for (t, f) in m.faces.iter().enumerate() {
        let [a, b, c] = f.map(|i| m.vertices[i as usize]);
        let n = unit(cross(sub(b, a), sub(c, a)));
        normals.push(n);
        for k in 0..3 {
            let (a, b) = (f[k], f[(k + 1) % 3]);
            let i = 3 * t + k;
            if let Some(j) = open.remove(&(b, a)) {
                let other = normals[j / 3];
                if degrees > 0
                    && dot(n, other) >= limit
                    && (!(end_planes || split_vertical) || cap(n) == cap(other))
                    && !chamfer
                        .as_ref()
                        .is_some_and(|edge| edge(m.vertices[a as usize], m.vertices[b as usize]))
                {
                    for (x, y) in [(i, next(j)), (next(i), j)] {
                        let r = root(&mut parent, x);
                        parent[r] = root(&mut parent, y);
                    }
                }
            } else {
                open.insert((a, b), i);
            }
        }
    }
    let mut out = Shaded {
        mesh: Mesh::default(),
        normals: vec![],
    };
    let mut ids = vec![u32::MAX; parent.len()];
    for (t, f) in m.faces.iter().enumerate() {
        let p = f.map(|i| m.vertices[i as usize]);
        let face = std::array::from_fn(|k| {
            let id = &mut ids[root(&mut parent, 3 * t + k)];
            if *id == u32::MAX {
                *id = out.normals.len() as u32;
                out.mesh.vertices.push(p[k]);
                out.normals.push([0.; 3]);
            }
            // Corner angles add under subdivision. Long skinny diagonals
            // must not pull highlights toward a particular triangle.
            let a = sub(p[(k + 1) % 3], p[k]);
            let b = sub(p[(k + 2) % 3], p[k]);
            let angle = dot(cross(a, b), normals[t]).atan2(dot(a, b));
            let sum = &mut out.normals[*id as usize];
            for (v, n) in sum.iter_mut().zip(normals[t]) {
                *v += angle * n;
            }
            *id
        });
        out.mesh.faces.push(face);
    }
    for n in &mut out.normals {
        *n = unit(*n)
    }
    if let Solid::Route(route) = solid {
        route.shade_loft(&out.mesh.vertices, &mut out.normals, limit);
    }
    if planes {
        protect_planes(&mut out, &normals);
        if matches!(solid, Solid::Cylinder { .. })
            || matches!(solid, Solid::Revolve(b) if b.untrimmed())
        {
            protect_turn(&mut out, &normals)
        }
    }
    // The flat end of a loft must reflect as a plane, independent of
    // its triangulation. Only the corners actually shared with it are
    // tangent. A split crease retains its separate wall normals.
    if degrees > 0
        && matches!(solid, Solid::Route(r) if r.rolled || (!r.is_fair() && matches!(r.source(), crate::sweep::route::Source::Sections(_))))
    {
        for (face, &n) in out.mesh.faces.iter().zip(&normals) {
            if cap(n) {
                for &v in face {
                    out.normals[v as usize] = n;
                }
            } else if n[2].abs() < 1e-12 {
                // A straight generator between matching profile points
                // fixes the tangent along the wall. Project its endpoints
                // only. A sloping neighbour may share the third corner.
                for i in 0..3 {
                    let [a, b] = [face[i], face[(i + 1) % 3]].map(|v| v as usize);
                    if out.mesh.vertices[a][..2] == out.mesh.vertices[b][..2] {
                        for v in [a, b] {
                            let [x, y, z] = out.normals[v];
                            if z.abs() < 1. - 1e-12 {
                                out.normals[v] = unit([x, y, 0.]);
                            }
                        }
                    }
                }
            }
        }
    }
    if let (Solid::Composite(c), true) = (solid, degrees > 0) {
        c.shade_fillet(&out.mesh.vertices, &mut out.normals);
    }
    if let (Solid::Dish(d), true) = (solid, degrees > 0) {
        for (&v, n) in out.mesh.vertices.iter().zip(&mut out.normals) {
            *n = unit(d.normal(v, *n));
        }
    }
    if let Solid::Panel(p) = solid {
        if degrees > 0 {
            for (&v, n) in out.mesh.vertices.iter().zip(&mut out.normals) {
                *n = unit(p.normal(v, *n));
            }
        }
    }
    // A trimmed turning can still have uninterrupted rims. Its stock
    // check proves every tool stays clear of these arcs. Respect low
    // crease angles chosen for deliberately faceted surfaces.
    if (adaptive || matches!(solid, Solid::Revolve(b) if b.untrimmed()))
        && (out.normals.len() == m.vertices.len()
            || degrees >= 35 && matches!(solid,Solid::Revolve(body) if body.prisms().is_some()))
    {
        match solid {
            Solid::Revolve(body) => body.shade_rounds(&out.mesh.vertices, &mut out.normals),
            Solid::Extrude(p) if p.boundary.tools.is_empty() => {
                if let Some(round) = p.boundary.rounding {
                    for (&point, n) in out.mesh.vertices.iter().zip(&mut out.normals) {
                        *n = round.normal(point);
                    }
                }
            }
            _ => {}
        }
    }
    if let Solid::Extrude(p) = solid {
        if degrees >= 35 {
            p.boundary.shade_arcs(&out.mesh, &mut out.normals);
        }
    }
    if let Solid::Revolve(body) = solid {
        body.shade_blends(&out.mesh.vertices, &mut out.normals, limit);
    }
    out
}

// Compare the short dimension of incident triangles, not their area.
// A long, thin bevel must not steer a reflection on a broad panel.
// Keep ordinary angle weighting on comparable facets such as a cylinder.
fn protect_planes(out: &mut Shaded, normals: &[Point]) {
    let widths: Vec<_> = out
        .mesh
        .faces
        .iter()
        .map(|f| {
            let [a, b, c] = f.map(|i| out.mesh.vertices[i as usize]);
            let [x, y, z] = [sub(b, a), sub(c, a), sub(c, b)];
            let n = cross(x, y);
            (dot(n, n) / dot(x, x).max(dot(y, y)).max(dot(z, z))).sqrt()
        })
        .collect();
    let mut best = vec![None; out.normals.len()];
    for (i, f) in out.mesh.faces.iter().enumerate() {
        for &v in f {
            let target = &mut best[v as usize];
            if target.is_none_or(|j| widths[j] < widths[i]) {
                *target = Some(i)
            }
        }
    }
    for (i, f) in out.mesh.faces.iter().enumerate() {
        for &v in f {
            let target = &mut best[v as usize];
            if let Some(j) = *target {
                if widths[j] < 4. * widths[i] && dot(normals[i], normals[j]) < 1. - 1e-10 {
                    *target = None
                }
            }
        }
    }
    for (n, index) in out.normals.iter_mut().zip(best) {
        if let Some(j) = index {
            *n = normals[j]
        }
    }
}

// Use the local axis of a turned part. The width of a fan triangle
// depends on ring resolution and says nothing about the size of the cap.
// Split creases already have independent normals on either side.
fn protect_turn(out: &mut Shaded, normals: &[Point]) {
    for (face, n) in out.mesh.faces.iter().zip(normals) {
        let p = face.map(|i| out.mesh.vertices[i as usize]);
        if p[0][2] == p[1][2] && p[0][2] == p[2][2] {
            for &v in face {
                out.normals[v as usize] = *n;
            }
            continue;
        }
        let [a, b, c] = p.map(|[x, y, _]| x * x + y * y);
        if a == 0. || (a - b).abs().max((a - c).abs()) > 1e-12 * a {
            continue;
        }
        for (&v, [x, y, _]) in face.iter().zip(p) {
            let n = &mut out.normals[v as usize];
            let r = a.sqrt().copysign(n[0] * x + n[1] * y);
            *n = [x / r, y / r, 0.];
        }
    }
}
