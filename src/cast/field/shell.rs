//! Hollow the assembled stock before any opening cuts.
use super::*;
use std::collections::VecDeque;

impl Grid {
    // Inside a union the closest member face may be buried. Query the
    // exposed surface in the same lattice as the delivered wall. Keep
    // the signs and the edge crossings of the outside skin unchanged.
    fn measure_inside(&mut self, band: f64) -> Result<()> {
        let (skin, _) = self.extract(0, 0.)?;
        let mut faces = triangles(&skin);
        drop(skin);
        let tree = Tree::build(&mut faces);
        let [w, h, _] = self.size;
        let reach = (self.step * band).powi(2);
        for i in 0..self.values.len() {
            let d = self.values[i];
            if d >= 0.
                || d <= -band
                || (d >= -1. && neighbors(i, w, w * h).iter().any(|&j| self.values[j] >= 0.))
            {
                continue;
            }
            let point = [i % w, i / w % h, i / (w * h)].map(|u| u as f64);
            let p = add(self.origin, scale(point, self.step));
            self.values[i] = -tree.nearest(p, reach).sqrt() / self.step;
        }
        Ok(())
    }

    pub(super) fn hollow(&mut self, wall: f64, assembled_band: Option<f64>) -> Result<()> {
        if let Some(band) = assembled_band {
            self.measure_inside(band)?;
        }
        // Test both the full cavity and the core one pitch farther in.
        // A connection made only of boundary samples can blink open
        // and shut as the lattice shifts. Never export it as reliable.
        self.check_passage(wall, false)?;
        self.check_passage(wall + 1., true)?;
        for d in &mut self.values {
            *d = d.max(-*d - wall);
        }
        Ok(())
    }

    fn check_passage(&self, depth: f64, margin: bool) -> Result<()> {
        let [w, h, _] = self.size;
        let v = &self.values;
        let interior = |i: usize| v[i] < -depth;
        let thin = "shell passage is under-resolved. Widen it or refine pitch";
        let split = "shell offsets collide and split the cavity. Reduce wall thickness or widen the passage";
        let start = (0..v.len()).find(|&i| interior(i)).ok_or(if margin {
            thin
        } else {
            "shell leaves no interior. Reduce wall thickness or pitch"
        })?;
        // One bit per sample. Only padded interior cells enter the queue.
        let mut seen = vec![0u64; v.len().div_ceil(64)];
        let mut queue = VecDeque::from([start as u32]);
        seen[start / 64] |= 1 << (start % 64);
        while let Some(i) = queue.pop_front() {
            for j in neighbors(i as usize, w, w * h) {
                let bit = 1 << (j % 64);
                if interior(j) && seen[j / 64] & bit == 0 {
                    seen[j / 64] |= bit;
                    queue.push_back(j as u32);
                }
            }
        }
        if (0..v.len()).any(|i| interior(i) && seen[i / 64] & (1 << (i % 64)) == 0) {
            return Err(if margin { thin } else { split }.into());
        }
        Ok(())
    }
}

// Interior samples always have the field's exterior padding on every side.
fn neighbors(i: usize, x: usize, xy: usize) -> [usize; 6] {
    [i - 1, i + 1, i - x, i + x, i - xy, i + xy]
}

fn triangles(mesh: &Mesh) -> Vec<Triangle> {
    mesh.faces
        .iter()
        .map(|t| t.map(|i| mesh.vertices[i as usize]))
        .collect()
}

impl Bounds {
    fn meets(self, other: Self) -> bool {
        (0..3).all(|i| self.hi[i] >= other.lo[i] && other.hi[i] >= self.lo[i])
    }
}

impl Tree<'_> {
    // Walk each overlapping pair of leaves once, including pairs
    // inside a leaf. Mesh validation alone only tests edge ownership.
    fn crosses(&self, other: &Self) -> bool {
        if !self.bounds.meets(other.bounds) {
            return false;
        }
        let same = std::ptr::eq(self, other);
        if let Some(pair) = &self.children {
            let [l, r] = pair.as_ref();
            if same {
                return l.crosses(l) || l.crosses(r) || r.crosses(r);
            }
            return l.crosses(other) || r.crosses(other);
        }
        if other.children.is_some() {
            return other.crosses(self);
        }
        for (i, &a) in self.faces.iter().enumerate() {
            let bounds = Bounds::of(a.into_iter());
            if !bounds.meets(other.bounds) {
                continue;
            }
            for &b in &other.faces[if same { i + 1 } else { 0 }..] {
                if bounds.meets(Bounds::of(b.into_iter())) && mesh::collision::intersect(a, b) {
                    return true;
                }
            }
        }
        false
    }
}

pub(in crate::cast) fn check(mesh: &Mesh) -> Result<()> {
    // The triangle test recognizes a common vertex by position. Reject
    // coincident vertices with distinct identities before flattening.
    let mut points: Vec<_> = mesh.vertices.iter().collect();
    points.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if points.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(
            "shell touches itself at a vertex. Reduce wall thickness or refine pitch".into(),
        );
    }
    drop(points);
    let mut faces = triangles(mesh);
    let tree = Tree::build(&mut faces);
    if tree.crosses(&tree) {
        return Err("shell self-intersection. Reduce wall thickness or refine pitch".into());
    }
    Ok(())
}
