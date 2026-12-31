//! Improve uneven sampling on detailed outlines and perforated extrusions.
//! Subdivide only straight CAD segments. Keep every curved wall sample.
use super::*;
use crate::turn::{
    prism::{self, Boundary},
    radial::key,
};

mod grid;

enum Spacing {
    Plate,
    Trim,
    Outline,
    Turning,
    Retry(f64),
    Graded,
}

fn flat(m: &Mesh, [a, b, c]: [u32; 3]) -> bool {
    let z = |i: u32| m.vertices[i as usize][2];
    z(a) == z(b) && z(a) == z(c)
}

pub(super) fn improve(
    old: &Mesh,
    body: &Boundary,
    room: usize,
    refined: bool,
    turned: bool,
) -> Option<Mesh> {
    if !(64..=4096).contains(&old.faces.len()) || body.rounding.is_some() {
        return None;
    }
    let mut baseline = None;
    let mut fit = |mode| {
        let m = layout(old, body, room, mode)?;
        let before = baseline.get_or_insert_with(|| measure(old, refined));
        let after = measure(&m, true);
        after
            .improves(before, old.faces.len(), m.faces.len())
            .then_some(m)
    };
    if old.faces.len() < 128 {
        return if !turned && body.has_arcs() {
            fit(Spacing::Graded)
        } else {
            None
        };
    }
    // Retain any successful layout before considering a different pitch.
    if turned || body.has_arcs() {
        let first = if turned {
            fit(Spacing::Turning)
        } else {
            grid::fill(old, body, room)
                .or_else(|| fit(Spacing::Plate))
                .or_else(|| fit(Spacing::Trim))
        };
        if first.is_some() {
            return first;
        }
        // On extrusions, limit this pass to flat plates with simple cuts.
        // Splitting the long sides of a sampled tool profile can change
        // the normal at a tangent point.
        if !turned
            && (body.faces.iter().filter(|f| f.cap.is_some()).count() != 2
                || body.tools.values().any(
                    |t| matches!(&t.outline, prism::Footprint::Polygon(points) if points.len() > 4),
                ))
        {
            return recessed(old, body, room, refined);
        }
        // Straight edges allow wider spacing. Keep every curved wall
        // sample and reject any increase in long, narrow faces.
        let before = baseline.unwrap_or_else(|| measure(old, refined));
        if before.peak < 12 || before.thin == 0 {
            return None;
        }
        let scale = if turned { 1.6 } else { 2.5 };
        let m = layout(old, body, room, Spacing::Retry(scale))?;
        let after = measure(&m, true);
        (after.peak < before.peak
            && after.stretched <= before.stretched
            && after.improves(&before, old.faces.len(), m.faces.len()))
        .then_some(m)
    } else {
        fit(Spacing::Outline).or_else(|| {
            if old.faces.len() <= 512 {
                fit(Spacing::Graded)
            } else {
                None
            }
        })
    }
}

