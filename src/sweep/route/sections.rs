//! Ruled or cubic solids with a different outline at each elevation.
//! Vertex zero is the seam. Equal-size loops pair by index. For unequal
//! counts merge perimeter breakpoints so even short flats survive.
use super::*;

fn align(rings: &mut [Vec<Point>]) -> Result<()> {
    if rings.iter().all(|p| p.len() == rings[0].len()) {
        return Ok(());
    }
    let mut cuts = vec![];
    let mut knots = vec![];
    for ring in rings.iter() {
        let mut distances = vec![0.];
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            distances.push(distances.last().unwrap() + norm(sub(*b, *a)));
        }
        let length = *distances.last().unwrap();
        for x in &mut distances {
            *x /= length
        }
        cuts.extend_from_slice(&distances[..ring.len()]);
        knots.push(distances);
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    if cuts.len() > 256 {
        return Err("loft needs more than 256 shared corners. Use matching counts".into());
    }
    for (p, k) in rings.iter_mut().zip(knots) {
        let mut merged = Vec::with_capacity(cuts.len());
        for &t in &cuts {
            let j = k.partition_point(|&v| v < t);
            let x = if (t - k[j]).abs() < 1e-12 {
                p[j % p.len()]
            } else {
                mix(p[j - 1], p[j % p.len()], (t - k[j - 1]) / (k[j] - k[j - 1]))
            };
            merged.push(x)
        }
        if merged
            .iter()
            .zip(merged.iter().cycle().skip(1))
            .any(|(&a, &b)| norm(sub(a, b)) < 0.001)
        {
            return Err(
                "loft correspondence creates an edge below 1 µm. Use matching counts".into(),
            );
        }
        *p = merged;
    }
    Ok(())
}

fn mix(a: Point, b: Point, t: f64) -> Point {
    std::array::from_fn(|k| a[k] + t * (b[k] - a[k]))
}
pub(super) fn station(rings: &[Vec<Point>], t: f64, j: usize) -> Point {
    let i = (t as usize).min(rings.len() - 2);
    mix(rings[i][j], rings[i + 1][j], t - i as f64)
}

impl Route {
    // Each corresponding corner is a rail. Index by corner, then span.
    pub(super) fn station(&self, rows: &[Vec<Point>], t: f64, j: usize) -> Point {
        let mut p = station(rows, t, j);
        if self.is_fair() {
            let i = (t as usize).min(self.spans() - 1);
            let [x, y, _, _] = self.curves[j * self.spans() + i].at(t - i as f64);
            p[0] = x;
            p[1] = y;
        }
        p
    }
    pub(crate) fn section_pole(
        &self,
        rows: &[Vec<Point>],
        level: usize,
        corner: usize,
        pole: usize,
    ) -> Point {
        if pole == 0 || !self.is_fair() {
            return rows[level + pole][corner];
        }
        if pole == 3 {
            return rows[level + 1][corner];
        }
        let [x, y, _, _] = self.curves[corner * self.spans() + level].0[pole];
        let z0 = rows[level][corner][2];
        [
            x,
            y,
            z0 + (rows[level + 1][corner][2] - z0) * pole as f64 / 3.,
        ]
    }
}

