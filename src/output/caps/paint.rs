//! Preserve an existing vertex-color field while replacing its planar fan.
//! Two linear interpolants differ most at vertices of their common subdivision.
use super::*;
use crate::design::Gradient;
use crate::mesh::paint::Ramp;

#[derive(Default)]
pub(in crate::output) struct Paint {
    pub gradient: Option<Gradient>,
    colors: BTreeMap<[u64; 3], Point>,
}

fn det(a: Point, b: Point) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn agrees(a: Point, b: Point) -> bool {
    // Reserve one 16-bit step for quantization of the two color buffers.
    (0..3).all(|i| (a[i] - b[i]).abs() <= 1. / 255. - 1. / 65535.)
}
fn weights(p: Point, a: Point, b: Point) -> Option<(f64, f64)> {
    let area = det(a, b);
    if area == 0. {
        return None;
    }
    let (x, y) = (det(p, b) / area, det(a, p) / area);
    (x >= -1e-9 && y >= -1e-9 && x + y <= 1. + 1e-9).then_some((x, y))
}
fn blend([a, b, c]: [Point; 3], (x, y): (f64, f64)) -> Point {
    std::array::from_fn(|i| a[i] + x * (b[i] - a[i]) + y * (c[i] - a[i]))
}
impl Paint {
    pub(in crate::output) fn get(&self, p: Point) -> Option<Point> {
        self.colors.get(&p.map(f64::to_bits)).copied()
    }
    pub(super) fn transfer(
        &mut self,
        m: &Mesh,
        ring: &[u32],
        start: usize,
        grid: &[[u32; 3]],
        flat: impl Fn(&[u32; 3]) -> bool,
    ) -> Option<()> {
        let Some(g) = self.gradient else {
            return Some(());
        };
        // Bound the work per distinct patch. A hole or a second center
        // needs another interpolation scheme. Keep the original in that case.
        if ring.len() * grid.len() > 1_000_000 {
            return None;
        }
        let mut old = m.faces.iter().filter(|t| flat(t));
        let &center = old.next()?.iter().find(|i| !ring.contains(i))?;
        if !old.all(|t| t.contains(&center)) {
            return None;
        }
        let ramp = Ramp::new(g, &m.vertices[..start]);
        let origin = m.vertices[center as usize];
        let middle = ramp.at(origin);
        let rel = |i: u32| sub(m.vertices[i as usize], origin);
        let mut rim: Vec<_> = ring
            .iter()
            .map(|&i| (rel(i), ramp.at(m.vertices[i as usize])))
            .collect();
        rim.push(rim[0]);
        let mut tints = Vec::new();
        for &p in &m.vertices[start..] {
            let x = sub(p, origin);
            let color = rim.windows(2).find_map(|w| {
                let [(a, u), (b, v)] = [w[0], w[1]];
                weights(x, a, b).map(|uv| blend([middle, u, v], uv))
            })?;
            tints.push(color);
        }
        for tri in grid {
            let [a, b, c] = tri.map(rel);
            let colors = tri.map(|i| {
                if (i as usize) < start {
                    ramp.at(m.vertices[i as usize])
                } else {
                    tints[i as usize - start]
                }
            });
            if let Some(uv) = weights(a.map(|x| -x), sub(b, a), sub(c, a)) {
                if !agrees(middle, blend(colors, uv)) {
                    return None;
                }
            }
            // Only internal edges can cross a spoke. Test each once.
            for j in 0..3 {
                let k = (j + 1) % 3;
                if tri[j] >= tri[k] {
                    continue;
                }
                let p = rel(tri[j]);
                let edge = sub(rel(tri[k]), p);
                for &(r, rgb) in &rim[1..] {
                    let d = det(r, edge);
                    if d == 0. {
                        continue;
                    }
                    let t = det(p, r) / d;
                    let u = det(p, edge) / d;
                    if t > 0.
                        && t < 1.
                        && u > 0.
                        && u < 1.
                        && !agrees(mix(middle, rgb, u), mix(colors[j], colors[k], t))
                    {
                        return None;
                    }
                }
            }
        }
        for (p, c) in m.vertices[start..].iter().zip(tints) {
            self.colors.insert(p.map(f64::to_bits), c);
        }
        Some(())
    }
}