fn layout(old: &Mesh, body: &Boundary, room: usize, mode: Spacing) -> Option<Mesh> {
    let point = |i: u32| old.vertices[i as usize];
    let xy = |i| {
        let [x, y, _] = key(point(i));
        (x, y)
    };
    let mut caps = [vec![], vec![]];
    let mut walls = Vec::new();
    let mut pitch = Vec::new();
    let mut poor = 0;
    for &tri in &old.faces {
        let [a, b, c] = tri.map(point);
        if flat(old, tri) {
            let e = sub(b, a);
            let f = sub(c, a);
            let n = cross(e, f)[2];
            caps[usize::from(n > 0.)].push(tri);
            let g = sub(c, b);
            poor += usize::from(n.abs() * 16. < dot(e, e) + dot(f, f) + dot(g, g));
        } else {
            if a[2] == b[2] {
                let d = sub(b, a);
                pitch.push(dot(d, d).sqrt());
            }
            walls.push(tri);
        }
    }
    let graded = matches!(mode, Spacing::Graded);
    let threshold = if graded { 4 } else { 16 };
    if poor < threshold || pitch.is_empty() {
        return None;
    }
    let mid = pitch.len() / 2;
    let pitch = *pitch.select_nth_unstable_by(mid, f64::total_cmp).1;
    let (lo, hi) = body.z_range();
    // Closely sampled outlines (including lettering) and shallow trims
    // need fewer interior points than a deep plate.
    let pocket = matches!(mode, Spacing::Turning | Spacing::Retry(_));
    let alternate = !(pocket || matches!(mode, Spacing::Plate));
    let light = graded || matches!(mode, Spacing::Outline) || (alternate && hi - lo < pitch);
    let straight: std::collections::BTreeSet<_> = body
        .faces
        .iter()
        .filter(|face| face.cap.is_none() && face.bend.is_none())
        .map(|face| face.rings[0][0])
        .filter(|e| e.angle == 0.)
        .map(|e| (key(e.a), key(e.b)))
        .collect();
    let mut m = Mesh {
        vertices: old.vertices.clone(),
        faces: Vec::with_capacity(old.faces.len()),
    };
    let mut cuts = HashMap::new();
    let strips = || walls.chunk_by(|a, b| (0..2).all(|i| xy(a[i]) == xy(b[i])));
    let mut levels = HashMap::new();
    // A wall with one step has three triangles. Propagate its intermediate
    // height to the long side if the wall is narrow. The neighboring wall
    // must use that same vertex, independent of the original diagonal.
    for strip in strips().filter(|g| alternate && g.len() == 3) {
        let [a, b, _] = strip[0];
        let d = sub(point(a), point(b));
        let h = point(strip[2][2])[2] - point(a)[2];
        if h * h <= 36. * dot(d, d) {
            continue;
        }
        for (u, v) in [(a, b), (b, a)] {
            let mut nodes = strip.iter().map(|f| f[2]);
            let mut same = nodes.clone().filter(|&k| xy(k) == xy(u));
            let last = same.next()?;
            if same.next().is_some() {
                continue;
            }
            let z = point(nodes.find(|&k| xy(k) == xy(v))?)[2];
            let [x, y, _] = point(u);
            levels.entry((u, last)).or_insert_with(|| {
                m.vertices.push([x, y, z]);
                (m.vertices.len() - 1) as u32
            });
        }
    }
    let stepped = !levels.is_empty();
    if alternate && !light && !stepped {
        return None;
    }
    let spacing = pitch
        * if stepped {
            1.5
        } else if graded {
            // A small radius needs a local transition to the long sides.
            // Preserve the corner samples without spreading their pitch across the face.
            if body.has_arcs() {
                6.
            } else {
                1.
            }
        } else if light {
            3.
        } else if let Spacing::Retry(scale) = mode {
            scale
        } else if pocket {
            1.25
        } else {
            1.75
        };
    let limit = old.faces.len()
        + room.min(old.faces.len() * if stepped || pocket || graded { 2 } else { 1 });
    let mut near = Vec::new();
    if graded || stepped || pocket || (light && matches!(mode, Spacing::Trim)) {
        near.resize(old.vertices.len(), f64::INFINITY);
        for &[a, b, _] in &walls {
            if point(a)[2] == point(b)[2] {
                let d = sub(point(a), point(b));
                for x in [a, b] {
                    near[x as usize] = near[x as usize].min(dot(d, d).sqrt());
                }
            }
        }
    }
    // The prism sampler walks two vertical columns from bottom to top.
    for strip in strips() {
        let [a, b, _] = strip[0];
        if point(a)[2] != point(b)[2] {
            return None;
        }
        let edge = sub(point(a), point(b));
        let length = dot(edge, edge).sqrt();
        let count = if straight.contains(&(key(point(a)), key(point(b)))) {
            (length / spacing).round().clamp(1., 16.) as usize
        } else {
            1
        };
        if count < 3 && strip.len() == 2 && !stepped {
            m.faces.extend_from_slice(strip);
            continue;
        }
        let mut left = vec![a];
        let mut right = vec![b];
        for &[_, _, c] in strip {
            let column = if xy(c) == xy(a) {
                &mut left
            } else if xy(c) == xy(b) {
                &mut right
            } else {
                return None;
            };
            if let Some(&i) = levels.get(&(*column.last()?, c)) {
                column.push(i);
            }
            column.push(c);
        }
        let (c, d) = (*left.last()?, *right.last()?);
        if point(c)[2] != point(d)[2] {
            return None;
        }
        if count >= 3 {
            let mut bottom = vec![];
            let mut top = vec![];
            // Ease into a very short adjacent edge without sampling the
            // entire straight run at the finest local scale.
            let close = |i: u32| {
                near.get(i as usize)
                    .map(|n| 3. * n / length)
                    .filter(|&t| t < 0.7 / count as f64)
            };
            let steps = (1..count).map(|i| i as f64 / count as f64);
            for t in close(a)
                .into_iter()
                .chain(steps)
                .chain(close(b).map(|t| 1. - t))
            {
                let mut insert = |x, y| {
                    let p = caps::mix(point(x), point(y), t);
                    m.vertices.push(p);
                    (m.vertices.len() - 1) as u32
                };
                let col = [insert(a, b), insert(c, d)];
                bottom.push(col[0]);
                top.push(col[1]);
                zip(&mut m, &left, &col);
                left = col.to_vec();
            }
            bottom.reverse();
            cuts.insert((b, a), bottom);
            cuts.insert((c, d), top);
        }
        zip(&mut m, &left, &right);
        if m.faces.len() > limit {
            return None;
        }
    }
    // A triangle may touch two or three subdivided lines. Every
    // split consumes one original side, so depth is bounded by three.
    fn split(out: &mut Vec<[u32; 3]>, cuts: &mut HashMap<(u32, u32), Vec<u32>>, mut f: [u32; 3]) {
        for _ in 0..3 {
            let [a, b, c] = f;
            if let Some(points) = cuts.remove(&(a, b)) {
                let mut last = a;
                for v in points.into_iter().chain([b]) {
                    split(out, cuts, [last, v, c]);
                    last = v;
                }
                return;
            }
            f.rotate_left(1);
        }
        out.push(f);
    }
    let mut rim = vec![false; m.vertices.len()];
    for &j in m.faces.iter().flatten() {
        rim[j as usize] = true;
    }
    for (i, group) in caps.into_iter().enumerate() {
        let start = m.faces.len();
        for f in group {
            split(&mut m.faces, &mut cuts, f);
        }
        // Cap refinement only inserts triangles. Stop if the unrefined
        // cap already exceeds the available budget.
        if m.faces.len() > limit {
            return None;
        }
        prism::space_cap(
            &mut m,
            start,
            i == 1,
            limit,
            prism::Spacing::Plate { rim: &rim, light },
        )?;
        // The opposite cap shares no edges with the first cap. Its
        // triangles cannot remove an acute corner left on this side.
        if i == 0 && m.faces.len() > start && measure(&m, true).thin != 0 {
            return None;
        }
    }
    if !cuts.is_empty() || m.faces.len() > limit {
        return None;
    }
    m.validate().ok()?;
    Some(m)
}

