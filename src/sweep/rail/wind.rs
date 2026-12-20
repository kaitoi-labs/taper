//! Sample a transported winding by guide length. The authored points stay
//! in Path. A C2 interpolant through winding stations defines the solid,
//! independent of mesh resolution, including the terminal cutting planes.
use super::*;

const PER_TURN: usize = 32;
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Winding {
    centers: Vec<[Point; 4]>,
    radial: Vec<[Point; 4]>,
}

// Uniform cubic interpolation with clamped end derivatives. Solve for
// shared Bezier handle offsets, h[i-1]+4h[i]+h[i+1] = p[i+1]-p[i-1].
fn fit(p: &[Point]) -> Vec<[Point; 4]> {
    let n = p.len() - 1;
    // Fifth-order one-sided endpoint derivative, scaled by one third.
    let end = |reverse: bool| {
        let v = |k: usize| if reverse { p[n - k] } else { p[k] };
        let mut h = [0.; 3];
        for (k, a) in [300., -300., 200., -75., 12.].into_iter().enumerate() {
            h = add(h, sub(v(k + 1), v(0)), a / 180.);
        }
        if reverse {
            h.map(|x| -x)
        } else {
            h
        }
    };
    let mut h = vec![[0.; 3]; n + 1];
    h[0] = end(false);
    h[n] = end(true);
    let mut upper = vec![0.; n];
    for i in 1..n {
        upper[i] = 1. / (4. - upper[i - 1]);
        h[i] = sub(sub(p[i + 1], p[i - 1]), h[i - 1]).map(|x| x * upper[i]);
    }
    for i in (1..n).rev() {
        h[i] = add(h[i], h[i + 1], -upper[i]);
    }
    (0..n)
        .map(|i| {
            [
                p[i],
                add(p[i], h[i], 1.),
                add(p[i + 1], h[i + 1], -1.),
                p[i + 1],
            ]
        })
        .collect()
}

fn transport(u: Point, f: Point, g: Point) -> Result<Point> {
    if dot(f, g) < 0.7 {
        return Err("coil or lead turns too sharply. Ease the bend or change the phase".into());
    }
    Ok(unit(add(u, add(f, g, 1.), -dot(u, g) / (1. + dot(f, g)))))
}

// Include the free leads in the same interpolant and clearance check.
// Reverse the station list to reuse the construction at the other end.
fn extend(
    points: &mut Vec<Point>,
    radial: &mut Vec<Point>,
    target: Point,
    control: Option<Point>,
) -> Result<()> {
    let i = points.len() - 1;
    let end = points[i];
    // Match the speed as well as the direction at the end of the coil.
    // Very different station spacing otherwise forces a kink in the fit.
    let step = add(
        sub(end, points[i - 1]),
        add(
            sub(end, points[i - 1]),
            sub(points[i - 2], points[i - 1]),
            1.,
        ),
        0.5,
    );
    let mut f = unit(step);
    let mut u = unit(add(radial[i], f, -dot(radial[i], f)));
    let length = norm(sub(end, target));
    if length < 1e-6 {
        return Err("coil terminal coincides with its last turn".into());
    }
    let poles = [
        end,
        add(
            end,
            f,
            (norm(step) * PER_TURN as f64 / 3.).clamp(0.2 * length, 0.65 * length),
        ),
        control.unwrap_or_else(|| add(end, sub(target, end), 0.65)),
        target,
    ];
    for j in 1..=PER_TURN {
        let (p, d, _) = bezier(poles, j as f64 / PER_TURN as f64);
        if norm(d) < 1e-9 {
            return Err(
                "lead has a stationary point. Move its control away from the terminal".into(),
            );
        }
        let next = unit(d);
        u = transport(u, f, next)?;
        points.push(p);
        radial.push(u);
        f = next;
    }
    Ok(())
}

