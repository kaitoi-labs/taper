//! Mesh-only sampling for round wire. The fitted surface always uses the
//! original centerline, section and end planes.
use super::rail::{Path, Tube};
use super::*;
use crate::mesh::{cross, dot, sub, MAX_TRIANGLES};

const HELIX_SECTION: usize = 12;
const HELIX_STEPS: usize = 39;

type Frame = [Point; 3];

fn tangent([_, u, v]: Frame) -> Point {
    cross(u, v)
}

// A polygon with the disk's area straddles the circle. Its vertices cost
// some of the outward tolerance, its edge midpoints some of the inward.
struct Budget {
    inside: f64,
    outside: f64,
}
impl Budget {
    fn ratio(&self, bend: f64, radial: f64) -> f64 {
        ((bend - radial) / self.inside).max((bend + radial) / self.outside)
    }
}

impl Tube {
    // Each strip lies inside the capsule around its centerline chord.
    // The shortest chord radius and largest allowed ring cover shared
    // copies too, even if another neighbor forces an inscribed grid.
    pub(crate) fn clear_bore(&self) -> Option<f64> {
        let Path::Helix { radius, .. } = self.path() else {
            return None;
        };
        let a = TAU / HELIX_SECTION as f64;
        Some(radius.mm() * (PI / HELIX_STEPS as f64).cos() - self.radius * (a / a.sin()).sqrt())
    }

    pub(crate) fn balanced_limit(&self, sag: f64) -> f64 {
        sag.min(self.radius * 0.12)
    }

    fn accurate(&self, mesh: &Mesh) -> bool {
        (mesh.volume() / self.volume() - 1.).abs() <= 0.0048
    }

    // A small volume miss can take a balanced wire straight from a loose
    // chord to 2% of its radius. Try one grid between those extremes.
    pub(crate) fn economize(&self, sag: f64, mesh: &mut Mesh) {
        let target = self.balanced_limit(sag);
        // Leave a quarter of the allowance for the original 2% grid.
        if !matches!(self.path(), Path::Cubic(_))
            || target * 0.25 < self.radius * 0.02
            || !self.clears(self.radius + target)
        {
            return;
        }
        if let Ok(trial) = self.balanced(target * 0.75, None, false) {
            if trial.faces.len() < mesh.faces.len()
                && self.accurate(&trial)
                && trial.validate().is_ok()
                && self
                    .balanced(target, None, false)
                    .is_ok_and(|first| !self.accurate(&first))
            {
                *mesh = trial;
            }
        }
    }

    // For a single guide span, trading a few strips per turn for a rounder
    // section can reduce both triangle count and volume error. Keep the
    // original contact grid unless the inscribed alternative improves both.
    pub(crate) fn constrained(&self, n: usize, sag: f64, lightweight: bool) -> Result<Mesh> {
        let original = self.compact(n, sag, false)?;
        if lightweight
            && matches!(self.path(), Path::Coil { guide, leads: None, .. } if guide.len() == 4)
            && original.faces.len() > 2 * 48 * 54 * self.spans()
        {
            if let Ok(trial) = self.inscribed(n, Some(sag), 48, 54) {
                let error = |m: &Mesh| (m.volume() - self.volume()).abs();
                if trial.faces.len() < original.faces.len()
                    && error(&trial) < error(&original)
                    && trial.validate().is_ok()
                {
                    return Ok(trial);
                }
            }
        }
        Ok(original)
    }

    pub(crate) fn compact(&self, n: usize, sag: f64, allow_expansion: bool) -> Result<Mesh> {
        let r = self.radius;
        // Limit the relative change for thin wires at coarse settings.
        let mut target = self.balanced_limit(sag);
        // A wire can approach itself without any other solid in the scene.
        // Reuse the path clearance test for an envelope covering the extra reach.
        let mut balanced = allow_expansion && self.clears(r + target);
        if !balanced && allow_expansion && !matches!(self.path(), Path::Cubic(_)) {
            target *= 0.5;
            balanced = self.clears(r + target);
        }
        if !balanced {
            // A stretched winding can keep its inscribed rings and spend
            // less of the budget along the path. Check both chord and
            // volume before using the shorter grid near other solids.
            if matches!(self.path(), Path::Coil { radius, leads: None, .. } if sag >= radius.mm() / 32.)
            {
                if let Some(mesh) = self
                    .inscribed(n, Some(sag), 44, 40)
                    .ok()
                    .filter(|m| self.accurate(m))
                {
                    return Ok(mesh);
                }
            }
            target = sag;
        }
        // Equal section areas alone do not recover volume lost along a
        // curved path. Refine only when needed, keeping a small reserve
        // below 0.5% for integration and output rounding.
        let mut finer_section = false;
        for _ in 0..4 {
            let mesh = if balanced {
                self.balanced(target, None, false)?
            } else if finer_section {
                self.inscribed(n, Some(target), 48, 64)?
            } else {
                self.mesh(n, Some(target))?
            };
            if self.accurate(&mesh) {
                return Ok(mesh);
            }
            // An inscribed 44-gon loses 0.34% of the section. A 64-step
            // turn can lose another 0.16%. Try a 48-gon before splitting
            // the entire path. Keep the same chord and clearance limits.
            if !balanced && !finer_section && matches!(self.path(), Path::Helix { .. }) {
                finer_section = true;
                continue;
            }
            target = (target * 0.5).min(r * 0.02);
        }
        Err("compact wire volume failed to converge".into())
    }

