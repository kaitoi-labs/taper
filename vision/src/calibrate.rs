//! Host-independent measurements. The check set can veto a fit, never adjust it.
mod group;
use crate::{facts, size, Output};
use image::RgbaImage;
use photo_core::{
    mark::dark_mark,
    plane::{distance, Plane, Point},
    recover::{retry, Agreement},
    Result,
};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Role {
    Fit,
    Check,
    Probe,
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Landmark {
    id: String,
    role: Role,
    pixel: Option<Point>,
    xy_mm: Option<Point>,
    surface: Option<String>,
    dark_radius_px: Option<u32>,
    rim_radius_px: Option<u32>,
}
fn id_ok(s: &str) -> bool {
    !s.trim().is_empty() && s.trim() == s && s.len() <= 64 && !s.chars().any(char::is_control)
}
fn locate(
    frame: &RgbaImage,
    m: &Landmark,
    plane: &str,
    rough: bool,
) -> Result<(Point, Option<Agreement>)> {
    if m.surface.as_deref().is_some_and(|s| s != plane) {
        return Err("different_plane");
    }
    let p = m.pixel.ok_or("not_visible")?;
    if !p
        .into_iter()
        .zip([frame.width(), frame.height()])
        .all(|(a, b)| (0.0..b as f64).contains(&a))
    {
        return Err("outside_frame");
    }
    match m.dark_radius_px.or(m.rim_radius_px) {
        Some(r) => {
            let image = (size(frame), frame.as_raw().as_slice());
            match dark_mark(image, p, r) {
                // Uncalibrated dark probes have no independent check for a
                // displaced shadow. Only recover probes with a projected rim.
                Err("unresolved_landmark")
                    if rough && (m.role != Role::Probe || m.rim_radius_px.is_some()) =>
                {
                    let pair = retry(image, p, r, m.rim_radius_px.is_some())?;
                    Ok((pair.primary.pixel, Some(pair)))
                }
                other => other.map(|xy| (xy, None)),
            }
        }
        None => Ok((p, None)),
    }
}
fn validate(plane: &str, marks: &[Landmark], spans: &[[String; 2]]) -> Result<()> {
    if !id_ok(plane) || marks.len() > 64 || spans.len() > 64 {
        return Err("invalid_plane_plan");
    }
    for (i, m) in marks.iter().enumerate() {
        if !id_ok(&m.id) || marks[..i].iter().any(|q| q.id == m.id) {
            return Err("invalid_id");
        }
        if (m.role == Role::Probe) != m.xy_mm.is_none() {
            return Err("landmark_role");
        }
        if let Some(r) = m.rim_radius_px {
            if m.role != Role::Probe || m.dark_radius_px.is_some() || !(5..=64).contains(&r) {
                return Err("invalid_rim");
            }
        }
        if let Some(x) = m.xy_mm {
            if !x.iter().all(|a| a.is_finite() && a.abs() <= 1e8) {
                return Err("invalid_coordinate");
            }
            if marks[..i]
                .iter()
                .filter_map(|q| q.xy_mm)
                .any(|y| distance(x, y) < 1e-7)
            {
                return Err("duplicate_landmark");
            }
        }
    }
    for pair in spans {
        if pair[0] == pair[1]
            || !pair
                .iter()
                .all(|s| marks.iter().any(|m| m.id == *s && m.role == Role::Probe))
        {
            return Err("invalid_probe_pair");
        }
    }
    Ok(())
}

/// Independent positions belong to the evaluation pass. They never feed the solve.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Comparison {
    plane_id: String,
    source: String,
    tolerance_mm: f64,
    points: Vec<Expected>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    id: String,
    xy_mm: Point,
}

impl Comparison {
    fn validate(&self, plane: &str, marks: &[Landmark]) -> Result<()> {
        if self.plane_id != plane {
            return Err("different_reference_plane");
        }
        if !id_ok(&self.source)
            || !(0.0..=1e8).contains(&self.tolerance_mm)
            || self.tolerance_mm == 0.
            || self.points.is_empty()
            || self.points.len() > marks.len()
        {
            return Err("invalid_comparison");
        }
        for (i, p) in self.points.iter().enumerate() {
            if !marks.iter().any(|m| m.role == Role::Probe && m.id == p.id)
                || self.points[..i].iter().any(|q| q.id == p.id)
                || !p.xy_mm.iter().all(|q| q.is_finite() && q.abs() <= 1e8)
            {
                return Err("invalid_reference_point");
            }
        }
        Ok(())
    }

