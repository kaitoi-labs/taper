use super::Pair;
use crate::Result;

// A deeply concave outline has no center fan. Certify its moving boundary
// instead. A collision, including any adjacent backtrack in a loop with
// at least four sides, forces two non-neighbor edges to meet.
pub(super) fn simple(
    n: usize,
    spans: usize,
    path: impl Fn(usize, usize) -> [Pair; 4],
) -> Result<()> {
    let mut budget = 1_000_000;
    for i in 0..spans {
        let rail = |j: usize| path(i, j % n);
        for a in 0..n {
            for b in a + 2..n {
                if a == 0 && b + 1 == n {
                    continue;
                }
                if !apart([rail(a), rail(a + 1), rail(b), rail(b + 1)], 7, &mut budget) {
                    // If just one edge links the failed pair, its endpoints
                    // can identify a collapse, including across the seam.
                    for (j, k) in [((a + 1) % n, b), ((b + 1) % n, a)] {
                        if (j + 1) % n != k {
                            continue;
                        }
                        if let Some(reason) = collapse(rail(j), rail(k), i + 1) {
                            return Err(format!(
                                "loft profile points {} and {} {reason}. Keep adjacent points distinct and in order",
                                j + 1, k + 1
                            ));
                        }
                    }
                    return Err(format!(
                        "cannot separate edges {} and {} in loft span {}. Match seams or add a station",
                        a+1,b+1,i+1
                    ));
                }
            }
        }
    }
    Ok(())
}

// Explain only a proven coincidence. A rotating edge can reverse its
// projection without collapsing, so require a shared coordinate throughout.
fn collapse(p: Rail, q: Rail, span: usize) -> Option<String> {
    if p == q {
        // A single cage loop can also be tested in isolation.
        return Some("coincide".into());
    }
    for (end, level) in [(0, span), (3, span + 1)] {
        if p[end] == q[end] {
            return Some(format!("coincide at level {level}"));
        }
    }
    for axis in 0..2 {
        let gap = |t: usize| p[t][axis] - q[t][axis];
        if gap(0) * gap(3) < 0. && (0..4).all(|t| p[t][1 - axis] == q[t][1 - axis]) {
            return Some(format!(
                "swap order in span {span} (levels {span} and {})",
                span + 1
            ));
        }
    }
    None
}

fn apart<const N: usize>(r: [[Pair; 4]; N], depth: u8, budget: &mut usize) -> bool {
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    // Compare corresponding Bernstein coefficients. A gap with a fixed
    // sign on one axis bounds the entire interval, even under translation.
    let separates = |[x, y]: Pair| {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for a in &r[..N / 2] {
            for b in &r[N / 2..] {
                for j in 0..4 {
                    let v = (a[j][0] - b[j][0]) * x + (a[j][1] - b[j][1]) * y;
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
            }
        }
        let eps = 1e-8 * x.hypot(y);
        lo > eps || hi < -eps
    };
    if separates([1., 0.]) || separates([0., 1.]) {
        return true;
    }
    for i in (0..N).filter(|i| (i + 1) % (N / 2) != 0) {
        let [a, b] = [r[i][0], r[i + 1][0]];
        if separates([a[1] - b[1], b[0] - a[0]]) {
            return true;
        }
    }
    let mid = |a: Pair, b: Pair| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
    depth > 0
        && [false, true].into_iter().all(|flip| {
            let half = r.map(|mut v| {
                if flip {
                    v.reverse()
                }
                let [a, b, c, d] = v;
                let [p, q, s] = [mid(a, b), mid(b, c), mid(c, d)];
                let t = mid(p, q);
                [a, p, t, mid(t, mid(q, s))]
            });
            apart(half, depth - 1, budget)
        })
}

type Rail = [Pair; 4];

// Certify every height coefficient along one common direction. A rotating
// section may outgrow its initial chord. The extreme rays then suggest
// another axis, which still has to pass the same strict projection test.
fn forward(p: Pair, q: Pair, pairs: &[(&Rail, &Rail)]) -> bool {
    let vectors = || {
        pairs
            .iter()
            .flat_map(|(a, b)| (0..4).map(|k| [b[k][0] - a[k][0], b[k][1] - a[k][1]]))
    };
    let accepts = |[x, y]: Pair| {
        let eps = 1e-9 * x.hypot(y);
        vectors().all(|[u, v]| u * x + v * y > eps)
    };
    if accepts([q[0] - p[0], q[1] - p[1]]) {
        return true;
    }
    let mut lo = [q[0] - p[0], q[1] - p[1]];
    let mut hi = lo;
    for v in vectors() {
        if lo[0] * v[1] < lo[1] * v[0] {
            lo = v;
        }
        if hi[0] * v[1] > hi[1] * v[0] {
            hi = v;
        }
    }
    let l = lo[0].hypot(lo[1]);
    let h = hi[0].hypot(hi[1]);
    accepts([lo[0] * h + hi[0] * l, lo[1] * h + hi[1] * l])
}

// Each arc advances along a fixed axis. At each join a plane through
// the moving endpoint separates the incident control polygons.
// Non-neighbors reuse the moving hull test.
pub(super) fn arcs(strip: &[[Rail; 4]], budget: &mut usize) -> bool {
    let n = strip.len();
    for (i, a) in strip.iter().enumerate() {
        let b = &strip[(i + 1) % n];
        let edges = [(&a[0], &a[1]), (&a[1], &a[2]), (&a[2], &a[3])];
        let join = [
            (&a[0], &a[3]),
            (&a[1], &a[3]),
            (&a[2], &a[3]),
            (&b[0], &b[1]),
            (&b[0], &b[2]),
            (&b[0], &b[3]),
        ];
        if !forward(a[0][0], a[3][0], &edges) || !forward(a[2][0], b[1][0], &join) {
            return false;
        }
        for (j, c) in strip.iter().enumerate().skip(i + 2) {
            if i == 0 && j + 1 == n {
                continue;
            }
            if !apart([a[0], a[1], a[2], a[3], c[0], c[1], c[2], c[3]], 7, budget) {
                return false;
            }
        }
    }
    true
}