pub(super) fn better(old: &Mesh, m: &Mesh, refined: bool, grid: bool) -> bool {
    // Judge the emitted polygons, including the walls and any paired cells.
    // Mesh face counts here are triangle equivalents, so comparing triangle
    // fractions also preserves the fraction of quads in the output.
    measure(m, grid).improves(&measure(old, refined), old.faces.len(), m.faces.len())
}

#[derive(Default)]
pub(in crate::output) struct Quality {
    pub(in crate::output) peak: usize,
    pub(in crate::output) thin: usize,
    pub(in crate::output) tris: usize,
    stretched: usize,
    pub(in crate::output) worst_thin: f64,
    pub(in crate::output) busy: usize,
}

impl Quality {
    fn improves(&self, old: &Self, before: usize, after: usize) -> bool {
        old.thin > 0
            && self.thin == 0
            && self.peak <= old.peak
            && self.tris * before <= old.tris * after
    }
}

fn measure(m: &Mesh, refined: bool) -> Quality {
    scan(m, refined, |_| {})
}

// Keep the pairings used for the score. The cap writer can emit them
// directly instead of building a second edge map and sorting again.
pub(in crate::output) fn scan(m: &Mesh, refined: bool, mut emit: impl FnMut([u32; 4])) -> Quality {
    let mut degree = vec![0; m.vertices.len()];
    let mut result = Quality::default();
    let mut count = |q: [u32; 4]| {
        emit(q);
        let size = arity(q);
        result.tris += usize::from(size == 3);
        let (mut shortest, mut longest) = (f64::INFINITY, 0_f64);
        let v = q.map(|i| m.vertices[i as usize]);
        for i in 0..size {
            degree[q[i] as usize] += 1;
            let x = sub(v[(i + 1) % size], v[i]);
            let y = sub(v[(i + size - 1) % size], v[i]);
            shortest = shortest.min(dot(x, x));
            longest = longest.max(dot(x, x));
            let cos = dot(x, y);
            // cos²(10°), avoiding inverse trig and normalization per corner.
            if cos > 0. && cos * cos > 0.9698463103929541 * dot(x, x) * dot(y, y) {
                result.thin += 1;
                result.worst_thin = result.worst_thin.max(cos * cos / (dot(x, x) * dot(y, y)));
            }
        }
        // Compare squared edge lengths for an aspect ratio over 8:1.
        result.stretched += usize::from(longest > 64. * shortest);
    };
    if refined {
        borders(
            m,
            false,
            false,
            |p| p.iter().all(|v| v[2] == p[0][2]),
            &mut count,
        );
    } else {
        polygons(m).for_each(&mut count)
    }
    for d in degree {
        result.peak = result.peak.max(d);
        result.busy += usize::from(d >= 8);
    }
    result
}
fn zip(m: &mut Mesh, l: &[u32], r: &[u32]) {
    let (mut i, mut j) = (0, 0);
    while i + 1 < l.len() || j + 1 < r.len() {
        let mid = |a: u32, b: u32| m.vertices[a as usize][2] + m.vertices[b as usize][2];
        let (a, b) = (l[i], r[j]);
        let c = if j + 1 < r.len() && (i + 1 == l.len() || mid(b, r[j + 1]) <= mid(a, l[i + 1])) {
            j += 1;
            r[j]
        } else {
            i += 1;
            l[i]
        };
        m.faces.push([a, b, c]);
    }
}

