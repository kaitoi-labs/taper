//! Project a side silhouette into the frame of a known straight segment.
//! These are estimates in the image plane, never a reconstruction of hidden depth.
use super::{facts, size, Output};
use image::RgbaImage;
use photo_core::Result;
use serde::Deserialize;
use serde_json::json;

type Point = [f64; 2];
type Row = [Option<f64>; 2];

#[derive(Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum Subject {
    #[default]
    Dark,
    Light,
    Color,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Plan {
    version: u8,
    points_px: [Point; 2],
    along_mm: Point,
    inside_px: Point,
    scan_mm: Point,
    cuts: Vec<f64>,
    near: Option<Point>,
    far: Option<Point>,
    threshold: u8,
    #[serde(default)]
    subject: Subject,
    click_px: f64,
    #[serde(default)]
    max_gap_px: u8,
}

struct Frame {
    start: Point,
    axis: Point,
    inward: Point,
    scale: f64,
}

impl Plan {
    fn frame(&self, im: &RgbaImage, points: [Point; 2]) -> Result<Frame> {
        let [a, b] = points;
        let scale = size(im).scale(points, self.along_mm[1] - self.along_mm[0])?;
        let (x, y) = (b[0] - a[0], b[1] - a[1]);
        let len = x.hypot(y);
        let side = ((self.inside_px[1] - a[1]) * x - (self.inside_px[0] - a[0]) * y) / len;
        if len < 16. || side.abs() < 2. {
            return Err("weak_profile_anchor");
        }
        let axis = [x / len, y / len];
        let inward = [-axis[1] * side.signum(), axis[0] * side.signum()];
        Ok(Frame {
            start: a,
            axis,
            inward,
            scale,
        })
    }

    // Never bridge gaps unless the caller identified a thin stripe. Budget
    // the total across the entire cut. A clipped edge has no position.
    fn row(&self, im: &RgbaImage, f: &Frame, at: f64, threshold: u8) -> Result<Row> {
        let along = (at - self.along_mm[0]) / f.scale;
        let [lo, hi] = self.scan_mm;
        let n = ((hi - lo) / f.scale).ceil();
        if !(4.0..=12000.).contains(&n) {
            return Err("invalid_profile_span");
        }
        let step = (hi - lo) / n;
        let mut run = None;
        let mut skipped = 0;
        for i in 0..=n as usize {
            let d = (lo + i as f64 * step) / f.scale;
            let [x, y] = [0, 1].map(|j| (f.start[j] + along * f.axis[j] + d * f.inward[j]).round());
            if !(0.0..im.width() as f64).contains(&x) || !(0.0..im.height() as f64).contains(&y) {
                return Ok([None; 2]);
            }
            let [r, g, b, a] = im.get_pixel(x as u32, y as u32).0;
            let light = (u16::from(r) * 77 + u16::from(g) * 150 + u16::from(b) * 29) / 256;
            let foreground = match self.subject {
                Subject::Dark => light < u16::from(threshold),
                Subject::Light => light >= u16::from(threshold),
                Subject::Color => r.max(g).max(b) - r.min(g).min(b) >= threshold,
            };
            if a >= 128 && foreground {
                let (_, last) = run.get_or_insert((i, i));
                skipped += i.saturating_sub(*last + 1);
                if skipped > usize::from(self.max_gap_px) {
                    return Ok([None; 2]);
                }
                *last = i;
            }
        }
        let Some((a, b)) = run else {
            return Ok([None; 2]);
        };
        if b - a <= skipped {
            return Ok([None; 2]);
        }
        let visible = |range: Option<Point>| range.is_some_and(|[p, q]| (p..=q).contains(&at));
        Ok([
            (a > 0 && visible(self.near)).then_some(lo + (a as f64 - 0.5) * step),
            (b < n as usize && visible(self.far)).then_some(lo + (b as f64 + 0.5) * step),
        ])
    }