pub(crate) fn sections(
    levels: &[(Length, Vec<[Length; 2]>)],
    fair: bool,
    cage: Option<u8>,
    slice: Option<[Length; 2]>,
    cut: Option<&crate::design::RailCut>,
) -> Result<Route> {
    if !(2..=crate::turn::MAX_POINTS).contains(&levels.len()) {
        return Err("use 2 to 64 profiles in strictly rising order".into());
    }
    let rim = levels.windows(2).position(|s| s[0].0 >= s[1].0);
    if let Some(i) = rim {
        if i == 0
            || i + 2 >= levels.len()
            || levels[i].0 != levels[i + 1].0
            || levels[i + 1..].windows(2).any(|s| s[0].0 <= s[1].0)
            || levels.last().unwrap().0 < levels[0].0
        {
            return Err(
                "rise to a rim, step inward at the same height and descend to or above the base"
                    .into(),
            );
        }
        if slice.is_some() || cut.is_some() || levels.iter().any(|r| r.1.len() != levels[0].1.len())
        {
            return Err("a returning wall needs matching profile counts, aligned seams and no side cuts or slice".into());
        }
    }
    let mut rings: Vec<Vec<Point>> = levels
        .iter()
        .map(|(z, p)| p.iter().map(|[x, y]| [x.mm(), y.mm(), z.mm()]).collect())
        .collect();
    if let Some(n) = cage {
        if !fair || !(1..=2).contains(&n) {
            return Err("use cage(1) or cage(2) with fair(yes)".into());
        }
        let size = rings[0].len();
        if size < 3 || size << n > MAX_CORNERS || rings.iter().any(|r| r.len() != size) {
            return Err(format!(
                "cage({n}) needs matching loops of 3 to {} points",
                MAX_CORNERS >> n
            ));
        }
        for ring in &rings {
            let xy = ring.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>();
            if measure(xy.clone(), true).is_err() {
                measure(xy.clone(), false)?;
                separation::simple(size, 1, |_, j| [xy[j]; 4])?;
            }
        }
        rings = if let Some(i) = rim {
            let mut outside = refine(&rings[..=i], n);
            outside.extend(refine(&rings[i + 1..], n));
            outside
        } else {
            refine(&rings, n)
        };
    }
    if cut.is_some() && rings.iter().any(|r| r.len() != rings[0].len()) {
        return Err("side cuts need matching profile counts and seams".into());
    }
    let mut parent = assemble(rings, fair, false, None)?;
    if let Some(i) = rim {
        parent.wall_gap = parent.wall_clearance(i)?;
    }
    use crate::design::RailCut;
    let tool = match cut {
        Some(RailCut::Pierce { angle, outlines }) => {
            Some((*angle, None, 0., None, outlines.as_slice()))
        }
        Some(RailCut::Inlay {
            angle,
            floor,
            lift,
            outline,
        }) => Some((
            *angle,
            Some(floor.mm()),
            0.,
            Some(lift.mm()),
            std::slice::from_ref(outline),
        )),
        Some(RailCut::Pocket {
            angle,
            floor,
            fillet,
            outline,
        }) => Some((
            *angle,
            Some(floor.mm()),
            fillet.mm(),
            None,
            std::slice::from_ref(outline),
        )),
        Some(RailCut::Pockets {
            angle,
            floor,
            fillet,
            outlines,
        }) => Some((
            *angle,
            Some(floor.mm()),
            fillet.mm(),
            None,
            outlines.as_slice(),
        )),
        _ => None,
    };
    if let Some((angle, floor, radius, lift, outlines)) = tool {
        if slice.is_some() {
            return Err("use pocket, pierce or inlay on the full named loft".into());
        }
        return pocket::cut(parent, angle, floor, radius, lift, outlines);
    }
    if parent.planar_caps && cut.is_some() {
        return Err("recess and band need profiles visible from their moving center. Use slice alone on a concave return".into());
    }
    if slice.is_none() && cut.is_none() {
        return Ok(parent);
    }
    trim::apply(&parent, slice, cut, 1 << cage.unwrap_or(0))
}

