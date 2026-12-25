//! Measure the resolved boundary, never a display mesh. Stacks only solve
//! one degree of freedom per target, so chains need no iterative solver.
use super::*;
const EPS: f64 = 1e-7; // millimetres, below the nanometre expression grid

fn span(p: &Instance) -> Result<[f64; 2]> {
    if p.frame.axes[2] != [0., 0., 1.] {
        return Err(format!("{} must be upright", p.path));
    }
    let z = p.at[2] + p.frame.origin[2];
    let (lo, hi) = match &*p.solid {
        Solid::Cylinder { height, .. } | Solid::Plate { height, .. } => (0., *height),
        Solid::Sweep(s) => (0., s.height.mm()),
        Solid::Composite(s) => (s.height[0], s.height[1]),
        Solid::Extrude(s) => s.boundary.z_range(),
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
    };
    Ok([z + lo, z + hi])
}
pub(super) fn diameter(p: &Instance, z: f64, inside: bool) -> Result<f64> {
    let bad = || {
        format!(
            "{} at {z} mm needs one circular section away from profile corners",
            p.path
        )
    };
    let radii = match &*p.solid {
        Solid::Cylinder { height, radius } if z > 0. && z < *height => [0., *radius],
        Solid::Revolve(s) => {
            s.plain_section()?;
            let mut r = [0.; 2];
            let mut n = 0;
            for edge in &s.bands {
                let ([x, a], [y, b]) = (edge.a, edge.b);
                if (a - z).abs() < EPS || (b - z).abs() < EPS {
                    return Err(bad());
                }
                if (a < z) != (b < z) {
                    *r.get_mut(n).ok_or_else(bad)? = x + (y - x) * (z - a) / (b - a);
                    n += 1;
                }
            }
            // The axis edge on a closed solid is implicit.
            if n == 0 {
                return Err(bad());
            }
            r.sort_by(f64::total_cmp);
            r
        }
        _ => return Err(bad()),
    };
    Ok(2. * radii[usize::from(!inside)])
}

pub(super) fn resolve(d: &Design, scene: &mut Scene) -> Result<()> {
    let mut rules = d
        .features
        .iter()
        .filter_map(|f| match &f.op {
            Operation::Dimension(r) => Some((f, r)),
            _ => None,
        })
        .peekable();
    if rules.peek().is_none() {
        return Ok(());
    }
    let parts = &mut scene.instances;
    let ids: BTreeMap<_, _> = parts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.path.clone(), i))
        .collect();
    let index = |name: &str| {
        ids.get(name)
            .copied()
            .ok_or_else(|| format!("unknown part {name}"))
    };
    let mut pending = BTreeMap::new();
    let mut checks = Vec::new();
    for (f, r) in rules {
        let label = format!("line {} ({})", f.line, f.name);
        if r.relation == Relation::Stack {
            let Measure::Gap(a, b) = &r.measure else {
                return Err(format!("{label} requires a gap"));
            };
            let part = |name| index(name).map_err(|e| format!("{label}: {e}"));
            let (low, high) = (part(a)?, part(b)?);
            if r.value.nm() < 0
                || parts[high].at[2] != 0.
                || pending
                    .insert(high, (low, r.value.mm(), label.clone()))
                    .is_some()
            {
                return Err(format!(
                    "{label} needs a nonnegative gap and a single Z driver for {b} at zero"
                ));
            }
        } else {
            checks.push((label, r));
        }
    }
    // Walk each unresolved chain down to its fixed base, then unwind it.
    while let Some((&end, _)) = pending.first_key_value() {
        let mut next = end;
        let mut chain = Vec::new();
        while let Some((base, gap, label)) = pending.remove(&next) {
            chain.push((next, base, gap, label));
            next = base;
        }
        if chain.iter().any(|&(i, ..)| i == next) {
            return Err(format!("cyclic stack at {}", parts[next].path));
        }
        for (upper, lower, gap, label) in chain.into_iter().rev() {
            let extent =
                |i: usize| span(&parts[i]).map_err(|e| format!("{label} cannot measure gap: {e}"));
            let dz = extent(lower)?[1] + gap - extent(upper)?[0];
            if dz.abs() > 10000. + EPS {
                return Err(format!("{label} exceeds the 10 m placement limit"));
            }
            parts[upper].at[2] = dz;
        }
    }
    for (label, r) in checks {
        verify(parts, &index, &label, r)?;
    }
    Ok(())
}

/// Check independent expectations against the final, fully placed scene.
pub fn verify_checks(scene: &Scene, checks: &[(String, Dimension)]) -> Result<()> {
    let parts = scene.parts();
    let index = |name: &str| {
        parts
            .iter()
            .position(|p| p.path == name)
            .ok_or_else(|| format!("unknown part {name}"))
    };
    for (label, r) in checks {
        if r.relation == Relation::Stack {
            return Err(format!("{label} cannot drive placement"));
        }
        verify(parts, &index, label, r)?;
    }
    Ok(())
}

fn measure(
    parts: &[Instance],
    index: &impl Fn(&str) -> Result<usize>,
    rule: &Measure,
) -> Result<f64> {
    Ok(match rule {
        Measure::X(p) | Measure::Y(p) | Measure::Z(p) => {
            let p = &parts[index(p)?];
            let [x, y, z] = p.frame.point(p.at);
            match rule {
                Measure::X(_) => x,
                Measure::Y(_) => y,
                _ => z,
            }
        }
        Measure::Height(p) => {
            let [a, b] = span(&parts[index(p)?])?;
            b - a
        }
        Measure::Gap(a, b) => span(&parts[index(b)?])?[0] - span(&parts[index(a)?])?[1],
        Measure::Clearance(a, b, z) => seat::gap(&parts[index(a)?], &parts[index(b)?], z.mm())
            .ok_or_else(|| {
                format!(
                    "clearance needs a complete concentric seat on {a} for {b} at {} mm",
                    z.mm()
                )
            })?,
        Measure::Diameter(p, z) | Measure::Bore(p, z) => {
            diameter(&parts[index(p)?], z.mm(), matches!(rule, Measure::Bore(..)))?
        }
    })
}

fn verify(
    parts: &[Instance],
    index: &impl Fn(&str) -> Result<usize>,
    label: &str,
    r: &Dimension,
) -> Result<()> {
    let actual = measure(parts, index, &r.measure)
        .map_err(|why| format!("{label} cannot measure: {why}"))?;
    let goal = r.value.mm();
    let equal = r.relation == Relation::Equal;
    if actual < goal - EPS || (equal && actual > goal + EPS) {
        let op = if equal { "==" } else { ">=" };
        return Err(format!(
            "{label} measured {actual:.9} mm, expected {op} {goal} mm"
        ));
    }
    Ok(())
}