impl Winding {
    pub(super) fn new(
        guide: &[[Length; 3]],
        r: f64,
        a: Length,
        turns: u8,
        left: bool,
        phase: i16,
        leads: Option<&[[Length; 3]]>,
    ) -> Result<Self> {
        let a = a.positive("coil radius")?.mm();
        if !(1..=MAX_TURNS).contains(&turns) || r >= a {
            return Err(
                format!("coil needs 1 to {MAX_TURNS} turns and a centerline radius larger than the wire radius"),
            );
        }
        let (axis, length) =
            validate(guide, r + a, None).map_err(|e| format!("coil guide envelope: {e}"))?;
        let n = PER_TURN * usize::from(turns);
        if length <= 2. * r * f64::from(turns) {
            return Err("coil pitch too small. Reduce turns or lengthen the guide".into());
        }
        // Invert cumulative chord length on a fine grid, keeping each
        // guide join. Rotation-minimizing transport avoids twisting at
        // inflections or whenever a tangent approaches a coordinate axis.
        let spans = (guide.len() - 1) / 3;
        let at = |t: f64| {
            let i = (t as usize).min(spans - 1);
            let (p, d, _) = cubic(&guide[3 * i..], t - i as f64);
            (p, unit(d))
        };
        let m = spans * 256;
        let mut arc = vec![0.];
        let (mut last, mut f) = at(0.);
        for i in 1..=m {
            let p = at(i as f64 / 256.).0;
            arc.push(arc[i - 1] + norm(sub(p, last)));
            last = p;
        }
        let mut u = unit(add(axis, f, -dot(axis, f)));
        let mut centers = Vec::with_capacity(n + 1);
        let mut radial = Vec::with_capacity(n + 1);
        for k in 0..=n {
            let s = arc[m] * (k as f64 / n as f64);
            let i = arc.partition_point(|x| *x <= s).min(m) - 1;
            let (p, g) = at((i as f64 + (s - arc[i]) / (arc[i + 1] - arc[i])) / 256.);
            u = transport(u, f, g)?;
            f = g;
            let angle = TAU * ((k % PER_TURN) as f64 / PER_TURN as f64);
            let (sn, cs) =
                (f64::from(phase).to_radians() + if left { -angle } else { angle }).sin_cos();
            let offset = add(u.map(|x| x * cs), cross(g, u), sn);
            radial.push(offset);
            centers.push(add(p, offset, a));
        }
        if let Some(points) = leads {
            let tips = match points {
                [a, b] => [(b, None), (a, None)],
                [a, u, v, b] => [(b, Some(v)), (a, Some(u))],
                _ => {
                    return Err(
                        "leads requires two terminals with an optional pair of control points"
                            .into(),
                    )
                }
            };
            for (target, control) in tips {
                extend(
                    &mut centers,
                    &mut radial,
                    target.map(Length::mm),
                    control.map(|q| q.map(Length::mm)),
                )?;
                centers.reverse();
                radial.reverse();
            }
        }
        Ok(Self {
            centers: fit(&centers),
            radial: fit(&radial),
        })
    }
    pub(super) fn extent(&self) -> f64 {
        self.centers
            .iter()
            .flatten()
            .map(|p| p[0].abs())
            .fold(0., f64::max)
    }
    pub(super) fn length(&self, r: f64) -> Result<f64> {
        // Derivative and radial vector are convex combinations of these
        // controls. A common open half-space for their cross products
        // keeps the projected section axis away from zero between knots.
        for (p, u) in self.centers.iter().zip(&self.radial) {
            let axis = cross(sub(p[1], p[0]), u[0]);
            if p.windows(2).any(|q| {
                u.iter()
                    .any(|&v| dot(axis, cross(sub(q[1], q[0]), v)) <= 0.)
            }) {
                return Err("coil section frame folds. Ease the guide or change the phase".into());
            }
        }
        check(&self.centers, r, 4, None, false)
            .map(|x| x.1)
            .map_err(|e| format!("coil winding: {e}. Reduce turns or ease the bend"))
    }
    pub(super) fn frame(&self, t: f64) -> (Point, Point, Point) {
        let s = t * PER_TURN as f64;
        let i = (s as usize).min(self.centers.len() - 1);
        let (p, d, _) = bezier(self.centers[i], s - i as f64);
        let u = bezier(self.radial[i], s - i as f64).0;
        let f = unit(d);
        (p, unit(add(u, f, -dot(u, f))), f)
    }
}
