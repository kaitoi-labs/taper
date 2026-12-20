//! Balanced wire sections can protrude beyond the nominal radius. Retain
//! ordinary sampling wherever the mesh has too little room for that change.
//! Box overlap requests a fallback. Assembly delivery can retain the
//! balanced grid for pairs already penetrating away from the caps.
use super::*;
use crate::eval::Solid;

// A flat binary hierarchy per placement. Leaves [n, 2n) each bound
// one triangle. Index 1 bounds the part. No per-node allocation.
#[derive(Clone, Copy)]
struct Bounds(Point, Point);

impl Bounds {
    fn overlaps(self, b: Self, margin: f64) -> bool {
        (0..3).all(|d| self.1[d] + margin >= b.0[d] && b.1[d] + margin >= self.0[d])
    }
}
fn tree(p: &Instance, m: &Mesh) -> Vec<Bounds> {
    let n = m.faces.len();
    let mut nodes = vec![Bounds([0.; 3], [0.; 3]); 2 * n];
    let points: Vec<_> = m.vertices.iter().map(|&v| placed(p, v)).collect();
    for (i, &face) in m.faces.iter().enumerate() {
        let [a, b, c] = face.map(|j| points[j as usize]);
        nodes[n + i] = Bounds(
            std::array::from_fn(|d| a[d].min(b[d]).min(c[d])),
            std::array::from_fn(|d| a[d].max(b[d]).max(c[d])),
        );
    }
    for i in (1..n).rev() {
        let (a, b) = (nodes[2 * i], nodes[2 * i + 1]);
        nodes[i] = Bounds(
            std::array::from_fn(|d| a.0[d].min(b.0[d])),
            std::array::from_fn(|d| a.1[d].max(b.1[d])),
        );
    }
    nodes
}

fn near(
    (a, i): (&[Bounds], usize),
    (b, j): (&[Bounds], usize),
    margin: f64,
    work: &mut usize,
    test: &impl Fn(usize) -> bool,
) -> bool {
    if *work == 0 {
        return true;
    }
    *work -= 1;
    let (x, y) = (a[i], b[j]);
    if !x.overlaps(y, margin) {
        return false;
    }
    // Split the larger box. Long thin triangles otherwise force many
    // comparisons against both children of an already small strip.
    let diagonal2 = |Bounds(lo, hi): Bounds| {
        let d = sub(hi, lo);
        dot(d, d)
    };
    if i * 2 < a.len() && (j * 2 >= b.len() || diagonal2(x) > diagonal2(y)) {
        return [2 * i, 2 * i + 1]
            .into_iter()
            .any(|k| near((a, k), (b, j), margin, work, test));
    }
    if j * 2 < b.len() {
        return [2 * j, 2 * j + 1]
            .into_iter()
            .any(|k| near((a, i), (b, k), margin, work, test));
    }
    test(j - b.len() / 2)
}

// A tilted triangle's box can cover a whole spring. Project both the
// triangle and the padded strip onto the face normal. A collapsed normal
// cannot prove separation. The extra margin covers placement rounding.
fn separates([a, b, c]: [Point; 3], x: Point, y: Point, reach: f64) -> bool {
    let n = cross(sub(b, a), sub(c, a));
    let d = |p| dot(sub(p, a), n);
    let pad = 8.
        * f64::from(f32::EPSILON)
        * (1. + dot(a, a).sqrt() + dot(x, x).sqrt() + dot(y, y).sqrt());
    let gap = (reach + pad) * dot(n, n).sqrt();
    d(x).min(d(y)) > gap + 0_f64.max(d(b)).max(d(c))
        || d(x).max(d(y)) < -gap + 0_f64.min(d(b)).min(d(c))
}