    pub(super) fn measure(&self, im: &RgbaImage) -> Result<Output> {
        if self.version != 1 {
            return Err("unsupported_version");
        }
        let [x, y] = self.inside_px;
        let width = self.along_mm[1] - self.along_mm[0];
        if self.max_gap_px > 16
            || !(3..=32).contains(&self.cuts.len())
            || !(0.0..im.width() as f64).contains(&x)
            || !(0.0..im.height() as f64).contains(&y)
            || !(0.001..=1e6).contains(&width)
            || !(0.5..=8.).contains(&self.click_px)
            || !(13..=243).contains(&self.threshold)
            || self.near.is_none() && self.far.is_none()
            || [self.near, self.far]
                .into_iter()
                .flatten()
                .any(|[from, to]| from > to)
        {
            return Err("invalid_profile");
        }
        let f = self.frame(im, self.points_px)?;
        let dir = (self.cuts[1] - self.cuts[0]).signum();
        if self
            .cuts
            .windows(2)
            .any(|p| (p[1] - p[0]) * dir < 2. * f.scale)
        {
            return Err("invalid_profile_cuts");
        }

        // Keep the same frame for each triple. Independent worst cases at
        // neighboring cuts would erase the evidence for a bend.
        let mut heights = Vec::new();
        let mut turns = Vec::new();
        let e = self.click_px;
        let shifts = [[-e, -e], [-e, e], [e, -e], [e, e]];
        let shift = |p: Point, d: Point| [p[0] + d[0], p[1] + d[1]];
        let [a, b] = self.points_px;
        let poses = shifts
            .iter()
            .flat_map(|u| shifts.iter().map(move |v| [shift(a, *u), shift(b, *v)]));
        for points in std::iter::once(self.points_px).chain(poses) {
            let pose = self.frame(im, points)?;
            if pose.inward[0] * f.inward[0] + pose.inward[1] * f.inward[1] < 0.95 {
                return Err("weak_profile_anchor");
            }
            for threshold in [self.threshold, self.threshold - 12, self.threshold + 12] {
                let samples = self
                    .cuts
                    .iter()
                    .map(|&at| self.row(im, &pose, at, threshold))
                    .collect::<Result<Vec<_>>>()?;
                let mut bends = vec![[None; 2]; samples.len()];
                for (i, bend) in bends.iter_mut().enumerate().take(samples.len() - 1).skip(1) {
                    *bend = [0, 1].map(|j| {
                        let angle = |k: usize| {
                            Some(
                                (samples[k + 1][j]? - samples[k][j]?)
                                    .atan2((self.cuts[k + 1] - self.cuts[k]).abs()),
                            )
                        };
                        Some((angle(i)? - angle(i - 1)?).to_degrees())
                    });
                }
                heights.push(samples);
                turns.push(bends);
            }
        }
        let profile = bands(&mut heights, f.scale);
        let available = profile.iter().filter(|row| row.is_some()).count();
        Ok(facts(
            json!({"version":1,"op":"profile","upright":im.dimensions(),"depth":null,"evidence":"estimated",
            "max_gap_px":self.max_gap_px,"scale_mm_per_px":f.scale,"scale_scope":"side_projection","status":if available<3 {"withheld"}else{"review"},
            "cuts":self.cuts,"profile":profile,"turns":bands(&mut turns,0.),"samples_mm":heights[0],"samples_deg":turns[0]}),
            vec![],
        ))
    }
}

// Withhold either side if any sampled pose loses the edge. Round outwards.
fn bands(trials: &mut [Vec<Row>], pad: f64) -> Vec<Option<[Option<f64>; 4]>> {
    (0..trials[0].len())
        .map(|i| {
            let row = [0, 1, 2, 3].map(|k| {
                let sign = if k % 2 == 0 { -1. } else { 1. };
                let mut high = f64::NEG_INFINITY;
                for trial in trials.iter() {
                    high = high.max(sign * trial[i][k / 2]?);
                }
                Some(sign * ((high + pad) * 100.).ceil() / 100.)
            });
            for j in [0, 1] {
                if row[j * 2].is_none() {
                    trials[0][i][j] = None;
                }
            }
            row.iter().any(Option::is_some).then_some(row)
        })
        .collect()
}
