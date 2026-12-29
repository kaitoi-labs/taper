//! Optional held-out landmark check for a single comparison region.
use super::{size, Region};
use image::RgbaImage;
use photo_core::{
    edges,
    plane::{distance, Point},
    Result, Size,
};
use serde::Deserialize;
use serde_json::{json, Value};

// Photo, saved render, candidate render, all in the upright photo's pixel grid.
type Control = [Point; 3];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Check {
    tolerance_px: f64,
    near: Vec<Control>,
    far: Vec<Control>,
    rows_px: Vec<(u32, f64, f64)>,
}

impl Check {
    pub(super) fn compare(&self, region: &Region, frames: &[RgbaImage]) -> Result<Value> {
        let reference = size(&frames[0]);
        let [x0, y0, x1, y1] = reference.crop(region.rect)?;
        if self.tolerance_px <= 0.
            || self.tolerance_px > f64::from(reference.0.min(reference.1))
            || self.near.len() + self.far.len() > 64
            || !(1..=64).contains(&self.rows_px.len())
        {
            return Err("invalid_edge_check");
        }
        for (i, &(y, l, r)) in self.rows_px.iter().enumerate() {
            if !(y0..y1).contains(&y)
                || !((x0 as f64) < l && l < r && r < (x1 - 1) as f64)
                || self.rows_px[..i].iter().any(|old| old.0 == y)
            {
                return Err("invalid_edge_row");
            }
        }
        let controls = || self.near.iter().chain(&self.far);
        for (i, points) in controls().enumerate() {
            if points.iter().any(|&[x, y]| {
                !(0.0..reference.0 as f64).contains(&x) || !(0.0..reference.1 as f64).contains(&y)
            }) || controls().take(i).any(|q| q[0] == points[0])
            {
                return Err("invalid_edge_control");
            }
        }
        Ok(json!({
            "saved":self.measure(reference, region, &frames[1], 1)?,
            "candidate":self.measure(reference, region, &frames[2], 2)?
        }))
    }

    fn measure(
        &self,
        reference: Size,
        region: &Region,
        frame: &RgbaImage,
        col: usize,
    ) -> Result<Value> {
        let dims = size(frame);
        let bounds = dims.crop(region.rect)?;
        let tolerance = self.tolerance_px;
        let stats = |group: &[Control]| {
            super::calibrate::residuals(group.iter().map(|p| distance(p[0], p[col])), tolerance)
        };
        let (near, near_ok) = stats(&self.near);
        let (far, far_ok) = stats(&self.far);
        let spread = |group: &[Control]| {
            group.iter().enumerate().any(|(i, p)| {
                group[..i]
                    .iter()
                    .any(|q| distance(q[0], p[0]) > 2. * tolerance)
            })
        };
        let mut rows = Vec::with_capacity(self.rows_px.len());
        let mut pattern = None;
        let mut missing = false;
        let mut sampled = Vec::with_capacity(self.rows_px.len());
        for &row in &self.rows_px {
            let Some(e) = edges::residual(reference, (dims, frame.as_raw()), bounds, row)? else {
                missing = true;
                rows.push(json!({"y":row.0,"issue":"unclear_outline"}));
                continue;
            };
            sampled.push(e.row);
            let kind = e.pattern(tolerance);
            pattern = Some(match pattern {
                Some(prev) if prev != kind => "mixed",
                _ => kind,
            });
            rows.push(json!({"y":row.0,"left_px":e.left,"right_px":e.right,
                "center_shift_px":e.center_shift(),"half_width_error_px":e.half_width_error()}));
        }
        // A mismatch can be pose, projection, a bad click or an incorrect control.
        // Keep the raw evidence, but never advise a width change in those cases.
        sampled.sort_unstable();
        sampled.dedup();
        let (status, reason) = if !spread(&self.near) || !spread(&self.far) {
            ("withheld", "insufficient_controls")
        } else if !near_ok || !far_ok {
            ("review", "check_alignment")
        } else if 2. * tolerance * (dims.0 as f64) < reference.0 as f64 {
            ("withheld", "insufficient_resolution")
        } else if missing || sampled.len() < 3 {
            ("withheld", "insufficient_outline")
        } else {
            ("measured", pattern.unwrap_or("mixed"))
        };
        Ok(json!({"status":status,"reason":reason,"near":near,"far":far,"rows":rows}))
    }
}
