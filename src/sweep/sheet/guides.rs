//! Interpolate a crossing network on the mid-surface. The resulting
//! controls feed the same fair sheet, offsets, trims and fold tests.
use super::*;
use std::array::from_fn;

type Row = Vec<[Length; 3]>;

// A uniform cubic at an interior knot has weights 1:4:1. The two
// linearly continued ends pass through their samples. Solve for all
// coordinates at once, keeping the end controls fixed.
pub(super) fn controls(q: &mut [Point]) {
    let last = q.len() - 1;
    let mut upper = vec![0.; last];
    for i in 1..last {
        upper[i] = 1. / (4. - upper[i - 1]);
        q[i] = from_fn(|k| (6. * q[i][k] - q[i - 1][k]) * upper[i]);
    }
    for i in (1..last).rev() {
        q[i] = from_fn(|k| q[i][k] - upper[i] * q[i + 1][k]);
    }
}

// Cut the cycle at control zero. Solve once with the cut pinned at
// zero and once for its unit response. The missing 1:4:1 equation
// then gives the common endpoint, in linear time even for two guides.
fn interpolate(q: &mut Vec<Point>, closed: bool) {
    if !closed {
        return controls(q);
    }
    let n = q.len();
    let sample = q[0];
    q[0] = [0.; 3];
    q.push(q[0]);
    controls(q);
    q.pop();
    let mut weight = vec![[0.; 3]; n + 1];
    weight[0] = [1.; 3];
    weight[n] = weight[0];
    controls(&mut weight);
    let seam: Point = from_fn(|k| {
        (6. * sample[k] - q[1][k] - q[n - 1][k]) / (4. + weight[1][0] + weight[n - 1][0])
    });
    for (p, w) in q.iter_mut().zip(weight) {
        *p = from_fn(|k| p[k] + w[0] * seam[k]);
    }
}

// Subdivide each cubic without moving the supplied knots.
fn fill(samples: &[Point], step: usize, closed: bool) -> Vec<Point> {
    if step == 1 {
        return samples.to_vec();
    }
    let mut c = samples.to_vec();
    interpolate(&mut c, closed);
    let tangent = |i: usize| {
        if closed {
            return sub(c[(i + 1) % c.len()], c[(i + c.len() - 1) % c.len()]).map(|x| x * 0.5);
        }
        let a = i.saturating_sub(1);
        let b = (i + 1).min(c.len() - 1);
        sub(c[b], c[a]).map(|x| x / (b - a) as f64)
    };
    let mut line = Vec::new();
    for i in 0..samples.len() - usize::from(!closed) {
        let w = [samples[i], samples[(i + 1) % samples.len()]];
        let (a, b) = (tangent(i), tangent(i + 1));
        line.push(w[0]);
        for j in 1..step {
            let t = j as f64 / step as f64;
            line.push(from_fn(|k| {
                let d = w[1][k] - w[0][k];
                w[0][k] + t * (d + (1. - t) * ((1. - t) * (a[k] - d) + t * (d - b[k])))
            }));
        }
    }
    if !closed {
        line.push(*samples.last().unwrap());
    }
    line
}

pub(crate) fn network(sections: &[Row], rails: &[Row], closed: bool) -> Result<Vec<Row>> {
    let dims = |lines: &[Row], max: usize, across: usize, wrap: bool| {
        let n = lines.first()?.len();
        let end = usize::from(!wrap);
        (n <= max
            && across >= 2
            && n >= across
            && (!wrap || n >= 3)
            && (n - end).is_multiple_of(across - end)
            && lines.iter().all(|r| r.len() == n))
        .then(|| (n, (n - end) / (across - end)))
    };
    let (cols, dx) = dims(sections, 128, rails.len(), closed).ok_or(if closed {
        "closed rows need 3 to 128 points, evenly spaced guides starting at point 1 and a point count divisible by the guide count"
    } else {
        "use equal section sizes up to 128 with evenly spaced guide indices, including both ends"
    })?;
    if closed && sections.iter().any(|r| r.first() == r.last()) {
        return Err("omit the repeated seam point in each closed row".into());
    }
    let (rows, dy) = dims(rails, 64, sections.len(), false).ok_or(
        "use equal guide sizes up to 64 with evenly spaced section indices, including both ends",
    )?;
    for (j, section) in sections.iter().enumerate() {
        for (i, rail) in rails.iter().enumerate() {
            if section[i * dx] != rail[j * dy] {
                return Err(format!(
                    "section {} point {} and guide {} point {} must share the same XYZ position",
                    j + 1,
                    i * dx + 1,
                    i + 1,
                    j * dy + 1
                ));
            }
        }
    }
    // Loft the sections first. Interpolate only the residual from the
    // rails, so the common grid is counted once (Gordon interpolation).
    let mut columns: Vec<_> = (0..cols)
        .map(|i| {
            fill(
                &sections
                    .iter()
                    .map(|r| r[i].map(Length::mm))
                    .collect::<Vec<_>>(),
                dy,
                false,
            )
        })
        .collect();
    for j in 0..rows {
        let offsets: Vec<_> = rails
            .iter()
            .enumerate()
            .map(|(i, r)| sub(r[j].map(Length::mm), columns[i * dx][j]))
            .collect();
        let mut row = fill(&offsets, dx, closed);
        for (i, p) in row.iter_mut().enumerate() {
            *p = from_fn(|k| p[k] + columns[i][j][k]);
        }
        interpolate(&mut row, closed);
        for (col, p) in columns.iter_mut().zip(row) {
            col[j] = p;
        }
    }
    for col in &mut columns {
        controls(col);
    }
    lengths(&columns, rows)
}

