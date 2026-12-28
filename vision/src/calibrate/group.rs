//! Optional size retry for explicitly grouped, equal-size calibration marks.
//! A measured point or an expected probe position cannot choose the radius.
use super::{locate, register, Agreement, Landmark, Plane, Point, Result, Role};
use image::RgbaImage;
use photo_core::plane::distance;
use serde_json::{json, Value};

pub(super) fn validate(marks: &[Landmark], group: &[String], rough: bool) -> Result<Option<u32>> {
    if group.is_empty() {
        return Ok(None);
    }
    if !rough || group.len() < 2 || group.len() > marks.len() {
        return Err("invalid_retry_group");
    }
    let mut shared = None;
    for (i, id) in group.iter().enumerate() {
        let radius = marks
            .iter()
            .find(|m| m.id == *id && m.role != Role::Probe)
            .and_then(|m| m.dark_radius_px)
            .filter(|r| (3..=64).contains(r))
            .ok_or("invalid_retry_group")?;
        if group[..i].contains(id) || shared.is_some_and(|r| r != radius) {
            return Err("invalid_retry_group");
        }
        shared = Some(radius);
    }
    Ok(shared)
}

pub(super) fn recover(
    frame: &RgbaImage,
    id: &str,
    marks: &[Landmark],
    observed: &[Result<Point>],
    retries: &[(usize, Agreement)],
    group: &[String],
    radius: u32,
) -> Option<(Value, Plane)> {
    let mut missing = vec![];
    for (i, m) in marks.iter().enumerate() {
        if m.role != Role::Probe && observed[i].is_err() {
            if !group.contains(&m.id)
                || !matches!(
                    observed[i],
                    Err("unresolved_landmark" | "unstable_landmark")
                )
            {
                return None;
            }
            missing.push(i);
        }
    }
    if missing.is_empty() {
        return None;
    }
    // Reuse the decoded image and retain every successful observation. Both
    // neighboring sizes must pass the original fit and held-out checks.
    let attempt = |r: u32| {
        if !(3..=64).contains(&r) || r.abs_diff(radius) > radius / 3 {
            return None;
        }
        let mut points = observed.to_vec();
        let mut trace = retries.to_vec();
        for &i in &missing {
            let mark = Landmark {
                dark_radius_px: Some(r),
                ..marks[i].clone()
            };
            let (p, pair) = locate(frame, &mark, id, true).ok()?;
            points[i] = Ok(p);
            if let Some(pair) = pair {
                trace.push((i, pair));
            }
        }
        let (report, plane) = register(frame, id, marks, &points, &trace).ok()?;
        Some((points, report, plane?))
    };
    let mut selected = None;
    let step = (radius / 10).max(1) as i32;
    for delta in [-step, step] {
        let first = radius.saturating_add_signed(delta);
        let second = first.saturating_add_signed(delta);
        let Some((a, mut report, h)) = attempt(first) else {
            continue;
        };
        let Some((b, _, _)) = attempt(second) else {
            continue;
        };
        let mut movement: f64 = 0.;
        for &i in &missing {
            movement = movement.max(distance(a[i].ok()?, b[i].ok()?));
        }
        if movement > 1. {
            continue;
        }
        if selected.is_some() {
            return None;
        } // Ambiguous direction.
        let ids: Vec<_> = missing.iter().map(|&i| &marks[i].id).collect();
        report["group_retry"] =
            json!({"ids":ids,"radii_px":[first,second],"max_shift_px":movement});
        selected = Some((report, h));
    }
    selected
}
