//! Measure a binary STL in millimetres. Use a closed outward-facing part.
//! Volume sums oriented shells and counts overlapping material repeatedly.
//! Edge pairing cannot rule out intersections or disconnected pieces.
//! A line check takes two fixed coordinates and optional sorted pairs of
//! endpoints on the remaining axis. With --within and no pairs it checks
//! for empty space on that line alone.
//! Exit 0 for a reading or a match, 1 for a mismatch, 2 for an error.
use modeling::{language::length_literal, Result};
use serde_json::json;
use std::{env, fs::File, io::Read, process::ExitCode};

const AXES: [&str; 3] = ["x", "y", "z"];
const LIMIT: u32 = 1_000_000;
const HELP: &str = "probe FILE.stl x=0mm y=0mm [--within 20um 0mm 7mm ...]\nprobe FILE.stl --volume [--within 0.5% 64mm3]";
type Point = [f64; 3];

fn triangles(data: &[u8]) -> Result<impl ExactSizeIterator<Item = Result<[Point; 3]>> + '_> {
    let count = data.get(80..84).ok_or("missing binary STL header")?;
    let n = u32::from_le_bytes(count.try_into().unwrap());
    if n == 0 || n > LIMIT || data.len() != 84 + n as usize * 50 {
        return Err(
            "expected binary STL with 1 to 1,000,000 triangles and matching file size".into(),
        );
    }
    Ok(data[84..].as_chunks::<50>().0.iter().map(|record| {
        let tri = std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                let k = 12 + 12 * i + 4 * j;
                f32::from_le_bytes(record[k..k + 4].try_into().unwrap()) as f64
            })
        });
        if tri
            .iter()
            .flatten()
            .any(|v| !v.is_finite() || v.abs() > 1e6)
        {
            return Err("nonfinite or out-of-range vertex".into());
        }
        Ok(tri)
    }))
}
fn material(data: &[u8], fixed: [Option<f64>; 3], axis: usize) -> Result<Vec<[f64; 2]>> {
    let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
    let (x, y) = (fixed[u].unwrap(), fixed[v].unwrap());
    let mut hits = Vec::new();
    for tri in triangles(data)? {
        let [a, b, c] = tri?.map(|p| [p[u] - x, p[v] - y, p[axis]]);
        if (0..2).any(|i| a[i].min(b[i]).min(c[i]) > 0. || a[i].max(b[i]).max(c[i]) < 0.) {
            continue;
        }
        // Project onto the two fixed axes in cyclic order. Signed areas
        // give both the facing direction and barycentric interpolation.
        let cross = |a: [f64; 3], b: [f64; 3]| a[0] * b[1] - a[1] * b[0];
        let weights = [cross(b, c), cross(c, a), cross(a, b)];
        let scale = [a, b, c]
            .into_iter()
            .map(|p| p[0].abs().max(p[1].abs()))
            .fold(0., f64::max);
        let eps = 64. * f64::EPSILON * scale * scale;
        if weights.iter().any(|d| *d > eps) && weights.iter().any(|d| *d < -eps) {
            continue;
        }
        let det = weights.iter().sum::<f64>();
        if det.abs() <= eps {
            return Err("probe runs along a face or edge. Move it away from the boundary".into());
        }
        let at = a[2] + (weights[1] * (b[2] - a[2]) + weights[2] * (c[2] - a[2])) / det;
        hits.push((at, det < 0., weights.iter().any(|w| w.abs() <= eps)));
    }
    hits.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    // Shared edges and cap vertices may contribute a crossing repeatedly.
    // Never erase a short interval by combining an entry with an exit.
    let mut out = Vec::new();
    let mut start = None;
    let mut prev: Option<(f64, bool, bool)> = None;
    for (h, entry, edge) in hits {
        if let Some((last, sign, shared)) = prev {
            if (h - last).abs() < 1e-8 {
                if entry == sign && edge && shared {
                    continue;
                }
                return Err(
                    "coincident or ambiguous crossings. Move the probe or isolate a part".into(),
                );
            }
        }
        match (entry, start) {
            (true, None) => start = Some(h),
            (false, Some(lo)) => {
                out.push([lo, h]);
                start = None
            }
            _ => {
                return Err(
                    "inconsistent crossings. Check winding, overlap and open surfaces".into(),
                )
            }
        }
        prev = Some((h, entry, edge));
    }
    if start.is_some() {
        return Err("unpaired crossing. Check the mesh".into());
    }
    Ok(out)
}

