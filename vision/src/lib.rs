//! Bounded local inspection. Hosts own the file paths and pass bytes, never callbacks.
#![deny(unsafe_code)]
mod board;
mod calibrate;
mod edge_check;
mod opening_check;
mod profile;
#[cfg(target_arch = "wasm32")]
mod wasm;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage};
use photo_core::{Result, Size};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{collections::HashSet, io::Cursor};

pub const PLAN_LIMIT: usize = 16 * 1024;
pub const IMAGE_LIMIT: usize = 12 * 1024 * 1024;
const TOTAL_PIXELS: u64 = 24_000_000;
pub struct Output {
    pub facts: Vec<u8>,
    pub image: Vec<u8>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Anchor {
    points_px: [[f64; 2]; 2],
    length_mm: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Region {
    id: String,
    rect: [f64; 4],
    edge_check: Option<edge_check::Check>,
    opening_check: Option<opening_check::Check>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Profile(profile::Plan),
    Track {
        version: u8,
        points_px: Option<Vec<[i32; 2]>>,
    },
    Plane {
        version: u8,
        plane_id: String,
        #[serde(default)]
        rough: bool,
        #[serde(default)]
        retry_group: Vec<String>,
        landmarks: Vec<calibrate::Landmark>,
        verify: Option<calibrate::Comparison>,
        #[serde(default)]
        spans: Vec<[String; 2]>,
    },
    Inspect {
        version: u8,
        anchor: Option<Anchor>,
    },
    Compare {
        version: u8,
        alignment: Option<String>,
        regions: Vec<Region>,
        #[serde(default)]
        sheet: bool,
        threshold: Option<u8>,
    },
}
fn decode(bytes: &[u8], remaining: &mut u64) -> Result<RgbaImage> {
    if bytes.len() > IMAGE_LIMIT {
        return Err("encoded_size_limit");
    }
    let format = match image::guess_format(bytes) {
        Ok(f @ (ImageFormat::Png | ImageFormat::Jpeg)) => f,
        _ => return Err("unsupported_format"),
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_height = Some(8192);
    limits.max_image_width = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .map_err(|_| "invalid_header_or_dimensions")?;
    let (w, h) = decoder.dimensions();
    let pixels = Size(w, h).pixels()?;
    *remaining = remaining.checked_sub(pixels).ok_or("pixel_budget")?;
    if decoder.total_bytes() > 64 * 1024 * 1024 {
        return Err("pixel_budget");
    }
    let orientation = decoder.orientation().map_err(|_| "invalid_orientation")?;
    let mut im = DynamicImage::from_decoder(decoder).map_err(|_| "decode_failed")?;
    im.apply_orientation(orientation);
    Ok(im.into_rgba8())
}
fn size(i: &RgbaImage) -> Size {
    Size(i.width(), i.height())
}
fn facts(v: Value, image: Vec<u8>) -> Output {
    Output {
        facts: v.to_string().into_bytes(),
        image,
    }
}
fn validate(regions: &[Region]) -> Result<()> {
    let mut unique = HashSet::new();
    if !(1..=8).contains(&regions.len()) {
        return Err("region_count");
    }
    for reg in regions {
        if reg.id.trim().is_empty()
            || reg.id.len() > 64
            || reg.id.chars().any(char::is_control)
            || !unique.insert(&reg.id)
        {
            return Err("invalid_region_id");
        }
    }
    Ok(())
}
pub fn run(request: &[u8], inputs: &[Vec<u8>]) -> Result<Output> {
    if request.len() > PLAN_LIMIT {
        return Err("plan_limit");
    }
    let job = serde_json::from_slice(request).map_err(|_| "invalid_request")?;
    let mut budget = TOTAL_PIXELS;
    match job {
        Request::Track {
            version: 1,
            points_px,
        } => {
            if inputs.len() != 2 {
                return Err("expected_two_frames");
            }
            let mut gray = |buf: &[u8]| -> Result<_> {
                let mut im = decode(buf, &mut budget)?;
                for p in im.pixels_mut().filter(|p| p[3] == 0) {
                    p.0 = [0; 4]
                }
                Ok(image::imageops::grayscale(&im))
            };
            let a = gray(&inputs[0])?;
            let b = gray(&inputs[1])?;
            if a.dimensions() != b.dimensions() {
                return Err("different_dimensions");
            }
            let t = photo_core::track::track(
                Size(a.width(), a.height()),
                &a,
                &b,
                points_px.as_deref(),
            )?;
            Ok(facts(
                json!({"version":1,"op":"track","upright":a.dimensions(),"coordinates":"px",
                "attempted":t.attempted, "pairs":t.pairs,"depth":null,"scale_mm_per_px":null}),
                vec![],
            ))
        }
        Request::Plane {
            version: 1,
            plane_id,
            rough,
            retry_group,
            landmarks,
            verify,
            spans,
        } => {
            if inputs.len() != 1 {
                return Err("expected_one_frame");
            }
            calibrate::run(
                &decode(&inputs[0], &mut budget)?,
                &plane_id,
                &landmarks,
                verify.as_ref(),
                &spans,
                rough,
                &retry_group,
            )
        }
        Request::Profile(plan) => {
            if inputs.len() != 1 {
                return Err("expected_one_frame");
            }
            plan.measure(&decode(&inputs[0], &mut budget)?)
        }
        Request::Inspect { version: 1, anchor } => {
            if inputs.len() != 1 {
                return Err("expected_one_frame");
            }
            let frame = decode(&inputs[0], &mut budget)?;
            let mut info = json!({"version":1,"upright":frame.dimensions(),"coordinates":"px","scale_mm_per_px":null,"depth":null});
            if let Some(a) = anchor {
                info["scale_mm_per_px"] = json!(size(&frame).scale(a.points_px, a.length_mm)?);
                info["scale_scope"] = json!("reference_segment_only");
            }
            Ok(facts(info, vec![]))
        }
        Request::Compare {
            version: 1,
            alignment,
            regions,
            sheet,
            threshold,
        } => {
            if inputs.len() != 3 {
                return Err("expected_three_frames");
            }
            if alignment.as_deref() != Some("supplied") {
                return Err("alignment_required");
            }
            validate(&regions)?;
            if threshold.is_none() && regions.iter().any(|r| r.opening_check.is_some()) {
                return Err("opening_threshold_required");
            }
            let im: Vec<_> = inputs
                .iter()
                .map(|v| decode(v, &mut budget))
                .collect::<Result<_>>()?;
            let reference = size(&im[0]);
            let edges = regions.iter().any(|r| r.edge_check.is_some());
            for frame in &im[1..] {
                reference.same_view(size(frame))?;
                if (edges || threshold.is_some()) && !frame.pixels().any(|p| p[3] < 128) {
                    return Err("transparent_background_required");
                }
            }
            if threshold.is_some() && im[1].dimensions() != im[2].dimensions() {
                return Err("model_grid_mismatch");
            }
            let mut summary = vec![];
            let mut board = sheet.then(|| board::Board::new(regions.len()));
            for (n, reg) in regions.iter().enumerate() {
                let mut bounds = vec![];
                let mut cells = vec![];
                let mut scores = vec![];
                if let Some(b) = &mut board {
                    b.row(n, &reg.id)
                }
                for (col, frame) in im.iter().enumerate() {
                    let dims = size(frame);
                    let xy = dims.crop(reg.rect)?;
                    bounds.push(xy);
                    if let Some(b) = &mut board {
                        cells.push(b.place(n, col, frame, xy)?)
                    }
                    if let Some(limit) = threshold.filter(|_| col != 0) {
                        let score = photo_core::overlap(
                            (reference, im[0].as_raw()),
                            (dims, frame.as_raw()),
                            limit,
                            reg.rect,
                        )?;
                        scores.push(score.map(|s| json!([s.intersection, s.union])));
                    }
                }
                let mut row =
                    json!({"id":reg.id,"boxes_px":bounds,"cells_px":cells,"mask_counts":scores});
                if let Some(check) = &reg.edge_check {
                    row["edge_check"] = check.compare(reg, &im)?;
                }
                if let Some(check) = &reg.opening_check {
                    row["opening_check"] = check.compare(reg, &im, threshold)?;
                }
                summary.push(row);
            }
            let out = if let Some(b) = board {
                b.encode()?
            } else {
                vec![]
            };
            Ok(facts(
                json!({"version":1,"alignment":"supplied","depth":null,"scale_mm_per_px":null,
                    "upright":im.iter().map(|i|i.dimensions()).collect::<Vec<_>>(),"threshold":threshold,
                    "regions":summary}),
                out,
            ))
        }
        _ => Err("unsupported_version"),
    }
}