// In assembly mode only, an existing penetration can make a pair's
// clearance fallback redundant. Look for a point on the other mesh
// well inside the wire. Missing a witness costs triangles, never a gap.
fn penetrates(
    wire: &Instance,
    other: &Instance,
    m: &Mesh,
    tree: &[Bounds],
    margin: f64,
    work: &mut usize,
) -> bool {
    let Solid::Tube(t) = &*wire.solid else {
        return false;
    };
    let r = t.radius - margin;
    if *work == 0 || r <= 0. || matches!(&*other.solid, Solid::Tube(_)) {
        return false;
    }
    let center = |s| placed(wire, t.frame(s)[0]);
    let ends = [center(0.), center(t.spans() as f64)];
    // An interior centerline ball is contained in the sweep when
    // neither end can be the nearest point of the rail.
    // An extra division avoids repeatedly landing on grid boundaries.
    let samples = 48 * t.spans() + 1;
    // Alternate ends so a supported terminal is found before the
    // probe budget runs out, whichever way the path was authored.
    // Reuse the triangle tree. A long casting can have thousands of
    // faces far from the centerline ball. Skip entire distant branches.
    let mut pending = Vec::new();
    for probe in 1..samples {
        let i = if probe % 2 == 1 {
            probe.div_ceil(2)
        } else {
            samples - probe / 2
        };
        if *work == 0 {
            return false;
        }
        *work -= 1;
        let p = center(i as f64 * t.spans() as f64 / samples as f64);
        if !tree[1].overlaps(Bounds(p, p), r) {
            continue;
        }
        if ends
            .iter()
            .any(|&q| dot(sub(p, q), sub(p, q)) <= 4. * t.radius * t.radius)
        {
            continue;
        }
        pending.push(1usize);
        while let Some(i) = pending.pop() {
            if *work == 0 {
                return false;
            }
            *work -= 1;
            if !tree[i].overlaps(Bounds(p, p), r) {
                continue;
            }
            if i < m.faces.len() {
                pending.extend([2 * i, 2 * i + 1]);
                continue;
            }
            let face = m.faces[i - m.faces.len()];
            let [a, b, c] = face.map(|k| sub(placed(other, m.vertices[k as usize]), p));
            let n = cross(sub(b, a), sub(c, a));
            // Project the ball center onto the face. Only accept an
            // interior projection closer than the reduced radius.
            if dot(n, a).powi(2) >= r * r * dot(n, n) {
                continue;
            }
            if [(a, b), (b, c), (c, a)]
                .iter()
                .all(|&(u, v)| dot(n, cross(u, v)) > 0.)
            {
                return true;
            }
        }
    }
    false
}

// A cylinder lies in the convex hull of its end disks. Testing both
// centers with the full radius covers tilt, offset and reflection.
fn clears_bore(wire: &Instance, other: &Instance, bore: Option<f64>) -> bool {
    let (Some(limit), Solid::Cylinder { radius, height }) = (bore, &*other.solid) else {
        return false;
    };
    let origin = placed(wire, [0.; 3]);
    [0., *height].into_iter().all(|z| {
        let p = placed(other, [0., 0., z]);
        let d = cross(sub(p, origin), wire.frame.axes[2]);
        let reserve = 8.
            * f64::from(f32::EPSILON)
            * (1. + limit + dot(p, p).sqrt() + dot(origin, origin).sqrt());
        dot(d, d).sqrt() + radius + reserve < limit
    })
}

// A long diagonal lead can fill its bounding box with empty space. Use
// the radial direction to the strip midpoint as a separating axis. A
// cubic lies inside its control hull and every section inside its disk.
fn clears_lead(other: &Instance, x: Point, y: Point, reach: f64, sag: f64) -> bool {
    let Solid::Tube(t) = &*other.solid else {
        return false;
    };
    let crate::sweep::rail::Path::Cubic(p) = t.path() else {
        return false;
    };
    let pole = |q: &[crate::design::Length; 3]| placed(other, q.map(crate::design::Length::mm));
    let a = pole(&p[0]);
    let d = sub(pole(p.last().unwrap()), a);
    // A short or axis-aligned lead already has a tight box.
    if d.iter().filter(|q| q.abs() > reach).count() < 2 {
        return false;
    }
    let mid = std::array::from_fn(|k| (x[k] + y[k]) * 0.5);
    let axis = cross(d, cross(sub(mid, a), d));
    let gap = dot(sub(x, a), axis).min(dot(sub(y, a), axis));
    let pad = (reach + t.radius + t.balanced_limit(sag)) * dot(axis, axis).sqrt();
    gap > pad && p.iter().all(|q| dot(sub(pole(q), a), axis) < gap - pad)
}