    fn compare(&self, plane: &Plane, find: impl Fn(&String) -> Result<(Point, f64)>) -> Value {
        let mut pass = true;
        let results: Vec<_> = self
            .points
            .iter()
            .map(|p| {
                let result = find(&p.id).and_then(|(xy, shift)| {
                    let projected = plane.project(p.xy_mm)?;
                    let delta = [xy[0] - p.xy_mm[0], xy[1] - p.xy_mm[1]];
                    let error = distance(xy, p.xy_mm);
                    let state = if error > self.tolerance_mm {
                        "different"
                    } else if shift > self.tolerance_mm {
                        "insufficient_resolution"
                    } else {
                        "within"
                    };
                    pass &= state == "within";
                    Ok(
                        json!({"id":p.id,"state":state,"delta_mm":delta,"distance_mm":error,
                          "expected_px":projected}),
                    )
                });
                result.unwrap_or_else(|reason| {
                    pass = false;
                    json!({"id":p.id,"state":"withheld","issue":reason})
                })
            })
            .collect();
        json!({"source":self.source,"tolerance_mm":self.tolerance_mm,"points":results,
               "status":if pass {"within"} else {"review"}})
    }
}

pub(super) fn run(
    frame: &RgbaImage,
    id: &str,
    marks: &[Landmark],
    verify: Option<&Comparison>,
    spans: &[[String; 2]],
    rough: bool,
    retry_group: &[String],
) -> Result<Output> {
    validate(id, marks, spans)?;
    if let Some(v) = verify {
        v.validate(id, marks)?;
    }
    let mut retries = vec![];
    let observed: Vec<_> = marks
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let (pixel, recovery) = locate(frame, m, id, rough)?;
            if let Some(pair) = recovery {
                retries.push((i, pair));
            }
            Ok(pixel)
        })
        .collect();
    let (mut report, plane) = register(frame, id, marks, &observed, &retries)?;
    let radius = group::validate(marks, retry_group, rough)?;
    let h = match plane {
        Some(h) => h,
        None => {
            let Some((updated, h)) = radius.and_then(|radius| {
                group::recover(frame, id, marks, &observed, &retries, retry_group, radius)
            }) else {
                return Ok(facts(report, vec![]));
            };
            report = updated;
            h
        }
    };
    let mut refined = observed.clone();
    let mut measurements = vec![];
    for (i, m) in marks.iter().enumerate() {
        if m.role == Role::Probe {
            let row = &mut report["landmarks"][i];
            let result = observed[i].and_then(|seed| {
                let Some(radius) = m.rim_radius_px else {
                    return h.measure(seed);
                };
                let image = (size(frame), frame.as_raw().as_slice());
                let r = if let Some((_, pair)) = retries.iter().find(|(index, _)| *index == i) {
                    pair.opening(image, &h)?
                } else {
                    photo_core::rim::locate(image, &h, seed, radius)?
                };
                row["rim"] = json!({"seed_px":seed,"fit_px":r.candidate,"radius_mm":r.fit_radius_mm,
                    "method":if r.center == seed {"seed_retained"} else {"rim"},
                    "support":r.support,"score":r.score,"seed_score":r.seed_score});
                row["pixel"] = json!(r.center);
                if refined
                    .iter()
                    .enumerate()
                    .any(|(j, q)| i != j && q.is_ok_and(|p| distance(p, r.center) < 1.))
                {
                    return Err("duplicate_observation");
                }
                refined[i] = Ok(r.center);
                h.measure(r.center)
            });
            if let Ok((x, k)) = result {
                row["xy_mm"] = json!(x);
                row["one_px_shift_mm"] = json!(k);
            } else {
                // A tentative seed is not a usable point when the rim disagrees.
                if row.get("retry").is_some() {
                    row["pixel"] = Value::Null;
                    row.as_object_mut().unwrap().remove("rim");
                }
                row["issue"] = json!(result.err())
            }
            measurements.push((&m.id, result));
        }
    }
    let find = |s: &String| {
        measurements
            .iter()
            .find(|m| m.0 == s)
            .ok_or("invalid_probe_pair")?
            .1
    };
    let lengths: Vec<_> = spans
        .iter()
        .map(|[a, b]| {
            let result = find(a).and_then(|(x, k)| find(b).map(|(y, l)| (distance(x, y), k + l)));
            json!({"ends":[a,b],"length_mm":result.ok().map(|v|v.0),
               "one_px_each_mm":result.ok().map(|v|v.1),"issue":result.err()})
        })
        .collect();
    report["spans"] = json!(lengths);
    if let Some(v) = verify {
        let check = v.compare(&h, find);
        if check["status"] == "review" {
            report["status"] = json!("review");
        }
        report["position_check"] = check;
    }
    Ok(facts(report, vec![]))
}