// Hold end stations. Evaluate the cubic B-spline limit at each interior
// station, including its height, then split the periodic section by the
// cubic subdivision mask. The resulting ordinary loft passes through the
// same nesting, volume and export code as authored rails.
fn refine(rows: &[Vec<Point>], n: u8) -> Vec<Vec<Point>> {
    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            let mut v = row.clone();
            if i > 0 && i + 1 < rows.len() {
                for (j, p) in v.iter_mut().enumerate() {
                    *p = mix(*p, mix(rows[i - 1][j], rows[i + 1][j], 0.5), 1. / 3.);
                }
            }
            for _ in 0..n {
                let mid = |j: usize| mix(v[j], v[(j + 1) % v.len()], 0.5);
                v = (0..v.len())
                    .flat_map(|j| {
                        let left = mid((j + v.len() - 1) % v.len());
                        let right = mid(j);
                        [mix(v[j], mix(left, right, 0.5), 0.5), right]
                    })
                    .collect();
            }
            v
        })
        .collect()
}
pub(crate) fn rolled(
    heights: [Length; 2],
    outline: &[[Length; 2]],
    radius: Length,
    chord: Length,
) -> Result<Route> {
    assemble(
        crate::turn::prism::roll(heights, outline, radius, chord)?,
        false,
        true,
        None,
    )
}
// A restricted rail inherits the parent certificate. Its cap can be concave,
// so integrate signed sectors and use planar cap triangulation.
pub(super) fn assemble(
    mut rings: Vec<Vec<Point>>,
    fair: bool,
    rolled: bool,
    restricted: Option<Vec<loft::Cubic>>,
) -> Result<Route> {
    let mut planar_caps = rolled || restricted.is_some();
    let mut check_boundary = false;
    let mut centers = vec![];
    let mut sizes = [[0.; 2]; 2];
    let mut extent = 0_f64;
    for (i, p) in rings.iter().enumerate() {
        let xy: Vec<Pair> = p
            .iter()
            .map(|&[x, y, _]| {
                extent = extent.max(x.abs());
                [x, y]
            })
            .collect();
        let shape = if !planar_caps && (4..=MAX_CORNERS).contains(&p.len()) {
            measure(xy.clone(), true).or_else(|_| {
                check_boundary = true;
                planar_caps = true;
                measure(xy, false)
            })
        } else {
            measure(xy, !planar_caps)
        };
        let (size, _, _, center) = shape.map_err(|e| format!("loft level {}: {e}", i + 1))?;
        centers.push(center);
        sizes[usize::from(i != 0)] = size;
    }
    if fair && rings.iter().any(|r| r.len() != rings[0].len()) {
        return Err("fair loft profiles need matching corner counts and seams".into());
    }
    align(&mut rings)?;
    let mut curves = restricted.unwrap_or_default();
    if fair && curves.is_empty() {
        for j in 0..rings[0].len() {
            let path = rings.iter().map(|r| r[j]).collect::<Vec<_>>();
            curves.extend(loft::Cubic::through(&path, &centers));
        }
    }
    if check_boundary {
        let spans = rings.len() - 1;
        separation::simple(rings[0].len(), spans, |i, j| {
            if fair {
                curves[j * spans + i].0.map(|[x, y, ..]| [x, y])
            } else {
                let (a, b) = (rings[i][j], rings[i + 1][j]);
                [a, mix(a, b, 1. / 3.), mix(a, b, 2. / 3.), b].map(|[x, y, _]| [x, y])
            }
        })?;
    }
    // Each signed sector must stay positive about the moving center.
    // This keeps the one-turn fan simple between stations.
    let mut volume = 0.;
    let n = rings[0].len();
    for (i, pair) in rings.windows(2).enumerate() {
        let dz = pair[1][0][2] - pair[0][0][2];
        for j in 0..n {
            if fair {
                // Positive degree-six Bernstein coefficients certify that
                // no sector of the moving fan folds between stations.
                let rail = |k: usize| &curves[(k % n) * (rings.len() - 1) + i];
                let relative = |[x, y, cx, cy]: [f64; 4]| [x - cx, y - cy];
                let area = rail(j).product(rail(j + 1), |a, b| det(relative(a), relative(b)));
                if !planar_caps && area.iter().any(|&x| x <= 1e-10) {
                    return Err(format!("cannot verify fair loft span {} near corner {}. Align seams or add a level",i+1,j+1));
                }
                volume += dz * area.iter().sum::<f64>() / 14.;
                continue;
            }
            let point = |k: usize, l: usize| -> Pair {
                let p = pair[k][l % n];
                let [x, y] = centers[i + k];
                [p[0] - x, p[1] - y]
            };
            let [a, b, c, d] = [point(0, j), point(0, j + 1), point(1, j), point(1, j + 1)];
            let (lo, hi, mid) = (det(a, b), det(c, d), 0.5 * (det(a, d) + det(c, b)));
            // Quadratic in Bernstein form. Positivity on [0,1] requires
            // both ends positive and mid > -sqrt(lo * hi).
            // Parallel offsets have their own nesting certificate. The
            // signed sectors still integrate exactly outside a center fan.
            if !planar_caps && (lo.min(hi) <= 1e-10 || mid + (lo * hi).sqrt() <= 1e-10) {
                return Err(format!(
                    "loft span {} folds near corner {}. Match seams and winding",
                    i + 1,
                    j + 1
                ));
            }
            volume += dz * (lo + mid + hi) / 6.;
        }
    }
    let corners = rings[0]
        .iter()
        .map(|p| [p[0] - centers[0][0], p[1] - centers[0][1]])
        .collect();
    Ok(Route {
        spline: false,
        rolled,
        planar_caps,
        grid: None,
        pockets: Box::default(),
        crown: None,
        curves,
        source: Source::Sections(rings),
        centers,
        sizes,
        corners,
        core: 0.,
        wall_gap: 0.,
        guide: [1., 0., 0.],
        volume,
        extent,
    })
}
