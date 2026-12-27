//! Extents of the resolved solid, independent of display sampling.
use super::*;
use crate::mesh::{dot, sub};

fn local(p: &Instance) -> Result<(f64, f64)> {
    Ok(match &*p.solid {
        Solid::Cylinder { height, .. } | Solid::Plate { height, .. } => (0., *height),
        Solid::Sweep(s) => (0., s.height.mm()),
        Solid::Composite(s) => (s.height[0], s.height[1]),
        Solid::Extrude(s) => s.boundary.z_range(),
        Solid::Route(s) => {
            use crate::sweep::route::Source;
            // Z is monotone between stations. A returning wall ends below
            // its rim, and an inlay only spans its own opening.
            fn range(z: impl Iterator<Item = f64>) -> (f64, f64) {
                z.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                    (lo.min(v), hi.max(v))
                })
            }
            if let Some((_, _, _, rows)) = s.inlay() {
                range(rows.iter().map(|row| row[0]))
            } else {
                match s.source() {
                    Source::Levels(v) => range(v.iter().map(|row| row[2])),
                    Source::Sections(v) => range(v.iter().map(|row| row[0][2])),
                    Source::Guided(_) => return Err(format!("unsupported height on {}", p.path)),
                }
            }
        }
        Solid::Revolve(s) => {
            if let Some(b) = &s.boundary {
                b.z_range()
            } else if s.untrimmed() {
                // Straight bands and quarter rounds are monotone in Z.
                // The profile starts at zero, even on a hollow turn.
                (
                    0.,
                    s.bands
                        .iter()
                        .map(|b| b.a[1].max(b.b[1]))
                        .fold(0., f64::max),
                )
            } else {
                return Err(format!("unsupported height on {}", p.path));
            }
        }
        _ => return Err(format!("unsupported height on {}", p.path)),
    })
}

pub(super) fn span(p: &Instance) -> Result<[f64; 2]> {
    if p.frame.axes[2] != [0., 0., 1.] {
        return Err(format!("{} must be upright", p.path));
    }
    let z = p.at[2] + p.frame.origin[2];
    let (lo, hi) = local(p)?;
    Ok([z + lo, z + hi])
}

/// Maximize the axial and radial projection over a meridian. On a
/// quarter round the two endpoint radii form an orthogonal basis.
/// A maximum inside the arc needs positive components along both.
fn support(body: &crate::turn::Body, radial: f64, axial: f64) -> f64 {
    let project = |[r, z]: [f64; 2]| radial * r + axial * z;
    let mut best = f64::NEG_INFINITY;
    for (a, b, center) in body.profile() {
        let (u, v) = (project(a), project(b));
        best = best.max(u).max(v);
        if let Some(c) = center {
            let origin = project(c);
            if u > origin && v > origin {
                best = best.max(origin + (u - origin).hypot(v - origin));
            }
        }
    }
    best
}

/// Measure about the part origin. Projecting large world coordinates
/// before taking their difference can lose precision on thin features.
fn projected(p: &Instance, datum: &Instance) -> Result<[f64; 2]> {
    let dir = datum.frame.axes[2];
    let [x, y, z] = p.frame.axes.map(|axis| dot(axis, dir));
    let radial = x.hypot(y);
    let interval = |lo: f64, hi: f64, reach: f64| {
        let (a, b) = (z * lo, z * hi);
        [a.min(b) - reach, a.max(b) + reach]
    };
    let limits = if radial < 1e-14 {
        let (a, b) = local(p)?;
        interval(a, b, 0.)
    } else {
        match &*p.solid {
            Solid::Cylinder { radius, height } => interval(0., *height, radial * radius),
            Solid::Plate {
                width,
                depth,
                height,
                bevel,
                ..
            } => {
                // Corner chamfers remove the smaller projected setback.
                let reach =
                    (width * x.abs() + depth * y.abs()) * 0.5 - bevel * x.abs().min(y.abs());
                interval(0., *height, reach)
            }
            Solid::Revolve(t) if t.untrimmed() => [-support(t, radial, -z), support(t, radial, z)],
            _ => {
                return Err(format!(
                    "unsupported projection of {} along {} local Z",
                    p.path, datum.path
                ))
            }
        }
    };
    Ok(limits)
}

pub(super) fn height(p: &Instance, datum: &Instance) -> Result<f64> {
    let [lo, hi] = projected(p, datum)?;
    Ok(hi - lo)
}

pub(super) fn gap(a: &Instance, b: &Instance, datum: &Instance) -> Result<f64> {
    let offset = sub(b.frame.point(b.at), a.frame.point(a.at));
    let top = projected(a, datum)?[1];
    let bottom = projected(b, datum)?[0];
    Ok(dot(offset, datum.frame.axes[2]) + bottom - top)
}
