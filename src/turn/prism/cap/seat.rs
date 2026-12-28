//! Direction samples shared by the cut wall and its two planar edges.
use super::*;
pub(crate) struct Seat {
    pub center: V,
    pub radius: f64,
    pub angles: std::sync::Arc<[f64]>,
}
impl Edge {
    // Clip the shared directions to this directed arc. Keep the original
    // end vertices so the neighboring cut has exactly the same coordinates.
    pub(super) fn fractions(self, seats: &[Seat]) -> Vec<f64> {
        if self.angle == 0. || seats.is_empty() {
            return vec![];
        }
        let [x, y] = sub(xy(self.a), self.center);
        let Some(seat) = seats.iter().find(|s| {
            s.center == self.center && !s.angles.is_empty() && (s.radius - x.hypot(y)).abs() < EPS
        }) else {
            return vec![];
        };
        let start = y.atan2(x);
        let len = self.angle.abs();
        let mut values = vec![0.];
        for a in seat.angles.iter() {
            let d = ((a - start) * self.angle.signum()).rem_euclid(TAU);
            if d > 1e-9 && d < len - 1e-9 {
                values.push(d / len);
            }
        }
        values.sort_unstable_by(f64::total_cmp);
        values.push(1.);
        values
    }
}
impl Boundary {
    // Independent tool grids can opt back in to the scene's shared count.
    // Keep linked radii and endpoint refinement at internal tangencies intact.
    pub(crate) fn bores(&self, mut visit: impl FnMut(V, f64, f64, f64, [V; 2])) {
        if self.rounding.is_some() || self.scales.is_empty() || self.tools.len() > MAX_TOOLS {
            return;
        }
        for face in &self.faces {
            if face.cap.is_some() || face.bend.is_some() {
                continue;
            }
            let wire = &face.rings[0];
            let e = wire[0];
            if e.angle >= 0. {
                continue;
            }
            let ends = [e.a, e.b].map(|p| sub(xy(p), e.center));
            let r = norm(ends[0]);
            if self
                .scales
                .iter()
                .any(|&(p, s, b)| p == e.center && !b && (s - r).abs() < EPS)
            {
                visit(e.center, r, e.a[2], wire[face.upper()].a[2], ends);
            }
        }
    }
    pub(crate) fn matched_mesh(
        &self,
        q: crate::mesh::Resolution,
        shared: &[Seat],
        mode: Sampling,
    ) -> Option<Mesh> {
        self.sample_faces(
            q,
            false,
            (mode == Sampling::Assembly).then_some(mode),
            false,
            Some(Alignment::Seats(shared)),
            self.faces.iter().map(|f| (f, &f.rings)),
        )
        .ok()
    }
}
