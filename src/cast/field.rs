//! Point-to-surface distances in pitch units. Truncate outside the
//! blend band. Sign comes from half-open scanlines through each operand.
pub(super) mod rim;
pub(super) mod shell;
use super::*;
type Triangle = [Point; 3];

pub(super) struct Grid {
    pub size: [usize; 3],
    pub origin: Point,
    pub step: f64,
    pub values: Vec<f64>,
    pub(super) rim: Option<rim::Rim>,
    // Cells resolved on the stock and after opening the wall.
    pub(super) resolved: usize,
}
#[derive(Clone, Copy)]
struct Bounds {
    lo: Point,
    hi: Point,
}
impl Bounds {
    fn of(points: impl Iterator<Item = Point>) -> Self {
        let mut b = Self {
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
        };
        for p in points {
            for (j, v) in p.into_iter().enumerate() {
                b.lo[j] = b.lo[j].min(v);
                b.hi[j] = b.hi[j].max(v);
            }
        }
        b
    }
    fn distance(self, p: Point) -> f64 {
        norm2(std::array::from_fn(|i| {
            (self.lo[i] - p[i]).max(p[i] - self.hi[i]).max(0.)
        }))
    }
}

fn distance([a, b, c]: Triangle, p: Point) -> f64 {
    let n = cross(sub(b, a), sub(c, a));
    let mut best = f64::INFINITY;
    let mut inside = true;
    for (u, v) in [(a, b), (b, c), (c, a)] {
        let e = sub(v, u);
        let d = sub(p, u);
        if dot(cross(e, d), n) < 0. {
            inside = false;
            best = best.min(norm2(sub(
                d,
                scale(e, (dot(d, e) / norm2(e)).clamp(0., 1.)),
            )));
        }
    }
    if inside {
        dot(sub(p, a), n).powi(2) / norm2(n)
    } else {
        best
    }
}

// Median splits bound the depth, including highly uneven loft sampling.
struct Tree<'a> {
    bounds: Bounds,
    faces: &'a [Triangle],
    children: Option<Box<[Tree<'a>; 2]>>,
}
impl<'a> Tree<'a> {
    fn build(faces: &'a mut [Triangle]) -> Self {
        let bounds = Bounds::of(faces.iter().flatten().copied());
        if faces.len() <= 8 {
            return Self {
                bounds,
                faces,
                children: None,
            };
        }
        let extent = sub(bounds.hi, bounds.lo);
        let axis = (0..3)
            .max_by(|&i, &j| extent[i].total_cmp(&extent[j]))
            .unwrap();
        let center = |t: &Triangle| t[0][axis] + t[1][axis] + t[2][axis];
        let mid = faces.len() / 2;
        faces.select_nth_unstable_by(mid, |a, b| center(a).total_cmp(&center(b)));
        let (a, b) = faces.split_at_mut(mid);
        Self {
            bounds,
            faces: &[],
            children: Some(Box::new([Self::build(a), Self::build(b)])),
        }
    }
    fn nearest(&self, p: Point, mut best: f64) -> f64 {
        if let Some(c) = &self.children {
            let d = [c[0].bounds.distance(p), c[1].bounds.distance(p)];
            let i = usize::from(d[1] < d[0]);
            for j in [i, 1 - i] {
                if d[j] < best {
                    best = c[j].nearest(p, best)
                }
            }
        } else {
            for &t in self.faces {
                best = best.min(distance(t, p))
            }
        }
        best
    }
}

