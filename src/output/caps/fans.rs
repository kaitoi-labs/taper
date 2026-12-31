//! Residual fans on sampled sections. Preserve the perimeter and the
//! budgets for existing grids before considering these denser fills.
use super::*;

const MIN_SPOKES: usize = 48;

pub(super) fn prepare(
    edges: &mut Vec<(u32, u32)>,
    count: usize,
    faces: &[[u32; 3]],
    flat: impl Fn(&[u32; 3]) -> bool,
) -> bool {
    // Bound sorting work to one normal rim plus two opposite uses
    // of an equally dense wall. Reject more complex cases.
    if !(MIN_SPOKES..=512).contains(&count)
        || !count.is_multiple_of(2)
        || edges.len() < count
        || edges.len() > 3 * 1024
    {
        return false;
    }
    edges.sort_unstable();
    // A wall crossing the plane of a recessed floor contributes an
    // edge in both directions. Neither side bounds the floor.
    if edges.len() > count {
        *edges = edges
            .iter()
            .copied()
            .filter(|&(a, b)| edges.binary_search(&(b, a)).is_err())
            .collect();
    }
    // A disk with n triangles and n boundary edges has one interior
    // vertex. Some spokes can be flipped during adaptive sampling.
    if edges.len() != count {
        return false;
    }
    let Some(&hub) = faces
        .iter()
        .filter(|f| flat(f))
        .flatten()
        .find(|i| edges.binary_search_by_key(*i, |e| e.0).is_err())
    else {
        return false;
    };
    faces
        .iter()
        .filter(|f| flat(f) && f.contains(&hub))
        .nth(MIN_SPOKES - 1)
        .is_some()
}

// For a long flat between tight shoulders, place a transition
// opposite the widest two-edge run. Regular rims start between axes.
pub(super) fn align(ring: &[u32], v: &[Point]) -> (usize, Smooth) {
    let n = ring.len();
    let p = |i: usize| v[ring[i % n] as usize];
    let mut longest = 0.;
    let mut shortest = f64::INFINITY;
    let mut start = 0;
    for i in 0..n {
        let d = sub(p(i + 2), p(i));
        let span = dot(d, d);
        shortest = shortest.min(span);
        if span > longest {
            longest = span;
            start = i;
        }
    }
    // Span is squared. A ratio above 8:1 needs stronger weighting at short edges.
    if longest > 64. * shortest {
        ((start + n / 2 + 2) % n, Smooth::Uneven)
    } else {
        (n / 8, Smooth::Balance)
    }
}
