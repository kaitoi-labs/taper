//! Preserve both contours of a planar opening. Move one lattice layer
//! onto the plane, then close it with the existing surface net.
use super::*;

pub(in crate::cast) struct Rim {
    axis: usize,
    low: bool,     // The tool removes the low end of this axis.
    position: f64, // Lattice coordinates, in pitches.
    straight: Option<Prism>,
}

struct Prism {
    base: f64,
    floor: f64,
    middle: usize,
}

impl Rim {
    // Only a single sharp cut equivalent to a half-space. Every face except
    // the cutting plane must clear the entire stock, including blends.
    pub(super) fn detect(parts: &[Operand], grid: &Grid, t: treatment::Treatment) -> Option<Self> {
        let (tool, stock) = parts.split_last()?;
        if tool.mode != Mode::Cut
            || t.for_operand(tool.edge).edge_band() != 0.
            || stock.iter().any(|p| p.mode == Mode::Cut)
        {
            return None;
        }
        let m = &tool.mesh;
        let b = Bounds::of(m.vertices.iter().copied());
        // A bounding box alone cannot distinguish a box from a sloping tool.
        if !m.faces.iter().all(|f| {
            (0..3).any(|a| {
                [b.lo[a], b.hi[a]].iter().any(|&u| {
                    f.iter()
                        .all(|&j| (m.vertices[j as usize][a] - u).abs() < 1e-9)
                })
            })
        }) {
            return None;
        }
        let s = Bounds::of(stock.iter().flat_map(|p| p.mesh.vertices.iter().copied()));
        // A smooth union can grow by up to a quarter of its blend width.
        let growth = stock.iter().skip(1).map(|p| p.width * 0.25).sum::<f64>();
        let margin = grid.step * (1. + growth);
        let mut found = None;
        for a in 0..3 {
            for (low, u, gap) in [
                (false, b.lo[a], s.lo[a] - b.lo[a]),
                (true, b.hi[a], b.hi[a] - s.hi[a]),
            ] {
                if gap >= margin {
                    continue;
                }
                if found.is_some() || u <= s.lo[a] + grid.step || u >= s.hi[a] - grid.step {
                    return None;
                }
                let position = (u - grid.origin[a]) / grid.step;
                found = Some(Self {
                    axis: a,
                    low,
                    position,
                    straight: None,
                });
            }
        }
        let mut rim = found?;
        let a = rim.axis;
        let [lo, hi] = [s.lo[a], s.hi[a]].map(|v| (v - grid.origin[a]) / grid.step);
        // A shallow cut can leave a roof over the cavity. Let the ordinary
        // field and connectivity checks decide marginal cases.
        if (rim.position - lo).min(hi - rim.position) < t.wall + 1. {
            return None;
        }
        let base = if rim.low { hi } else { lo };
        // Through a constant section with no blends, the same construction
        // also applies at the underside and at the bottom of the pocket.
        if growth == 0.
            && t.edge_band() == 0.
            && hi - lo >= 2. * t.wall + 4.
            && (base - rim.position).abs() >= t.wall + 2.
            && stock.iter().all(|p| prism(&p.mesh, a, s))
        {
            let floor = if rim.low {
                base - t.wall
            } else {
                base + t.wall
            };
            rim.straight = Some(Prism {
                base,
                floor,
                middle: ((lo + hi) * 0.5).round() as usize,
            });
        }
        Some(rim)
    }

    pub(super) fn clip(self, grid: &mut Grid) {
        let stride: usize = grid.size[..self.axis].iter().product();
        let layer = self.position.round() as usize;
        let offset = layer * stride;
        let delta = self.position - layer as f64;
        let other = if delta > 0. {
            offset + stride
        } else {
            offset - stride
        };
        for line in grid.values.chunks_exact_mut(stride * grid.size[self.axis]) {
            if let Some(&Prism {
                base,
                floor,
                middle,
            }) = self.straight.as_ref()
            {
                // Repeat one solid and one hollow slice away from the end
                // faces. Copy the hollow slice before trimming the excess.
                let (lo, hi) = (
                    base.min(self.position) as usize,
                    base.max(self.position) as usize,
                );
                let body = ((base + floor) * 0.5).round() as usize;
                for i in lo + 1..=hi {
                    let solid = (i <= floor as usize) != self.low;
                    let from = (if solid { body } else { middle }) * stride;
                    line.copy_within(from..from + stride, i * stride);
                }
                line[..(lo + 1) * stride].fill(2.);
                line[(hi + 1) * stride..].fill(2.);
                continue;
            }
            for i in 0..stride {
                let a = line[offset + i];
                let b = line[other + i];
                if a.is_finite() && b.is_finite() {
                    line[offset + i] = a + delta.abs() * (b - a);
                }
            }
            if self.low {
                line[..offset].fill(2.);
            } else {
                line[offset + stride..].fill(2.);
            }
        }
        grid.rim = Some(self);
    }

    pub(in crate::cast) fn plane(&self, cell: [usize; 3]) -> Option<(usize, f64)> {
        let k = cell[self.axis];
        let level = if let Some(prism) = &self.straight {
            [prism.base, prism.floor, self.position]
                .into_iter()
                .find(|s| *s as usize == k)?
        } else if k + usize::from(self.low) == self.position.round() as usize {
            self.position
        } else {
            return None;
        };
        Some((self.axis, level))
    }

    // The plane may move its nearest sample by up to half a pitch.
    // Rescale the adjacent interval to follow a sloped wall.
    pub(in crate::cast) fn rescale(&self, cell: [usize; 3], p: &mut Point) {
        let k = cell[self.axis];
        if self.straight.is_none() && k + usize::from(!self.low) == self.position.round() as usize {
            let anchor = (k + usize::from(self.low)) as f64;
            p[self.axis] += (p[self.axis] - anchor).abs() * (self.position - self.position.round());
        }
    }
}

// Every side triangle spans the shared end planes along the axis.
// A sloping, rounded or stepped wall must keep its full field.
fn prism(m: &Mesh, a: usize, s: Bounds) -> bool {
    m.vertices
        .iter()
        .all(|p| (p[a] - s.lo[a]).abs() < 1e-9 || (p[a] - s.hi[a]).abs() < 1e-9)
        && m.faces.iter().all(|f| {
            let [p, q, r] = f.map(|i| m.vertices[i as usize]);
            let n = cross(sub(q, p), sub(r, p));
            n[a].abs() <= 1e-10 * norm2(n).sqrt()
                || ((p[a] - q[a]).abs() < 1e-9 && (p[a] - r[a]).abs() < 1e-9)
        })
}