fn crossings(t: Triangle, rows: &mut [Vec<f64>], width: usize, budget: &mut usize) -> Result<()> {
    // Slice in Z, then Y, always evaluating common edges low to high.
    let mut t = t;
    t.sort_by(|a, b| a[2].total_cmp(&b[2]));
    let [a, b, c] = t;
    let at = |p: Point, q: Point, axis: usize, value: f64| {
        add(p, scale(sub(q, p), (value - p[axis]) / (q[axis] - p[axis])))
    };
    for z in a[2].ceil() as usize..c[2].ceil() as usize {
        let h = z as f64;
        let mut u = at(a, c, 2, h);
        let mut v = if h < b[2] {
            at(a, b, 2, h)
        } else {
            at(b, c, 2, h)
        };
        if u[1] > v[1] {
            std::mem::swap(&mut u, &mut v)
        }
        let span = u[1].ceil() as usize..v[1].ceil() as usize;
        *budget = budget
            .checked_sub(1 + span.len())
            .ok_or("cast exceeds scanline budget. Increase pitch")?;
        for y in span {
            rows[z * width + y].push(at(u, v, 1, y as f64)[0]);
        }
    }
    Ok(())
}
pub(super) fn sample(
    parts: Vec<Operand>,
    step: f64,
    blend: f64,
    treatment: treatment::Treatment,
    unsubdivided: bool,
) -> Result<Grid> {
    let b = Bounds::of(parts.iter().flat_map(|s| s.mesh.vertices.iter().copied()));
    // Keep the lattice independent of blend edits. Half steps avoid
    // placing a whole layer of samples on a planar bounding face.
    let margin = 3.5 + blend.ceil();
    let origin = b.lo.map(|v| v - step * margin);
    let mut cells = 1usize;
    let mut size = [0; 3];
    for (i, n) in size.iter_mut().enumerate() {
        *n = (((b.hi[i] - origin[i]) / step + margin).ceil() as usize).saturating_add(1);
        cells = cells.saturating_mul(*n);
    }
    if cells > 8_000_000 {
        return Err(
            "cast grid exceeds 8 million samples. Increase pitch or reduce the span".into(),
        );
    }
    let [nx, ny, nz] = size;
    let mut field = Grid {
        size,
        origin,
        step,
        values: vec![f64::INFINITY; cells],
        resolved: 0,
        rim: None,
    };
    let mut budget = 32_000_000usize;
    let mut slices = 8_000_000usize;
    // A wider incoming member needs *earlier* distances beyond the
    // usual cutoff. Extending them everywhere changes unrelated joins.
    // Visit the widest nearby region first and retire it after the join.
    let grid = |p| scale(sub(p, origin), 1. / step);
    // Only the inside of a single blank needs the full offset distance.
    // For a join we measure that depth once, after assembling the skin.
    // Exterior samples and cuts need just the ordinary junction band.
    let extension = treatment.edge_band();
    let shell_band = 2. + extension + treatment.wall;
    let direct = treatment.wall > 0. && parts.get(1).is_some_and(|p| p.mode == Mode::Cut);
    let mut regions = Vec::new();
    for (
        i,
        Operand {
            mesh, mode, width, ..
        },
    ) in parts.iter().enumerate()
    {
        if *mode == Mode::Join && *width > blend {
            let bounds = Bounds::of(mesh.vertices.iter().copied().map(grid));
            regions.push((i, bounds, width + 2. + extension));
        }
    }
    regions.sort_by(|a, b| b.2.total_cmp(&a.2));
    let rim = if unsubdivided && treatment.wall > 0. {
        rim::Rim::detect(&parts, &field, treatment)
    } else {
        None
    };
    let mut opened = false;
    for (
        i,
        Operand {
            mesh: s,
            mode,
            width,
            edge,
        },
    ) in parts.into_iter().enumerate()
    {
        let treatment = treatment.for_operand(edge);
        if mode == Mode::Cut && !opened {
            if treatment.wall > 0. {
                field.hollow(treatment.wall, (i > 1).then_some(shell_band))?;
                if let Some(rim) = rim {
                    rim.clip(&mut field);
                    return Ok(field);
                }
            }
            opened = true;
        }
        regions.retain(|r| r.0 >= i);
        let pts: Vec<_> = s.vertices.into_iter().map(grid).collect();
        let mut triangles: Vec<_> = s.faces.iter().map(|f| f.map(|i| pts[i as usize])).collect();
        let mut rows = vec![vec![]; ny * nz];
        for &t in &triangles {
            let [a, b, c] = t;
            if norm2(cross(sub(b, a), sub(c, a))) == 0. {
                return Err("degenerate cast input".into());
            }
            crossings(t, &mut rows, ny, &mut slices)?;
        }
        let tree = Tree::build(&mut triangles);
        if sub(tree.bounds.hi, tree.bounds.lo)
            .into_iter()
            .any(|v| v < 1.)
        {
            return Err(
                "cast operand thinner than one pitch. Decrease pitch or keep the detail separate"
                    .into(),
            );
        }
        let band = 2. + extension + if mode == Mode::Join { blend } else { 0. };
        let span = |i: usize, radius: f64| {
            (tree.bounds.lo[i] - radius).floor() as usize
                ..=((tree.bounds.hi[i] + radius).ceil() as usize).min(size[i] - 1)
        };
        let reach = regions.first().map_or(band, |r| r.2);
        let [xs, ys, zs] = [0, 1, 2].map(|axis| span(axis, reach));
        // A local union or cut leaves the rest of the lattice alone.
        // An intersection must also remove stock beyond the sampled box.
        // Clear only that complement, charging one grid visit in total.
        if mode == Mode::Intersect {
            let covered = xs.clone().count() * ys.clone().count() * zs.clone().count();
            budget = budget
                .checked_sub(cells - covered)
                .ok_or("cast exceeds sample budget. Increase pitch")?;
            for (row, line) in field.values.chunks_exact_mut(nx).enumerate() {
                if zs.contains(&(row / ny)) && ys.contains(&(row % ny)) {
                    line[..*xs.start()].fill(f64::INFINITY);
                    line[*xs.end() + 1..].fill(f64::INFINITY);
                } else {
                    line.fill(f64::INFINITY);
                }
            }
        }
        let mut interior = false;
        for z in zs {
            for y in ys.clone() {
                let hits = &mut rows[z * ny + y];
                hits.sort_unstable_by(f64::total_cmp);
                if !hits.len().is_multiple_of(2) {
                    return Err("ambiguous cast scanline. Adjust the input or pitch".into());
                }
                let mut j = 0;
                budget = budget
                    .checked_sub(xs.clone().count())
                    .ok_or("cast exceeds sample budget. Increase pitch")?;
                for x in xs.clone() {
                    while j < hits.len() && hits[j] <= x as f64 {
                        j += 1
                    }
                    let inside = j % 2 == 1;

                    let p = [x as f64, y as f64, z as f64];
                    let radius = regions
                        .iter()
                        .find(|(_, b, r)| b.distance(p) <= r * r)
                        .map_or(band, |r| r.2);
                    if radius < reach
                        && [x, y, z]
                            .into_iter()
                            .enumerate()
                            .any(|(axis, k)| !span(axis, radius).contains(&k))
                    {
                        continue;
                    }
                    let radius = if direct && i == 0 && inside {
                        shell_band
                    } else {
                        radius
                    };
                    let d = tree.nearest(p, radius * radius).sqrt();
                    interior |= inside && d > 0.;
                    let v = if inside { -d } else { d };
                    let f = &mut field.values[(z * ny + y) * nx + x];
                    *f = treatment.combine(mode, *f, v, width);
                }
            }
        }
        if !interior {
            return Err(
                "pitch missed a cast operand. Decrease pitch or keep fine details separate".into(),
            );
        }
    }
    Ok(field)
}
