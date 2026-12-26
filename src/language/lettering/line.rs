//! One line of proportional lettering, straight or along an arc.
use super::{sans, Length, Result};

/// Outline first, then its counters.
pub(super) type Loops = Vec<Vec<[Length; 2]>>;

pub(super) struct Line {
    pub height: i64,
    pub weight: u32,
    /// Edge of the ink on the placement: 0 left, 1 center, 2 right.
    pub align: i64,
    pub track: i64,
    pub arc: Option<i64>,
}
pub(super) struct Letter {
    /// Position in the text, spaces included.
    pub index: usize,
    /// Middle of the ink along the line. The islands are centered on it.
    pub center: i64,
    pub islands: Vec<Loops>,
}

impl Line {
    pub fn set(
        &self,
        text: &str,
        custom: impl Fn(char) -> Option<Vec<Loops>>,
    ) -> Result<Vec<Letter>> {
        let scale = self.height as f64 / 1000.;
        let nm = |v: f64| (v * scale).round() as i64;
        // Chords stay within 0.15% of the height, and finer on a large sign.
        let fine = (20_000. / scale).clamp(0.9, 1.5);
        let (mut pen, mut before) = (0, None);
        let mut ends: Option<[i64; 2]> = None;
        let mut letters = vec![];
        for (index, c) in text.chars().enumerate() {
            if let Some(before) = before.replace(c) {
                pen += self.track + nm(sans::kern(before, c));
            }
            if c == ' ' {
                let end = pen + nm(387.);
                ends = Some([ends.map_or(pen, |e| e[0]), end]);
                pen = end;
                continue;
            }
            let (islands, [left, ink, right]) = match custom(c) {
                Some(islands) => {
                    // The drawn origin stays in the middle of its own width.
                    let points = islands.iter().flat_map(|loops| &loops[0]);
                    let half = points.map(|p| p[0].nm().abs()).max().unwrap();
                    (islands, [nm(70.), 2 * half, nm(70.)])
                }
                None => self.draw(c, fine)?,
            };
            let start = pen + left;
            pen = start + ink + right;
            ends = Some([ends.map_or(start, |e| e[0]), start + ink]);
            letters.push(Letter {
                index,
                center: start + ink / 2,
                islands,
            });
        }
        let [a, b] = ends.unwrap();
        let origin = a + (b - a) * self.align / 2;
        for letter in &mut letters {
            letter.center -= origin;
        }
        self.check(&letters, (b - a) as f64)?;
        Ok(letters)
    }
    /// One built-in letter with its space before, ink width and space after.
    fn draw(&self, c: char, fine: f64) -> Result<(Vec<Loops>, [i64; 3])> {
        let scale = self.height as f64 / 1000.;
        let nm = |v: f64| (v * scale).round() as i64;
        let drawn = sans::glyph(c, f64::from(self.weight), fine).ok_or_else(|| {
            format!("style(sans) has no {c:?}. Draw it with glyph(\"{c}\",@outer)")
        })?;
        let space = drawn.bearing.map(nm);
        let place = |p: &[f64; 2]| [nm(p[0]) - space[1] / 2, nm(p[1] - 500.)];
        let path = |p: &Vec<_>| {
            let points = tidy(p.iter().map(place).collect(), self.height as f64 / 20_000.);
            let exact = |p: [i64; 2]| Ok([Length::nanometres(p[0])?, Length::nanometres(p[1])?]);
            points.into_iter().map(exact).collect::<Result<_>>()
        };
        let island = |loops: &Vec<_>| loops.iter().map(path).collect::<Result<_>>();
        let islands = drawn.islands.iter().map(island).collect::<Result<_>>()?;
        Ok((islands, space))
    }
    /// Neighbours turn towards each other below the center of an arc, and a
    /// negative track pulls them together. Separate solids must stay apart.
    fn check(&self, letters: &[Letter], length: f64) -> Result<()> {
        let gap = self.height as f64 / 100.;
        let flat = |a: &Letter, b: &Letter| {
            a.center >= b.center || near(&outlines(a, 0., None), &outlines(b, 0., None), gap)
        };
        // A small mark between two letters can let the outer ones meet.
        if self.track < 0
            && (letters.windows(2).any(|p| flat(&p[0], &p[1]))
                || letters.windows(3).any(|p| flat(&p[0], &p[2])))
        {
            return Err("track(...) makes letters touch. Use a larger value".into());
        }
        let Some(arc) = self.arc else {
            return Ok(());
        };
        let fits = |r: f64| {
            let turn = std::f64::consts::TAU * r;
            let close = |a: &Letter, b: &Letter, shift| {
                near(&outlines(a, 0., Some(r)), &outlines(b, shift, Some(r)), gap)
            };
            length + 10. * gap < turn
                && !letters.windows(2).any(|p| close(&p[0], &p[1], 0.))
                && (letters.len() < 3 || !close(&letters[letters.len() - 1], &letters[0], turn))
        };
        if arc > self.height / 2 && fits(arc as f64) {
            return Ok(());
        }
        let mut r = (arc.max(self.height / 2) as f64).max(length / std::f64::consts::TAU);
        for _ in 0..120 {
            r *= 1.03;
            if fits(r) {
                let um = (r / 1000.).ceil();
                return Err(format!("arc needs room between letters within one turn. Try radius {um}um or larger, or add track(...)"));
            }
        }
        Err("arc needs more room between letters. Add track(...) or shorten the text".into())
    }
}