    // In an assembly a pair of terminals can be the only close contacts
    // on a long winding. Inscribe both rings of every nearby strip.
    // Any clearance or volume uncertainty retains the ordinary grid.
    pub(crate) fn connected(
        &self,
        sag: f64,
        lightweight: bool,
        near: &mut dyn FnMut(Point, Point) -> bool,
    ) -> Option<Mesh> {
        let mut target = self.balanced_limit(sag);
        for _ in 0..3 {
            if self.clears(self.radius + target) {
                let mesh = self.balanced(target, Some(&mut *near), lightweight).ok()?;
                if self.accurate(&mesh) {
                    return Some(mesh);
                }
            }
            target *= 0.5;
        }
        None
    }
    fn balanced(
        &self,
        target: f64,
        near: Option<&mut dyn FnMut(Point, Point) -> bool>,
        lightweight: bool,
    ) -> Result<Mesh> {
        let r = self.radius;
        // The equal-area corner offset is approximately r * pi² / (3 n²).
        // Spend about half the tolerance there, reserving 4% for estimation.
        // At a constrained ring the inward error is r*(1-cos(pi/n)).
        let divisor = if near.is_some() { 2. } else { 3. };
        // A coarse winding still needs its side fans to stay smooth
        // under the default 35° crease, including the inside bend.
        let floor = if matches!(self.path(), Path::Helix { .. }) {
            HELIX_SECTION
        } else {
            8
        };
        let mut count =
            (((PI * PI / divisor) * r / (0.49 * target)).sqrt().ceil() as usize).max(floor);
        if count > 512 {
            return Err("wire resolution exceeds 512 segments".into());
        }
        let angle = TAU / count as f64;
        let scale = (angle / angle.sin()).sqrt();
        // A turn sampled in m strips loses about 1-sin(a)/a of its volume,
        // a = TAU/m. Reserve room for that loss only on coarse windings.
        // At 24 strips the radial reserve is under 0.6%, so use this
        // only when it costs at most a tenth of the chord allowance.
        // Constrained rings stay inscribed and leads keep the finer grid.
        let coarse_coil =
            matches!(self.path(), Path::Coil { leads: None, .. }) && target >= r * 0.06;
        let max_step = if matches!(self.path(), Path::Cubic(_)) {
            1.
        } else if coarse_coil {
            1. / 24.
        } else if near.is_some() {
            1. / 52.
        } else {
            1. / 40.
        };
        let reserve = if coarse_coil {
            let a: f64 = TAU * max_step;
            (a / a.sin()).sqrt()
        } else {
            1.
        };
        let minimum = if near.is_some() { 1. } else { scale };
        let budget = Budget {
            inside: 0.96 * target - r * (scale * reserve - 1.),
            outside: 0.96 * target - r * (1. - minimum * (angle * 0.5).cos()),
        };
        let limit = MAX_TRIANGLES / (2 * count);
        let protected = near.is_some() && matches!(self.path(), Path::Cubic(_));
        let mut levels = vec![0.];
        match self.path() {
            Path::Helix { radius, .. } => {
                // On the inner bend the chord moves out of the wire, on
                // the outer bend it moves in. At 39 steps sin(angle)/angle
                // exceeds 0.995, limiting volume lost along the turn.
                let steps = ((PI * (budget.ratio(radius.mm(), r) * 0.5).sqrt()).ceil() as usize)
                    .max(if near.is_some() { 41 } else { HELIX_STEPS });
                let n = steps * self.spans();
                if n >= limit {
                    return Err("tube mesh budget exceeded".into());
                }
                levels.extend((1..=n).map(|i| i as f64 / steps as f64));
            }
            Path::Coil { .. } | Path::Cubic(_) => {
                for span in 0..self.spans() {
                    let mut t = span as f64;
                    let end = t + 1.;
                    let mut step: f64 = max_step;
                    while t < end {
                        if levels.len() >= limit {
                            return Err("tube mesh budget exceeded".into());
                        }
                        step = step.min(max_step).min(end - t);
                        // Avoid a sliver at the join, then retest the shorter interval.
                        if t + step < end && end - t - step < 0.4 * step {
                            step = (end - t) * 0.5;
                        }
                        let a = self.frame(t);
                        let b = self.frame(t + step);
                        let turn = sub(tangent(a), tangent(b));
                        let radial = r * dot(turn, turn) / 8.;
                        let at = |w: f64| {
                            let [p, u, v] = self.frame(t + step * w);
                            let delta = sub(
                                p,
                                std::array::from_fn(|i| a[0][i] + w * (b[0][i] - a[0][i])),
                            );
                            // Remove motion along the tangent. Probe both
                            // quarter points too, since an S can hide at halfway.
                            budget.ratio(dot(delta, u).hypot(dot(delta, v)), radial)
                        };
                        let mut ratio = at(0.5).max(at(0.25)).max(at(0.75));
                        if protected {
                            // Cap the tangent change as well as chord error.
                            // A nearly straight section can then keep long strips.
                            ratio = ratio.max(dot(turn, turn) / 0.020);
                            // At 40 sides, five radii span about 32 edge widths.
                            // Balance a bend only if one split can reach that
                            // ratio and the curve already needs at least half
                            // the sampling rate. Leave long straight leads alone.
                            if (0.25..=1.).contains(&ratio) {
                                let span = sub(b[0], a[0]);
                                let axial = dot(span, span) / (25. * r * r);
                                if axial <= 4. {
                                    ratio = ratio.max(axial);
                                }
                            }
                        }
                        if ratio <= 1. {
                            t += step;
                            levels.push(t);
                        }
                        // Chord deviation falls quadratically with step length.
                        step *= (0.975 / ratio.sqrt()).clamp(0.1, 2.);
                        if step < 1e-10 {
                            return Err("wire needs a smaller sampling interval".into());
                        }
                    }
                }
            }
        }
        // Transport the angular origin by the shortest rotation between
        // adjacent tangents. Avoid rolling the mesh around the path.
        let mut prev = self.frame(0.);
        let mut phase = 0.;
        let mut turn_sq = 0.;
        let mut rings = levels
            .into_iter()
            .map(|t| {
                let next = self.frame(t);
                phase += (dot(prev[1], next[2]) - dot(prev[2], next[1]))
                    .atan2(dot(prev[1], next[1]) + dot(prev[2], next[2]));
                if coarse_coil {
                    let turn = sub(tangent(next), tangent(prev));
                    turn_sq += dot(turn, turn);
                }
                prev = next;
                (next, phase, false)
            })
            .collect::<Vec<_>>();
        if let Some(close) = near {
            for i in 1..rings.len() {
                if close(rings[i - 1].0[0], rings[i].0[0]) {
                    rings[i - 1].2 = true;
                    rings[i].2 = true;
                }
            }
        }
        // Inscribed rings lose about 2*pi²/(3*n²) of their area.
        // The conservative grid budgets 0.22% for that loss. The caller
        // checks actual volume and refines or falls back if necessary.
        // Increasing the count only reduces both radial error bounds.
        let tight = rings.iter().filter(|ring| ring.2).count();
        if tight == rings.len() && !protected {
            return Err("entire wire needs the shared clearance grid".into());
        }
        let fraction = tight as f64 / rings.len() as f64;
        let loss = if protected { 0.0029 } else { 0.0022 };
        let full = count.max((PI * (2. * fraction / (3. * loss)).sqrt()).ceil() as usize);
        // Only the constrained rings lose area. Try a smaller section
        // there, then check the actual volume including unequal lengths.
        let coarse = count.max((40. * fraction.sqrt()).ceil() as usize);
        // Recover area only on free rings, within the original envelope.
        // A spline has unequal intervals. Cap the visible change at 1.2%
        // and rely on the volume test for the final grid.
        let mut free_scale = None;
        if (matches!(self.path(), Path::Helix { .. }) || (lightweight && protected))
            && fraction < 1.
        {
            if protected {
                count = count.max(24.min(full));
            }
            while count < full {
                let a = TAU / count as f64;
                let s = ((a / a.sin() - fraction) / (1. - fraction)).sqrt();
                if s <= scale && (!protected || s <= 1.012) {
                    free_scale = Some(s);
                    break;
                }
                count += 1;
            }
        } else {
            count = full;
        }
        if rings.len() >= MAX_TRIANGLES / (2 * count) {
            return Err("tube mesh budget exceeded".into());
        }
        let left = matches!(self.path(), Path::Helix { left: true, .. });
        // For a path that needed shorter chords, use the actual tangent
        // changes (1 - cos(a)) / 6 to estimate the lost radius instead.
        let gain = (1. + turn_sq / (12. * (rings.len() - 1) as f64)).min(reserve);
        let sample = |n| {
            let angle = TAU / n as f64;
            let balanced = free_scale.unwrap_or_else(|| (angle / angle.sin()).sqrt());
            strips(n, &rings, !left, |([p, u, v], phi, tight), angle| {
                let scale = if tight { 1. } else { balanced * gain };
                let (s, c) = (angle + phi).sin_cos();
                std::array::from_fn(|i| p[i] + r * scale * (c * u[i] + s * v[i]))
            })
        };
        // A protected spline can have long straight runs. Keep the
        // same inscribed rings and the original path error bound.
        if protected && free_scale.is_none() {
            for n in std::iter::once(coarse).chain([40, 44].into_iter().filter(|&n| n > coarse)) {
                if n < count {
                    let trial = sample(n)?;
                    if self.accurate(&trial) {
                        return Ok(trial);
                    }
                }
            }
        }
        sample(count)
    }
}
