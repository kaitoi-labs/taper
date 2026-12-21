//! Follow the sampled rings of a round thread. Only the optional atlas
//! changes. Remeshed or highly curved strips can keep the generic charts.
use super::*;
use crate::{eval::Solid, sweep::rail::Path as Rail};
use std::f64::consts::TAU;

impl Surface<'_> {
    pub(super) fn strips(&self, part: &Instance, base: &Charts, alone: bool) -> Option<Charts> {
        let Solid::Tube(tube) = part.solid.as_ref() else {
            return self.split_rim(base);
        };
        let Rail::Helix {
            radius,
            rise,
            turns,
            ..
        } = tube.path()
        else {
            return None;
        };
        // Both diagonals from sweep::strips end the first pair at the
        // first vertex of the next ring. Check the grid before using it.
        let [first, second, ..] = self.mesh.faces.as_slice() else {
            return None;
        };
        let n = second[2] as usize;
        let v = &self.mesh.vertices;
        if first[0..2] != [0, 1] || n < 3 || !v.len().is_multiple_of(n) {
            return None;
        }
        let last = v.len() / n - 1;
        let turns = usize::from(*turns);
        if last < turns || !last.is_multiple_of(turns) {
            return None;
        }
        let steps = last / turns;
        let pitch = rise.mm() / turns as f64;
        let r = radius.mm();
        let stride = (2. * r * (TAU / (2. * steps as f64)).sin()).hypot(pitch / steps as f64);
        let delta = sub(v[1], v[0]);
        let width = dot(delta, delta).sqrt();
        // In an assembly keep whole turns together. A lone spring can
        // instead fill a square with roughly equal strips. Bound frame
        // drift to keep the lengthwise seam facing the shaft.
        let circumference = width * n as f64;
        let length = stride * last as f64;
        let drift = TAU * r / (4. * pitch);
        let run = if alone {
            let across = (length / circumference).sqrt().round().max(1.) as usize;
            last.div_ceil(across)
        } else {
            let turns_per_strip = (24. * circumference / (stride * steps as f64))
                .floor()
                .max(1.) as usize;
            steps * turns_per_strip.min(turns)
        }
        .min((drift * steps as f64).floor().max(1.) as usize);
        let count = last.div_ceil(run);
        if count + 2 >= base.islands.len() {
            return None;
        }
        let mut groups = vec![vec![]; count + 2];
        let mut out = Charts::empty(self.cells.len());
        let seam: Vec<_> = (0..count)
            .map(|i| {
                let row = (i * run + last.min((i + 1) * run)) / 2;
                let radius = |j: usize| {
                    let [x, y, _] = v[row * n + j];
                    x * x + y * y
                };
                (0..n)
                    .min_by(|&a, &b| radius(a).total_cmp(&radius(b)))
                    .unwrap()
            })
            .collect();
        for (i, cell) in self.cells.iter().enumerate() {
            let row = cell.map(|p| p as usize / n);
            let first = *row.iter().min()?;
            let end = *row.iter().max()?;
            if end == first && (first == 0 || first == last) {
                groups[count + usize::from(first == last)].push(i);
                continue;
            }
            if end != first + 1 {
                return None;
            }
            let band = first / run;
            groups[band].push(i);
            let col = cell.map(|p| (p as usize + n - seam[band]) % n);
            let wrap = col.contains(&(n - 1)) && col.contains(&0);
            let start = if wrap { n - 1 } else { *col.iter().min()? };
            if col.iter().any(|&j| j != start && j != (start + 1) % n) {
                return None;
            }
            out.faces[i] = from_fn(|j| {
                let y = if wrap && col[j] == 0 { n } else { col[j] };
                [row[j] as f64 * stride, -(y as f64) * width]
            });
        }
        for (i, patch) in groups.iter().enumerate() {
            if patch.is_empty() {
                return None;
            }
            let valid = if i < count {
                self.accept(patch, &mut out)
            } else {
                self.project(patch, &mut out)
            };
            if !valid {
                return None;
            }
        }
        Some(out)
    }

    // A single narrow rim can set the scale of an entire texture. Try
    // only one existing transverse edge near its middle. Both sides must
    // stay connected and the packer must recover useful resolution.
    fn split_rim(&self, base: &Charts) -> Option<Charts> {
        let extent = |s: &Island| s.size[0].max(s.size[1]);
        let (idx, rim) = base
            .islands
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| extent(a).total_cmp(&extent(b)))?;
        let k = usize::from(rim.size[1] > rim.size[0]);
        let length = rim.size[k];
        if length < 10. * rim.size[1 - k]
            || rim
                .faces
                .iter()
                .all(|&i| dot(self.normals[i], self.normals[rim.faces[0]]) > 0.9)
            || rim.faces.len() < 12
            || base
                .islands
                .iter()
                .enumerate()
                .any(|(i, s)| i != idx && extent(s) * 1.1 > length)
        {
            return None;
        }
        let mut todo: std::collections::HashSet<_> = rim.faces.iter().copied().collect();
        let mut best = None;
        let mut cost = f64::INFINITY;
        for &i in &rim.faces {
            for (j, &other) in self.adjacent[i].iter().enumerate() {
                if other <= i || !todo.contains(&other) {
                    continue;
                }
                let next = (j + 1) % arity(self.cells[i]);
                let a = base.faces[i][j];
                let b = base.faces[i][next];
                let center = ((a[k] + b[k]) / length - 1.).abs();
                if center > 0.25
                    || !base.faces[other].contains(&a)
                    || !base.faces[other].contains(&b)
                {
                    continue;
                }
                let p = self.points(i);
                let d = sub(p[j], p[next]);
                let span = dot(d, d).sqrt();
                let skew = (a[k] - b[k]).abs();
                let score = span * (1. + center) + skew;
                if span < 0.03 * length && skew < span * 0.3 && score < cost {
                    best = Some((i, other));
                    cost = score;
                }
            }
        }
        let (a, b) = best?;
        self.flood(base, &mut todo, a, b);
        if !todo.contains(&b) {
            return None;
        }
        let (left, right): (Vec<_>, Vec<_>) =
            rim.faces.iter().copied().partition(|i| todo.contains(i));
        self.flood(base, &mut todo, b, a);
        if !todo.is_empty() {
            return None;
        }
        let mut out = Charts {
            islands: base.islands.clone(),
            faces: base.faces.clone(),
            original: None,
        };
        out.islands.remove(idx);
        (self.accept(&left, &mut out) && self.accept(&right, &mut out)).then_some(out)
    }
}
