//! Distances in lattice units. A round or bevel replaces the hard maximum
//! at the crossing of two distance fields. Dimensions are nominal because
//! the two normals need not meet at a right angle.
use super::*;

#[derive(Clone, Copy)]
enum Edge {
    Sharp,
    Round(f64),
    Bevel(f64),
}

#[derive(Clone, Copy)]
pub(super) struct Treatment {
    edge: Edge,
    pub(super) wall: f64,
}
impl Treatment {
    pub(super) fn new(plan: &Casting, step: f64) -> Result<Self> {
        let r = plan.fillet.mm() / step;
        let b = plan.bevel.mm() / step;
        let wall = plan.shell.mm() / step;
        let edge = match (plan.fillet.nm(), plan.bevel.nm()) {
            (0, 0) => Edge::Sharp,
            (_, 0) if (2.0..=12.).contains(&r) => Edge::Round(r),
            (0, _) if (2.0..=12.).contains(&b) => Edge::Bevel(b),
            _ => return Err("choose either fillet or bevel from 2 to 12 pitches".into()),
        };
        if wall != 0. && (!(4.0..=24.).contains(&wall) || plan.cutters.is_empty()) {
            return Err("shell needs 4 to 24 pitches and an opening cut through the wall".into());
        }
        for (i, key) in plan.edge_on.iter().enumerate() {
            if r + b == 0.
                || plan.edge_on[..i].contains(key)
                || !(plan.members[1..].contains(key)
                    || plan.intersect.contains(key)
                    || plan.cutters.contains(key))
            {
                return Err(format!(
                    "edgeOn needs a fillet or bevel and distinct incoming operands. Check {key}"
                ));
            }
        }
        if r + b > 0. {
            if plan.blend.nm() != 0 || !plan.member_blends.is_empty() {
                return Err("choose either a cast edge treatment or member blending".into());
            }
            if plan.members.len() == 1 && plan.intersect.is_empty() && plan.cutters.is_empty() {
                return Err(
                    "fillet and bevel act where cast operands meet. Add a second operand".into(),
                );
            }
            if wall > 0. && 2. * (r + b) >= wall {
                return Err("leave more than two edge widths across the wall".into());
            }
        }
        if plan.smooth.nm() > 0 && (r + b + wall > 0. || !plan.intersect.is_empty()) {
            return Err("intersections, edges and shells need faceted output. Omit smooth".into());
        }
        Ok(Self { edge, wall })
    }

    pub(super) fn for_operand(self, selected: bool) -> Self {
        if selected {
            self
        } else {
            Self {
                edge: Edge::Sharp,
                ..self
            }
        }
    }

    pub(super) fn edge_band(self) -> f64 {
        match self.edge {
            Edge::Sharp => 0.,
            Edge::Round(r) | Edge::Bevel(r) => r,
        }
    }

    fn common(self, x: f64, y: f64) -> f64 {
        let sharp = x.max(y);
        match self.edge {
            Edge::Round(r) if x > -r && y > -r => ((x + r).powi(2) + (y + r).powi(2)).sqrt() - r,
            Edge::Bevel(r) => sharp.max((x + y + r) * std::f64::consts::FRAC_1_SQRT_2),
            _ => sharp,
        }
    }

    pub(super) fn combine(self, mode: Mode, x: f64, y: f64, width: f64) -> f64 {
        match mode {
            Mode::Intersect => self.common(x, y),
            Mode::Cut => self.common(x, -y),
            Mode::Join if width > 0. => {
                let gap = (x - y).abs();
                let round = if gap < width {
                    (width - gap).powi(2) / (4. * width)
                } else {
                    0.
                };
                x.min(y) - round
            }
            Mode::Join => -self.common(-x, -y),
        }
    }
}
