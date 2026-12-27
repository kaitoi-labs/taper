//! Fit the hidden face of a rectangular pad in its mounting frame.
//! Neither projection nor interpolation depends on display tessellation.
use super::*;
use crate::{eval::Solid, frame::Frame, sweep::route::rib};

// Millimetres. Keep the measured mismatch below 2 µm including relief.
const TARGET: f64 = 0.00075;
const LIMIT: usize = 48;

type Pair = [f64; 2];

struct Surface<'a> {
    frame: Frame,
    start: Pair,
    bounds: [Pair; 2],
    levels: Option<&'a [Point]>,
    sample: &'a mut dyn FnMut(f64, f64) -> [Point; 3],
}

impl Surface<'_> {
    // Invert the projection onto the tangent plane, staying on the
    // front-facing branch. A clamped iterate must still hit the target.
    fn project(&mut self, x: f64, y: f64) -> Result<(f64, Pair)> {
        let [i, j, k] = self.frame.axes;
        let [mut u, mut v] = self.start;
        let [[u0, u1], [v0, v1]] = self.bounds;
        for _ in 0..14 {
            let [p, a, b] = (self.sample)(u, v);
            let delta = sub(p, self.frame.origin);
            let n = cross(a, b);
            let det = dot(k, n);
            if !(det > 1e-10 && det * det > 0.04 * dot(n, n)) {
                break;
            }
            let (dx, dy) = (x - dot(delta, i), y - dot(delta, j));
            if dx.abs().max(dy.abs()) < 1e-9 {
                // Return parameters in spans too. Two neighbors must not
                // jump over a whole ridge between otherwise flat samples.
                let uv = if let Some(rows) = self.levels {
                    let i = rows
                        .partition_point(|p| p[2] < v)
                        .saturating_sub(1)
                        .min(rows.len() - 2);
                    [
                        u / 90.,
                        i as f64 + (v - rows[i][2]) / (rows[i + 1][2] - rows[i][2]),
                    ]
                } else {
                    [u, v]
                };
                return Ok((dot(delta, k), uv));
            }
            u = (u + (dx * dot(b, j) - dy * dot(b, i)) / det).clamp(u0, u1);
            v = (v + (dy * dot(a, i) - dx * dot(a, j)) / det).clamp(v0, v1);
        }
        Err(
            "seat crosses an edge or a steep return. Reduce the footprint or move the anchor"
                .into(),
        )
    }

    fn interpolate(
        &mut self,
        grid: Grid,
        [width, span, rise]: Point,
        gap_mm: f64,
    ) -> Result<(Sheet, Pair)> {
        let (nx, ny) = (grid.spans(), grid.rows - 1);
        // Pack stations near both ends to limit the error from the
        // natural end condition of an open uniform cubic.
        let station = |i: usize, n: usize, length: f64| {
            let t = i as f64 / n as f64;
            (t * t * (3. - 2. * t) - 0.5) * length
        };
        let mut points = Vec::with_capacity(2 * grid.size());
        points.resize(grid.size(), [0.; 3]);
        // Track the two adjacent projections with one sliding row.
        let mut previous = vec![[0.; 2]; grid.cols];
        let mut errors = [0.0f64; 2];
        for j in 0..=ny {
            let y = station(j, ny, span);
            for i in 0..=nx {
                let x = station(i, nx, width);
                let (height, uv) = self.project(x, y)?;
                for (axis, old) in [previous[i.saturating_sub(1)], previous[i]]
                    .iter()
                    .enumerate()
                {
                    if [i, j][axis] != 0 && (0..2).any(|k| (uv[k] - old[k]).abs() > 1.) {
                        errors[axis] = f64::INFINITY;
                    }
                }
                previous[i] = uv;
                let h = height + gap_mm;
                if h + 0.001 > rise {
                    return Err("seat reaches the top of the box. Increase its height or narrow the footprint".into());
                }
                points.push([x, y, h]);
            }
        }
        let (top, back) = points.split_at_mut(grid.size());
        for row in back.chunks_exact_mut(grid.cols) {
            guides::controls(row);
        }
        let mut column = vec![[0.; 3]; grid.rows];
        for i in 0..=nx {
            for (j, v) in column.iter_mut().enumerate() {
                *v = back[grid.at(i, j)];
            }
            guides::controls(&mut column);
            for (j, p) in column.iter().enumerate() {
                let idx = grid.at(i, j);
                back[idx] = *p;
                top[idx] = [p[0], p[1], rise];
            }
        }
        let pad = Sheet {
            fit: None,
            span: None,
            windows: vec![],
            tiles: 1,
            contours: vec![],
            origin: 0,
            split: nx / 2,
            grid,
            points,
            thickness: rise - gap_mm,
            volume: 0.,
            fair: true,
        };

        Ok((pad, errors))
    }

    // Probe each shared edge once, plus the center of every cell.
    // Keep the two directions independent so a straight rail stays cheap.
    fn residuals(&mut self, pad: &Sheet, gap_mm: f64, errors: &mut Pair) -> Result<(Pair, f64)> {
        let (nx, ny) = (pad.grid.spans(), pad.grid.rows - 1);
        let mut mid = 0.0f64;
        let mut range = [0.0f64; 2];
        for y in 0..ny {
            for x in 0..nx {
                let patch = pad.block(x, y)[1];
                let mut error = |a: f64, b: f64| -> Result<f64> {
                    let [u, v, z] = fair::evaluate(&patch, a, b)[0];
                    let e = z - self.project(u, v)?.0 - gap_mm;
                    range[0] = range[0].min(e);
                    range[1] = range[1].max(e);
                    Ok(e.abs())
                };
                for t in [0.25, 0.5, 0.75] {
                    errors[0] = errors[0].max(error(t, 0.)?);
                    errors[1] = errors[1].max(error(0., t)?);
                    if y + 1 == ny {
                        errors[0] = errors[0].max(error(t, 1.)?);
                    }
                    if x + 1 == nx {
                        errors[1] = errors[1].max(error(1., t)?);
                    }
                }
                mid = mid.max(error(0.5, 0.5)?);
            }
        }

        Ok((range, mid))
    }
}