fn volume(data: &[u8], mut args: impl Iterator<Item = String>) -> Result<bool> {
    let triangles = triangles(data)?;
    let count = triangles.len();
    let mut edges = Vec::with_capacity(3 * count);
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    let mut sum = 0.;
    let mut origin = None;
    let sub = |a: Point, b: Point| -> Point { std::array::from_fn(|k| a[k] - b[k]) };
    let cross = |[a, b, c]: Point, [x, y, z]: Point| [b * z - c * y, c * x - a * z, a * y - b * x];
    for tri in triangles {
        let [a, b, c] = tri?;
        let normal = cross(sub(b, a), sub(c, a));
        if normal == [0.; 3] {
            return Err("zero area triangle".into());
        }
        let ids = [a, b, c].map(|p| {
            for k in 0..3 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
            p.map(|v| if v == 0. { 0 } else { (v as f32).to_bits() })
        });
        for k in 0..3 {
            let (p, q) = (ids[k], ids[(k + 1) % 3]);
            edges.push((p.min(q), p.max(q), p < q));
        }
        // Sum signed tetrahedra relative to a nearby vertex. Starting
        // from the world origin loses precision on distant small parts.
        let p = sub(a, *origin.get_or_insert(a));
        sum += p[0] * normal[0] + p[1] * normal[1] + p[2] * normal[2];
    }
    // Each unoriented edge must occur twice, once each way. Sorting
    // puts duplicate directions together even on a four-face edge.
    edges.sort_unstable();
    let (pairs, rem) = edges.as_chunks::<2>();
    if !rem.is_empty()
        || pairs
            .iter()
            .any(|&[(a, b, s), (c, d, t)]| (a, b) != (c, d) || s == t)
    {
        return Err("unpaired or repeated STL edge. Isolate a closed part".into());
    }
    let measured = sum / 6.;
    if measured <= 0. {
        return Err("nonpositive volume. Check winding".into());
    }
    let mut result = json!({"volume_mm3":measured,"bounds_mm":[low,high],"triangles":count});
    let mut ok = true;
    if let Some(flag) = args.next() {
        let number = |s: String, unit: &str| {
            s.strip_suffix(unit)
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .ok_or(HELP)
        };
        let pct = number(args.next().ok_or(HELP)?, "%")?;
        let expected = number(args.next().ok_or(HELP)?, "mm3")?;
        if flag != "--within" || pct < 0. || expected <= 0. || args.next().is_some() {
            return Err(HELP.into());
        }
        let error = (measured - expected) / expected * 100.;
        if !error.is_finite() {
            return Err("volume ratio out of range".into());
        }
        ok = error.abs() <= pct;
        result["expected_mm3"] = json!(expected);
        result["error_percent"] = json!(error);
        result["tolerance_percent"] = json!(pct);
        result["ok"] = json!(ok);
    }
    println!("{result}");
    Ok(ok)
}
fn run(mut args: impl Iterator<Item = String>) -> Result<bool> {
    let file = args.next().ok_or(HELP)?;
    if matches!(file.as_str(), "-h" | "--help") {
        println!("{HELP}\nGive two fixed coordinates. Endpoints describe successive material intervals along the remaining axis. Use --within with only a tolerance to require an empty line. Volume sums signed shell volumes, including overlaps. Check one closed part at a time.");
        return Ok(true);
    }
    let mut data = Vec::new();
    File::open(file)
        .and_then(|f| f.take(85 + 50 * u64::from(LIMIT)).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    let mut args = args.peekable();
    if args.peek().is_some_and(|a| a == "--volume") {
        args.next();
        return volume(&data, args);
    }
    let mut fixed = [None; 3];
    for _ in 0..2 {
        let arg = args.next().ok_or(HELP)?;
        let (key, value) = arg.split_once('=').ok_or(HELP)?;
        let i = AXES.iter().position(|&a| a == key).ok_or(HELP)?;
        fixed[i] = Some(length_literal(value)?.mm());
    }
    let axis = fixed.iter().position(Option::is_none).unwrap();
    if fixed.iter().flatten().count() != 2 {
        return Err("choose two different axes".into());
    }
    let actual = material(&data, fixed, axis)?;
    let mut report = json!({"axis":AXES[axis],"at_mm":fixed,"material_mm":actual});
    let mut ok = true;
    if let Some(flag) = args.next() {
        if flag != "--within" {
            return Err(HELP.into());
        }
        let tol = length_literal(&args.next().ok_or(HELP)?)?.mm();
        let want = args
            .map(|s| length_literal(&s).map(|l| l.mm()))
            .collect::<Result<Vec<_>>>()?;
        if tol < 0. || want.len() % 2 != 0 || want.windows(2).any(|w| w[0] >= w[1]) {
            return Err(
                "use a nonnegative tolerance and strictly increasing pairs of endpoints".into(),
            );
        }
        let expected = want.as_chunks::<2>().0;
        ok = expected.len() == actual.len()
            && actual
                .iter()
                .flatten()
                .zip(&want)
                .all(|(a, b)| (a - b).abs() <= tol);
        report["expected_mm"] = json!(expected);
        report["tolerance_mm"] = json!(tol);
        report["ok"] = json!(ok);
    }
    println!("{report}");
    Ok(ok)
}
fn main() -> ExitCode {
    match run(env::args().skip(1)) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