/// Rounding to the nanometre can leave a point on the line between its
/// neighbours, where a curve bends the other way, or almost on top of one.
fn tidy(mut path: Vec<[i64; 2]>, flat: f64) -> Vec<[i64; 2]> {
    let mut i = 0;
    while i < path.len() && path.len() > 3 {
        let n = path.len();
        let [a, b, c] = [(i + n - 1) % n, i, (i + 1) % n].map(|k| path[k].map(|v| v as f64));
        let [u, v] = [b, c].map(|p| [p[0] - a[0], p[1] - a[1]]);
        let away = (u[0] * v[1] - u[1] * v[0]).abs() / v[0].hypot(v[1]).max(1.);
        if away < flat.max(3.) || (b[0] - c[0]).hypot(b[1] - c[1]) < 1500. {
            path.remove(i);
            i = i.saturating_sub(1);
        } else {
            i += 1;
        }
    }
    path
}
type Outline = Vec<[f64; 2]>;
fn outlines(letter: &Letter, shift: f64, arc: Option<f64>) -> Vec<Outline> {
    let along = letter.center as f64 + shift;
    let place = |p: &[Length; 2]| {
        let [x, y] = p.map(|v| v.nm() as f64);
        let Some(r) = arc else { return [x + along, y] };
        let (sin, cos) = (along / r).sin_cos();
        [x * cos + (y + r) * sin, (y + r) * cos - x * sin]
    };
    let outer = |loops: &Loops| loops[0].iter().map(place).collect();
    letter.islands.iter().map(outer).collect()
}
/// Whether two letters cross or come closer than `gap`.
fn near(a: &[Outline], b: &[Outline], gap: f64) -> bool {
    a.iter().any(|p| {
        b.iter()
            .any(|q| edges(p).any(|e| edges(q).any(|f| touch(e, f, gap))))
    })
}
type Edge = [[f64; 2]; 2];
fn edges(path: &Outline) -> impl Iterator<Item = Edge> + '_ {
    (0..path.len()).map(|i| [path[i], path[(i + 1) % path.len()]])
}
fn touch(e: Edge, f: Edge, gap: f64) -> bool {
    let away = |k: usize| {
        e[0][k].min(e[1][k]) > f[0][k].max(f[1][k]) + gap
            || f[0][k].min(f[1][k]) > e[0][k].max(e[1][k]) + gap
    };
    if away(0) || away(1) {
        return false;
    }
    let side =
        |[a, b]: Edge, p: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let reach = |[a, b]: Edge, p: [f64; 2]| {
        let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
        let t = ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / (dx * dx + dy * dy).max(1.);
        let t = t.clamp(0., 1.);
        (a[0] + t * dx - p[0]).hypot(a[1] + t * dy - p[1])
    };
    side(e, f[0]) * side(e, f[1]) < 0. && side(f, e[0]) * side(f, e[1]) < 0.
        || f.iter().any(|&p| reach(e, p) < gap)
        || e.iter().any(|&p| reach(f, p) < gap)
}
