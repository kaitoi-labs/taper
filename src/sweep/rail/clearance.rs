//! Conservative curvature and pairwise clearance checks for cubic spans.
use super::*;

// Width reference and upper bounds on half-spans at both ends.
type Guide = (Point, [[f64; 2]; 2]);

// Bound derivative and curvature over each interval. Two sections cannot
// meet if the centers are far enough apart, or their separation along the
// initial tangent grows faster than the normal disks can tilt together.
pub(in crate::sweep) fn validate(
    points: &[[Length; 3]],
    r: f64,
    guide: Option<Guide>,
) -> Result<(Point, f64)> {
    if !(4..=MAX_POLES).contains(&points.len()) || !(points.len() - 1).is_multiple_of(3) {
        return Err("rail expects 4, 7, ... or 25 cubic control points".into());
    }
    let spans = points
        .windows(4)
        .step_by(3)
        .map(|p| std::array::from_fn(|i| p[i].map(Length::mm)))
        .collect::<Vec<_>>();
    check(&spans, r, 64, guide, true)
}

pub(super) fn check(
    points: &[[Point; 4]],
    r: f64,
    n: usize,
    guide: Option<Guide>,
    needs_axis: bool,
) -> Result<(Point, f64)> {
    let limits = |j: usize, [a, b]: [[f64; 2]; 2]| -> [f64; 2] {
        std::array::from_fn(|i| {
            // Take the larger end of this parameter interval.
            let t = (j + usize::from(b[i] > a[i])) as f64 / (n * points.len()) as f64;
            a[i] + (b[i] - a[i]) * t
        })
    };
    let dt = 1. / n as f64;
    let mut sections = vec![];
    let mut length = 0.;
    let mut prev: Option<Point> = None;

    for (span, p) in points.iter().enumerate() {
        if let Some(end) = prev {
            let start = unit(bezier(*p, 0.).1);
            if norm(sub(start, end)) > 1e-10 {
                return Err(format!("rail joins must share the same tangent. Align the handles either side of control point {} in the same direction of travel", 3*span+1));
            }
        }
        for i in 0..n {
            let t = i as f64 * dt;
            let (_, a, da) = bezier(*p, t);
            let (center, d, _) = bezier(*p, t + 0.5 * dt);
            let (_, b, db) = bezier(*p, t + dt);
            let accel = norm(da).max(norm(db));
            let speed = norm(d);
            let delta = accel * dt / 2.;
            if speed <= delta + 1e-8 {
                return Err("rail has a stationary or unresolved tangent".into());
            }
            let curvature = accel / (speed - delta).powi(2);
            let spread = (delta / speed).asin();
            let f = unit(d);
            // T' is acceleration perpendicular to the tangent, divided
            // by speed squared (derivative with respect to arc length).
            // Acceleration is linear. Bound its projection at both ends
            // and allow for motion of the tangent within the interval.
            let across = guide.map_or(0., |(g, _)| {
                let project = |a| (dot(a, g) - dot(g, f) * dot(a, f)).abs();
                (project(da).max(project(db)) + 2. * accel * spread) / (speed - delta).powi(2)
            });
            sections.push((
                center,
                (speed + delta) * dt / 2.,
                f,
                spread,
                curvature,
                across,
            ));
            length += dt * (norm(a) + 4. * speed + norm(b)) / 6.;
            prev = Some(unit(b));
        }
    }
    // A short run of intervals fits inside a ball centered at its
    // middle sample. Only skip distant runs once the tangent test can
    // never certify another pair (the accumulated tilt exceeds 90°).
    const RUN: usize = 32;
    let balls = sections
        .chunks(RUN)
        .map(|block| {
            let c = block[block.len() / 2].0;
            let bound = block
                .iter()
                .map(|s| norm(sub(s.0, c)) + s.1)
                .fold(0., f64::max);
            (c, bound)
        })
        .collect::<Vec<_>>();
    for (i, &(p, reach, t, angle, _, _)) in sections.iter().enumerate() {
        let (mut tilt, mut bend, mut across) = (0_f64, 0_f64, 0_f64);
        for (b, &(c, bound)) in balls.iter().enumerate().skip(i / RUN) {
            let offset = sub(p, c);
            if tilt >= PI / 2. && dot(offset, offset) > (reach + bound + 2. * r).powi(2) {
                continue;
            }
            let first = i.max(b * RUN);
            let stop = sections.len().min((b + 1) * RUN);
            for (j, &(q, span, u, width, k, kg)) in
                sections.iter().enumerate().take(stop).skip(first)
            {
                if tilt < PI / 2. {
                    tilt = tilt.max((dot(t, u).clamp(-1., 1.)).acos() + angle + width);
                    bend = bend.max(k);
                    across = across.max(kg);
                }
                let gap = sub(q, p);
                if dot(gap, gap) <= (2. * r + reach + span).powi(2)
                    && tilt.min(PI).cos() <= r * bend
                {
                    if let Some((g, dims)) = guide.filter(|_| tilt < PI / 2.) {
                        let [w, h] = limits(j, dims);
                        // Project the later section onto the first tangent.
                        // T' is perpendicular to T, so its component along
                        // the later tangent is bounded by 2 * tilt * bend.
                        let a = (dot(g, u).abs() + width).min(1.);
                        let denom = (1. - a * a).sqrt();
                        let growth =
                            h * bend + w * (across + a * (2. * tilt).min(1.) * bend) / denom;
                        if tilt.cos() > growth + 1e-10 {
                            continue;
                        }
                    }
                    // The center spheres may overlap while the disks are
                    // disjoint. Project both disks onto the center line.
                    let conflict = || {
                        if !needs_axis {
                            let n = sections.len();
                            let at = |k| 100. * (k as f64 + 0.5) / n as f64;
                            if i == j {
                                return format!("wire diameter leaves too little clearance within interval {} of {n} near {:.2}% of the cable",i+1,at(i));
                            }
                            return format!("wire diameter leaves too little clearance near {:.2}% and {:.2}% of the cable (intervals {} and {} of {n})",at(i),at(j),i+1,j+1);
                        }
                        let (a, b) = (i / n + 1, j / n + 1);
                        if guide.is_some() {
                            return format!("cannot certify section clearance at spans {a} and {b}. Widen the bend, reduce the section or align its width guide across the bend");
                        }
                        // A sufficient bound can fail even without a collision.
                        // Only claim a tight bend when an actual sample proves it.
                        for k in i..=j {
                            let t = (k % n) as f64 / n as f64;
                            let (_, v, acc) = bezier(points[k / n], t);
                            let radius = norm(v).powi(3) / norm(cross(v, acc));
                            if radius <= r {
                                return format!("span {} near {:.0}% has a sampled bend radius of {radius:.6}mm for a {r:.6}mm wire radius. Widen this return", k / n + 1, 100.*t);
                            }
                        }
                        if a == b {
                            format!("cannot certify the bend in span {a} near {:.0}% at wire diameter {:.6}mm. Spread the handles",100.*(i%n)as f64/n as f64,2.*r)
                        } else {
                            format!("cannot certify clearance between spans {a} and {b} at wire diameter {:.6}mm. Open the return or separate the spans",2.*r)
                        }
                    };
                    if norm(gap) <= reach + span {
                        return Err(conflict());
                    }
                    let along = unit(gap);
                    let width_along = |v: Point, angle: f64, idx| {
                        let disk = r * (norm(cross(v, along)) + angle).min(1.);
                        let Some((g, dims)) = guide else {
                            return disk;
                        };
                        let [w, h] = limits(idx, dims);
                        // Project both axes of the containing rectangle,
                        // including the full motion of the reference frame.
                        let d = dot(g, v);
                        let n = norm(cross(v, g)) - angle;
                        if n <= 0. {
                            return disk;
                        }
                        let x = (dot(g, along) - d * dot(v, along)).abs() + 2. * angle;
                        let y = dot(cross(v, g), along).abs() + angle;
                        disk.min((w * x + h * y) / n)
                    };
                    if norm(gap)
                        <= reach + span + width_along(t, angle, i) + width_along(u, width, j)
                    {
                        return Err(conflict());
                    }
                }
            }
        }
    }
    if !needs_axis {
        return Ok(([0.; 3], length));
    }
    // Prefer a coordinate axis. A route visiting X, Y and Z directions
    // can still have a stable frame with a diagonal reference.
    let worst = |axis: Point| {
        sections
            .iter()
            .map(|&(_, _, f, spread, _, _)| dot(axis, f).abs() + spread)
            .fold(0., f64::max)
    };
    if let Some((axis, _)) = guide {
        if worst(axis) >= 0.999 {
            return Err(
                "section guide approaches the path tangent, choose a different guide axis".into(),
            );
        }
        return Ok((axis, length));
    }
    for axes in [
        &[[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]][..],
        &[[1., 1., 1.], [1., 1., -1.], [1., -1., 1.], [-1., 1., 1.]][..],
    ] {
        let axis = axes
            .iter()
            .copied()
            .map(unit)
            .min_by(|&a, &b| worst(a).total_cmp(&worst(b)))
            .unwrap();
        if worst(axis) < 0.999 {
            return Ok((axis, length));
        }
    }
    Err("rail needs a stable section frame".into())
}