pub(super) fn protect(
    scene: &Scene,
    batch: &mut Batch,
    quality: Resolution,
    mut placed: usize,
    assembly: bool,
    lightweight: bool,
) -> Result<()> {
    let Some(sag) = quality.adaptive else {
        return Ok(());
    };
    let parts = scene.parts();
    let wire = |p: &Instance| matches!(&*p.solid, Solid::Tube(_));
    if !parts.iter().any(wire) {
        return Ok(());
    }
    if let [p] = parts {
        if let Solid::Tube(tube) = &*p.solid {
            tube.economize(quality.wire_target(tube, sag), &mut batch.shapes[0]);
        }
        return Ok(());
    }
    let bounds = parts
        .iter()
        .zip(&batch.indices)
        .map(|(p, &i)| tree(p, &batch.shapes[i]))
        .collect::<Vec<_>>();
    let mut work = crate::mesh::MAX_TRIANGLES;
    let mut refinement = work;
    // Bound the extra work independently. Exhaustion retains the fallback.
    let mut probes = if assembly {
        crate::mesh::MAX_TRIANGLES
    } else {
        0
    };
    let mut copies = vec![0usize; batch.shapes.len()];
    for &idx in &batch.indices {
        copies[idx] += 1;
    }
    for (i, (p, &idx)) in parts.iter().zip(&batch.indices).enumerate() {
        let Solid::Tube(tube) = &*p.solid else {
            continue;
        };
        if copies[idx] == 0 {
            continue;
        }
        let wire_sag = quality.wire_target(tube, sag);
        // Screen gaps with the full two-sided allowance. A penetration
        // witness only needs to cover the balanced wire's actual reach.
        let margin = sag + wire_sag;
        let wire_error = tube.balanced_limit(wire_sag);
        let bore = if assembly { tube.clear_bore() } else { None };
        let mut unresolved = |a: usize, b: usize, budget: &mut usize| {
            a != b
                && near((&bounds[a], 1), (&bounds[b], 1), margin, budget, &|_| true)
                && !clears_bore(&parts[a], &parts[b], bore)
                && !penetrates(
                    &parts[a],
                    &parts[b],
                    &batch.shapes[batch.indices[b]],
                    &bounds[b],
                    // A triangle on an inscribed cylinder lies inside the
                    // analytic solid. Keep a 12-sided chord allowance.
                    wire_error
                        + match &*parts[b].solid {
                            Solid::Cylinder { radius, .. } if lightweight => {
                                sag.min(radius * 0.035)
                            }
                            _ => sag,
                        },
                    &mut probes,
                )
        };
        if (0..parts.len()).any(|j| unresolved(i, j, &mut work)) {
            // Every instance of a shared solid must use the same mesh.
            // Bound a whole strip by its axis segment padded by the
            // largest possible ring radius plus the two error envelopes.
            // Use all neighbors, including any beyond the first hit.
            let cost = copies[idx].saturating_mul(bounds.len());
            let local = if assembly && cost <= work {
                work -= cost;
                let mut neighbors = vec![];
                for (j, &shape) in batch.indices.iter().enumerate() {
                    if shape != idx {
                        continue;
                    }
                    for (k, tree) in bounds.iter().enumerate() {
                        if bounds[j][1].overlaps(tree[1], margin) && unresolved(j, k, &mut work) {
                            // Other wires may already have changed since the
                            // trees were built. Keep their original bounds.
                            let fixed = (!wire(&parts[k])).then(|| &batch.shapes[batch.indices[k]]);
                            neighbors.push((&parts[j], &parts[k], tree, fixed));
                        }
                    }
                }
                let resolve = |work: &mut usize, refine: bool| {
                    tube.connected(wire_sag, lightweight, &mut |a, b| {
                        neighbors.iter().any(|&(instance, neighbor, other, fixed)| {
                            let (x, y) = (super::placed(instance, a), super::placed(instance, b));
                            if *work == 0 {
                                return true;
                            }
                            *work -= 1;
                            // Fixed neighbors already have their final mesh.
                            // Another wire may still move by the full chord.
                            let reach = if lightweight {
                                tube.radius
                                    + wire_error
                                    + sag
                                    + if fixed.is_some() { wire_error } else { sag }
                            } else {
                                tube.radius + wire_sag + margin
                            };
                            if clears_lead(neighbor, x, y, reach, sag) {
                                return false;
                            }
                            let strip = Bounds(
                                std::array::from_fn(|d| x[d].min(y[d])),
                                std::array::from_fn(|d| x[d].max(y[d])),
                            );
                            near((&[strip; 2], 1), (other, 1), reach, work, &|f| {
                                !refine
                                    || !fixed.is_some_and(|mesh| {
                                        let face = mesh.faces[f].map(|i| {
                                            super::placed(neighbor, mesh.vertices[i as usize])
                                        });
                                        separates(face, x, y, reach)
                                    })
                            })
                        })
                    })
                };
                // Only retry before the dense fallback. Give the extra
                // pass its own budget so later wires keep theirs.
                resolve(&mut work, lightweight).or_else(|| {
                    if lightweight || refinement == 0 || neighbors.iter().all(|n| n.3.is_none()) {
                        None
                    } else {
                        resolve(&mut refinement, true)
                    }
                })
            } else {
                None
            };
            let replacement = match local {
                Some(m) => m,
                None => tube.constrained(quality.radial, wire_sag, lightweight)?,
            };
            replacement.validate()?;
            placed -= copies[idx] * batch.shapes[idx].faces.len();
            let (n, faces) = (copies[idx], replacement.faces.len());
            let available = crate::mesh::MAX_TRIANGLES - placed;
            if faces > available / n {
                return Err(format!(
                    "{}: mesh budget exceeded after wire clearance fallback. \
                     {n} placements need {faces} triangles each. {available} triangles available for this wire.",
                    p.path
                ));
            }
            placed += n * faces;
            batch.shapes[idx] = replacement;
            copies[idx] = 0;
        }
    }
    // Keep the original contact search and its work budget independent
    // of wire compaction. A zero count marks a constrained shape.
    for (p, &idx) in parts.iter().zip(&batch.indices) {
        if let Solid::Tube(tube) = &*p.solid {
            if copies[idx] != 0 {
                tube.economize(quality.wire_target(tube, sag), &mut batch.shapes[idx]);
                copies[idx] = 0;
            }
        }
    }
    Ok(())
}
