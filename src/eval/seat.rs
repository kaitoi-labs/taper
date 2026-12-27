//! Concentric clearance at a local section of the receiving part.
//! Only complete straight circular walls count, including after booleans.
use super::*;
use crate::{
    mesh::{dot, sub},
    turn::prism::Boundary,
};
use std::f64::consts::TAU;

const EPS: f64 = 1e-7;
type XY = [f64; 2];

fn same(a: XY, b: XY) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < EPS
}

fn boundary(s: &Solid) -> Option<&Boundary> {
    match s {
        Solid::Extrude(e) => Some(&e.boundary),
        Solid::Revolve(b) => b.boundary.as_deref(),
        _ => None,
    }
}

// A cut may have been interrupted by a later slot. Check its actual
// oriented arcs on the resolved boundary, never the original tool size.
fn circle(b: &Boundary, center: XY, z: f64, inside: bool) -> Option<f64> {
    let mut radius: Option<f64> = None;
    let mut turn = 0.;
    for f in &b.faces {
        let ring = &f.rings[0];
        if f.cap.is_some() {
            if (ring[0].a[2] - z).abs() < EPS {
                return None;
            }
            continue;
        }
        let low = ring[0];
        let high = ring[f.upper()];
        if low.a[2] >= z || high.a[2] <= z {
            continue;
        }
        let dist = |p: Point| (p[0] - center[0]).hypot(p[1] - center[1]);
        if low.angle != 0. && same(low.center, center) && (low.angle < 0.) == inside {
            let r = dist(low.a);
            if !same(high.center, center)
                || (dist(high.a) - r).abs() > EPS
                || radius.is_some_and(|v| (v - r).abs() > EPS)
            {
                return None;
            }
            radius = Some(r);
            turn += low.angle.abs();
        }
    }
    if (turn - TAU).abs() > EPS {
        return None;
    }
    let r = radius?;
    // A concentric ring alone cannot exclude an island inside the hole
    // or a second, larger lobe outside a pin. Each arc stays in one quadrant.
    for f in b.faces.iter().filter(|f| f.cap.is_none()) {
        let ring = &f.rings[0];
        let (a, h) = (ring[0], ring[f.upper()]);
        if a.a[2] >= z || h.a[2] <= z {
            continue;
        }
        if a.angle != 0. && same(a.center, center) {
            let distance = (a.a[0] - center[0]).hypot(a.a[1] - center[1]);
            if (inside && distance < r - EPS) || (!inside && distance > r + EPS) {
                return None;
            }
            continue;
        }
        let dist = |p: Point| (p[0] - center[0]).hypot(p[1] - center[1]);
        // Enclose the edge in a box. Decline uncertain cases.
        let (x, y) = (a.a, a.b);
        let d = |i: usize| center[i] - center[i].clamp(x[i].min(y[i]), x[i].max(y[i]));
        if inside {
            if d(0).hypot(d(1)) < r - EPS {
                // A diagonal side can have a bounding box inside the bore
                // while the actual segment stays clear. Only refine a
                // straight vertical wall. Leave uncertain edges rejected.
                let xy = |p: Point| [p[0], p[1]];
                if a.angle != 0.
                    || h.angle != 0.
                    || f.bend.is_some()
                    || xy(a.a) != xy(h.b)
                    || xy(a.b) != xy(h.a)
                    || crate::outline::segment_distance(center, xy(x), xy(y)) < r - EPS
                {
                    return None;
                }
            }
        } else if [x, y, [x[0], y[1], 0.], [y[0], x[1], 0.]]
            .into_iter()
            .any(|p| dist(p) > r + EPS)
        {
            return None;
        }
    }
    Some(r)
}
fn hole(host: &Instance, center: XY, z: f64) -> Option<f64> {
    match &*host.solid {
        Solid::Plate { holes, height, .. } if z > EPS && z < height - EPS => holes
            .iter()
            .find(|h| !h.hex && same([h.x, h.y], center))
            .map(|h| h.radius),
        Solid::Revolve(t) if t.boundary.is_none() && same(center, [0.; 2]) => {
            let r = dimension::diameter(host, z, true).ok()? / 2.;
            (r > EPS).then_some(r)
        }
        solid => circle(boundary(solid)?, center, z, true),
    }
}
pub(super) fn gap(host: &Instance, pin: &Instance, z: f64) -> Option<f64> {
    let axes = host.frame.axes;
    if dot(axes[2], pin.frame.axes[2]).abs() < 1. - 1e-14 {
        return None;
    }
    let offset = sub(pin.frame.point(pin.at), host.frame.point(host.at));
    let center = [dot(offset, axes[0]), dot(offset, axes[1])];
    let bore = hole(host, center, z)?;
    let height = (z - dot(offset, axes[2])) * dot(axes[2], pin.frame.axes[2]);
    let shaft = match &*pin.solid {
        Solid::Cylinder { radius, height: h } if height > EPS && height < h - EPS => *radius,
        Solid::Revolve(t) if t.boundary.is_none() => {
            super::dimension::diameter(pin, height, false).ok()? / 2.
        }
        solid => circle(boundary(solid)?, [0.; 2], height, false)?,
    };
    Some(bore - shaft)
}

/// Discover complete circular seats and an aligned part crossing a
/// representative plane of each. Skip unrepresentable millimetre literals.
pub fn seats(scene: &Scene) -> Result<Vec<(String, String, f64, f64)>> {
    let mut out = vec![];
    let mut budget = 2_000_000usize;
    for host in scene.parts() {
        let mut levels = vec![];
        let cost = match &*host.solid {
            Solid::Plate { height, holes, .. } if !holes.is_empty() => {
                levels.push(*height / 2.);
                1
            }
            Solid::Revolve(t) if t.untrimmed() => {
                // In a counterclockwise profile the bore runs downwards.
                for edge in &t.bands {
                    if edge.a[0] > 0. && edge.a[0] == edge.b[0] && edge.a[1] > edge.b[1] {
                        levels.push((edge.a[1] + edge.b[1]) / 2.);
                    }
                }
                t.bands.len()
            }
            solid => {
                let Some(b) = boundary(solid) else { continue };
                for face in b.faces.iter().filter(|f| f.cap.is_none()) {
                    let ring = &face.rings[0];
                    if ring[0].angle < 0. {
                        levels.push((ring[0].a[2] + ring[face.upper()].a[2]) / 2.)
                    }
                }
                b.faces.len()
            }
        };
        levels.sort_by(f64::total_cmp);
        levels.dedup_by(|a, b| (*a - *b).abs() < EPS);
        for z in levels {
            let z = (z * 1000.).round() / 1000.;
            for pin in scene.parts() {
                if host.path == pin.path {
                    continue;
                }
                budget = budget
                    .checked_sub(cost)
                    .ok_or("seat discovery budget exceeded")?;
                if let Some(clearance) = gap(host, pin, z) {
                    if clearance > EPS
                        && (clearance - (clearance * 1000.).round() / 1000.).abs() < EPS
                    {
                        out.push((host.path.clone(), pin.path.clone(), z, clearance))
                    }
                }
            }
        }
    }
    Ok(out)
}
