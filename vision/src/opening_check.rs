//! Per-opening evidence for a saved and a proposed revision in one camera.
use super::{size, Region};
use image::RgbaImage;
use photo_core::{opening, Result};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Check {
    seed_px: [u32; 2],
    tolerance_px: f64,
}

impl Check {
    pub(super) fn compare(
        &self,
        region: &Region,
        frames: &[RgbaImage],
        threshold: Option<u8>,
    ) -> Result<Value> {
        let threshold = threshold.ok_or("opening_threshold_required")?;
        let photo = size(&frames[0]);
        let model = size(&frames[1]);
        let tol = self.tolerance_px;
        if threshold == 0 || tol <= 0. || tol > f64::from(photo.0.min(photo.1)) {
            return Err("invalid_opening_check");
        }
        let Some(sample) = opening::compare(
            photo,
            model,
            [frames[0].as_raw(), frames[1].as_raw(), frames[2].as_raw()],
            region.rect,
            self.seed_px,
            threshold,
        )?
        else {
            return Ok(json!({"status":"withheld","reason":"unclear_opening"}));
        };
        if 2. * tol * (model.0 as f64) < photo.0 as f64
            || 2. * tol * (model.1 as f64) < photo.1 as f64
        {
            return Ok(json!({"status":"withheld","reason":"insufficient_resolution"}));
        }
        let [reference, saved, candidate] = sample.bounds;
        let mut losses = Vec::new();
        for (i, side) in ["left", "top", "right", "bottom"].iter().enumerate() {
            let before = saved[i].abs_diff(reference[i]);
            let after = candidate[i].abs_diff(reference[i]);
            if f64::from(after) > f64::from(before) + tol {
                losses.push(side);
            }
        }
        let area_loss = f64::from(sample.lost) > tol * f64::from(sample.perimeter);
        let review = !losses.is_empty() || area_loss;
        Ok(json!({
            "status": if review {"review"} else {"no_loss_detected"},
            "regressed_edges":losses, "area_loss":area_loss,
            "lost_px":sample.lost,"gained_px":sample.gained,
            "perimeter_px":sample.perimeter,
            "bounds_px":sample.bounds,"mask_counts":sample.overlap
        }))
    }
}