// At a knot, a uniform cubic pulls its sample toward the neighbors by
// 1/6 of the second difference. Undo one step, limiting the correction
// to 1/6 of the shorter chord to limit overshoot in tight intervals.
fn adjust(line: &mut [Point], closed: bool) {
    let n = line.len();
    let first = line[0];
    let mut prev = if closed { line[n - 1] } else { first };
    let skip = usize::from(!closed);
    for i in skip..n - skip {
        let p = line[i];
        let a = sub(p, prev);
        let b = sub(line.get(i + 1).copied().unwrap_or(first), p);
        prev = p;
        let d = sub(a, b);
        let n2 = dot(d, d);
        if n2 > 0. {
            let w = (dot(a, a).min(dot(b, b)) / n2).sqrt().min(1.) / 6.;
            line[i] = from_fn(|j| p[j] + d[j] * w);
        }
    }
}

// Sections keep their supplied Z. Adjust only the periodic XY loop.
pub(crate) fn contour(row: &mut [[Length; 2]]) -> Result<()> {
    if !(4..=128).contains(&row.len()) {
        return Err("spline(fit) needs 4 to 128 points".into());
    }
    let mut path: Vec<_> = row.iter().map(|[x, y]| [x.mm(), y.mm(), 0.]).collect();
    adjust(&mut path, true);
    for (sample, p) in row.iter_mut().zip(path) {
        for (q, x) in sample.iter_mut().zip(p) {
            *q = Length::nanometres((x * 1e6).round() as i64)?;
        }
    }
    Ok(())
}

pub(crate) fn fit(net: &[Row], closed: bool) -> Result<Vec<Row>> {
    let n = net.first().map_or(0, Vec::len);
    if !(2..=64).contains(&net.len())
        || n < 2 + usize::from(closed)
        || n > 128
        || net.iter().any(|r| r.len() != n)
    {
        return Err(
            "fair(fit) needs matching rows with 2 to 128 points, at least 3 for loops".into(),
        );
    }
    let mut cols = vec![Vec::with_capacity(net.len()); n];
    for row in net.iter() {
        let mut line: Vec<_> = row.iter().map(|p| p.map(Length::mm)).collect();
        adjust(&mut line, closed);
        for (col, p) in cols.iter_mut().zip(line) {
            col.push(p);
        }
    }
    for col in &mut cols {
        adjust(col, false);
    }
    lengths(&cols, net.len())
}

fn lengths(columns: &[Vec<Point>], rows: usize) -> Result<Vec<Row>> {
    let dim = |mm: f64| Length::nanometres((mm * 1e6).round() as i64);
    (0..rows)
        .map(|j| {
            columns
                .iter()
                .map(|col| {
                    let [x, y, z] = col[j];
                    Ok([dim(x)?, dim(y)?, dim(z)?])
                })
                .collect()
        })
        .collect()
}

// Reflect the controls before interpolation and offsetting so a single
// bicubic skin crosses the symmetry plane without an internal wall.
pub(crate) fn reflect(net: &mut Vec<Row>, axis: usize, closed: bool, rails: bool) -> Result<()> {
    if net.len() < 2 || net[0].len() < 2 || net.iter().any(|r| r.len() != net[0].len()) {
        return Err("symmetry requires equal rows of two or more points".into());
    }
    let across = if closed {
        !rails
    } else {
        net.iter().all(|r| r[0][axis].nm() == 0)
    };
    let last = if across { net[0].len() } else { net.len() } - 1;
    if closed && last < 2 {
        return Err("include an interior sample between the two mirror endpoints".into());
    }
    let side = net[1][1][axis].nm().signum();
    for (j, row) in net.iter().enumerate() {
        for (i, p) in row.iter().enumerate() {
            let edge = if across { i } else { j };
            let on_plane = edge == 0 || (closed && edge == last);
            let expected = if on_plane { 0 } else { side };
            if side == 0 || p[axis].nm().signum() != expected {
                if closed {
                    return Err("put both ends of each half loop on the symmetry plane and keep its interior on one side".into());
                }
                return Err("put the first row or column on the symmetry plane and keep the rest on one side".into());
            }
        }
    }
    let expanded = 2 * last + usize::from(!closed);
    if expanded > if across { 128 } else { 64 } {
        return Err("reflected sheet exceeds 64 rows or 128 columns".into());
    }
    let reflect = |p: &mut [Length; 3]| -> Result<()> {
        p[axis] = Length::nanometres(-p[axis].nm())?;
        Ok(())
    };
    if across {
        for row in net {
            let mut other = row[1..=last - usize::from(closed)].to_vec();
            other.iter_mut().try_for_each(reflect)?;
            let start = if closed { row.len() } else { 0 };
            row.splice(start..start, other.into_iter().rev());
        }
    } else {
        let mut other = net[1..=last - usize::from(closed)].to_vec();
        other.iter_mut().flatten().try_for_each(reflect)?;
        let start = if closed { net.len() } else { 0 };
        net.splice(start..start, other.into_iter().rev());
    }
    Ok(())
}