// Existing grids take precedence. On a plate with a deep circular
// pocket, preserve all wall samples and spend the remaining allowance
// independently on the two outside caps. No shared edge may move.
fn recessed(old: &Mesh, body: &Boundary, room: usize, refined: bool) -> Option<Mesh> {
    if body.tools.is_empty() || body.tools.len() > 16 {
        return None;
    }
    let before = measure(old, refined);
    if before.peak < 12 || before.thin == 0 {
        return None;
    }
    let mut m = old.clone();
    let limit = m.faces.len() + room.min(2 * m.faces.len());
    ends::floors(&mut m, body, limit)?;
    let boundary = m.vertices.len();
    let (lo, hi) = body.z_range();
    for (z, up) in [(lo, false), (hi, true)] {
        let mut cap = Vec::new();
        m.faces.retain(|t| {
            if t.iter().all(|&j| m.vertices[j as usize][2] == z) {
                cap.push(*t);
                false
            } else {
                true
            }
        });
        let start = m.faces.len();
        m.faces.extend(cap);
        let budget = if up {
            limit
        } else {
            (m.faces.len() + limit) / 2
        };
        prism::space_cap(&mut m, start, up, budget, prism::Spacing::End { boundary })?;
    }
    let after = measure(&m, true);
    if (after.peak > 10 && after.peak * 2 > before.peak)
        || after.thin >= before.thin
        || after.stretched > before.stretched
        || after.tris * old.faces.len() > before.tris * m.faces.len()
        || m.faces.len() > limit
    {
        return None;
    }
    m.validate().ok()?;
    Some(m)
}

// Boolean plates can have several horizontal levels, including ledges and
// through cuts. Work only on crowded levels. All input vertices stay fixed.
pub(super) fn layered(old: &Mesh, room: usize) -> Option<Mesh> {
    let n = old.faces.len();
    if !(96..=8192).contains(&n) || room < 2 {
        return None;
    }
    let before = measure(old, false);
    if before.peak < 12 || before.thin == 0 {
        return None;
    }

    let boundary = old.vertices.len();
    let mut m = Mesh {
        vertices: old.vertices.clone(),
        faces: Vec::with_capacity(n),
    };
    let mut levels = BTreeMap::<_, Vec<_>>::new();
    for &face in &old.faces {
        if flat(old, face) {
            let [a, b, c] = face.map(|id| old.vertices[id as usize]);
            let up = cross(sub(b, a), sub(c, a))[2] > 0.;
            levels.entry((a[2].to_bits(), up)).or_default().push(face);
        } else {
            m.faces.push(face);
        }
    }
    // Each spacing pass visits the whole vertex array. Bound the number
    // of passes on models with many small steps.
    if levels.len() > 32 {
        return None;
    }
    let limit = n + room.min(n);
    let mut count = vec![0usize; boundary];
    let mut left = n - m.faces.len();
    for ((_, up), level) in levels {
        let start = m.faces.len();
        left -= level.len();
        let mut peak = 0;
        for &i in level.iter().flatten() {
            count[i as usize] += 1;
            peak = peak.max(count[i as usize]);
        }
        for &i in level.iter().flatten() {
            count[i as usize] = 0;
        }
        m.faces.extend_from_slice(&level);
        if peak >= 12 {
            let cap = (m.faces.len() + level.len() * 3 / 2).min(limit - left);
            prism::space_cap(&mut m, start, up, cap, prism::Spacing::End { boundary })?;
        }
    }
    let after = measure(&m, true);
    if after.peak >= before.peak
        || after.thin >= before.thin
        || after.stretched > before.stretched
        || after.tris * n > before.tris * m.faces.len()
        || m.faces.len() > limit
    {
        return None;
    }
    m.validate().ok()?;
    Some(m)
}