// Checks can reject a registration. Only fit points determine the mapping.
fn register(
    frame: &RgbaImage,
    id: &str,
    marks: &[Landmark],
    observed: &[Result<Point>],
    retries: &[(usize, Agreement)],
) -> Result<(Value, Option<Plane>)> {
    let mut points = vec![];
    let mut pairs = vec![];
    let mut check_count = 0;
    let mut problem = None;
    for (i, (m, &point)) in marks.iter().zip(observed).enumerate() {
        points.push(json!({"id":m.id,"pixel":point.ok(),"issue":point.err()}));
        if let Ok(p) = point {
            if observed[..i]
                .iter()
                .filter_map(|x| x.ok())
                .any(|q| distance(p, q) < 1.)
            {
                return Err("duplicate_observation");
            }
            if let Some(mm) = m.xy_mm {
                if m.role == Role::Fit {
                    pairs.push((mm, p))
                } else {
                    check_count += 1
                }
            }
        } else if m.role != Role::Probe {
            problem = Some("missing_landmark")
        }
    }
    for &(i, pair) in retries {
        points[i]["retry"] = json!({"radii_px":[pair.primary.radius,pair.witness.radius],
            "centers_px":[pair.primary.pixel,pair.witness.pixel]});
    }
    let mut report = json!({"version":1,"status":"withheld","plane_id":id,"depth_mm":null,
       "upright":frame.dimensions(),"landmarks":points,"spans":[]});
    let withhold = |mut data: Value, reason: &str| {
        data["reason"] = json!(reason);
        Ok((data, None))
    };
    if let Some(reason) = problem {
        return withhold(report, reason);
    }
    if check_count < 2 {
        return withhold(report, "insufficient_checks");
    }
    let h = match Plane::fit(&pairs) {
        Ok(h) => h,
        Err(e) => return withhold(report, e),
    };
    let mut errors = [vec![], vec![]];
    for (i, m) in marks.iter().enumerate() {
        if let Some(x) = m.xy_mm {
            let projection = match h.project(x) {
                Ok(p) => p,
                Err(e) => return withhold(report, e),
            };
            let observed = observed[i]?;
            let error = distance(projection, observed);
            errors[usize::from(m.role == Role::Check)].push(error);
            let row = &mut report["landmarks"][i];
            row["predicted_px"] = json!(projection);
            row["residual_px"] = json!(error);
        }
    }
    let mut pass = true;
    for (name, v) in ["fit", "check"].into_iter().zip(errors) {
        let (stats, ok) = residuals(v.into_iter(), 2.);
        report[name] = stats;
        pass &= ok;
    }
    if !pass {
        return withhold(report, "registration_residual");
    }
    report["status"] = json!("accepted");
    report["mapping"] = json!({"center_mm":h.origin_mm,"center_px":h.origin_px,
                        "scale_mm":h.scale_mm,"scale_px":h.scale_px,"h":h.map});
    Ok((report, Some(h)))
}

/// Apply the same RMS and single-point limit to each independent set.
pub(super) fn residuals(
    errors: impl ExactSizeIterator<Item = f64>,
    tolerance: f64,
) -> (Value, bool) {
    let n = errors.len();
    if n == 0 {
        return (Value::Null, false);
    }
    let mut sum = 0.;
    let mut max = 0.0_f64;
    for e in errors {
        sum += e * e;
        max = max.max(e);
    }
    let rms = (sum / n as f64).sqrt();
    (
        json!({"n":n,"rms_px":rms,"max_px":max}),
        rms <= tolerance && max <= 1.5 * tolerance,
    )
}