impl Sheet {
    pub(crate) fn seat_on_wall(
        host: &str,
        frame: Frame,
        size: Point,
        gap: Length,
        start: Pair,
        solid: &Solid,
    ) -> Result<Self> {
        let (wall, lo, hi, _) = rib::wall(solid)?;
        let rib::Wall::Loft(_, levels) = wall else {
            return Err("a fitted wall needs a numeric loft".into());
        };
        let a = start[0];
        Self::seat(
            host,
            size,
            gap,
            Surface {
                frame,
                start,
                bounds: [[a - 180., a + 180.], [lo, hi]],
                levels: Some(levels),
                sample: &mut |u, v| {
                    let [p, _, du, dv] = wall.differential(u, v);
                    [p, du, dv]
                },
            },
        )
    }

    pub(crate) fn seat_on_front(
        &self,
        host: &str,
        frame: Frame,
        size: Point,
        gap: Length,
        u: u8,
        v: u8,
    ) -> Result<Self> {
        let w = self.grid.spans() as f64;
        let h = (self.grid.rows - 1) as f64;
        let start = [f64::from(u) * w / 100., f64::from(v) * h / 100.];
        let across = if self.closed() {
            [start[0] - w * 0.5, start[0] + w * 0.5]
        } else {
            [0., w]
        };
        let mut patches = std::collections::BTreeMap::new();
        Self::seat(
            host,
            size,
            gap,
            Surface {
                frame,
                start,
                bounds: [across, [0., h]],
                levels: None,
                sample: &mut |x, y| {
                    let x = if self.closed() { x.rem_euclid(w) } else { x };
                    let i = (x as usize).min(self.grid.spans() - 1);
                    let j = (y as usize).min(self.grid.rows - 2);
                    let patch = patches.entry((i, j)).or_insert_with(|| self.block(i, j)[0]);
                    fair::evaluate(patch, x - i as f64, y - j as f64)
                },
            },
        )
    }

    fn seat(
        host: &str,
        [width, span, rise]: Point,
        gap: Length,
        mut surface: Surface<'_>,
    ) -> Result<Self> {
        let gap_mm = gap.mm();
        let [mut nx, mut ny] = [4, 4];
        loop {
            let grid = Grid {
                cols: nx + 1,
                rows: ny + 1,
                closed: false,
            };
            let (mut pad, mut errors) = surface.interpolate(grid, [width, span, rise], gap_mm)?;
            let (range, mid) = surface.residuals(&pad, gap_mm, &mut errors)?;
            if mid.max(errors[0]).max(errors[1]) <= TARGET {
                // Leave a sub-micron allowance beyond the worst measured
                // inward error, except when the spline already coincides.
                let relief = if range[1] - range[0] < 1e-9 {
                    0.
                } else {
                    0.00025 - range[0]
                };
                for p in &mut pad.points[grid.size()..] {
                    p[2] += relief;
                    // Every point lies in the convex hull of the back controls.
                    if p[2] + 0.001 > rise {
                        return Err(
                            "seat cannot retain 1 um of material. Increase the box height".into(),
                        );
                    }
                }
                pad.fit = Some(Box::new(Fit::Seat {
                    host: host.into(),
                    gap,
                    samples: range.map(|e| gap_mm + relief + e),
                }));
                return Self::validated(pad, [0.; 3]);
            }
            let refine = |n: usize, e: f64| {
                if e > TARGET / 2. || errors[0].max(errors[1]) <= TARGET / 2. {
                    (2 * n).min(LIMIT)
                } else {
                    n
                }
            };
            let next = [refine(nx, errors[0]), refine(ny, errors[1])];
            if next == [nx, ny] {
                return Err(
                    "seat fit exceeds the sampling limit. Narrow or reposition the base".into(),
                );
            }
            [nx, ny] = next;
        }
    }
}
