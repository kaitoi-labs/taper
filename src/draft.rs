//! Keep a draft going when a rounding or bend is too large for its part.
//! Only a build that already failed is changed. Every change is reported,
//! and STEP refuses the result, so a final model keeps its authored sizes.
use crate::{
    design::*,
    eval::{self, Layout, Scene},
    sweep::rail::{ease, Path},
    turn::Blank,
    Result,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    sync::Arc,
};

/// Corner radii give way while the script is read, before any solid exists.
#[derive(Default)]
pub(crate) struct Slack {
    pub line: Cell<usize>,
    pub notes: RefCell<Vec<String>>,
}
impl Slack {
    /// The two sides of a rounded rectangle must keep some straight edge.
    pub fn corner(&self, [w, h]: [Length; 2], r: &mut Length) {
        let most = w.min(h).nm() / 2 - 500;
        if r.nm() <= most || most < 2000 {
            return;
        }
        let Ok(limit) = Length::nanometres(most) else {
            return;
        };
        let used = short_of(limit);
        let note = format!(
            "line {}: {}",
            self.line.get(),
            too_large("corner radius", *r, used, limit)
        );
        let mut notes = self.notes.borrow_mut();
        if !notes.contains(&note) {
            notes.push(note);
        }
        *r = used;
    }
}

fn label(l: Length) -> String {
    if l.nm().abs() < 1_000_000 {
        format!("{}um", l.nm() as f64 / 1000.)
    } else {
        format!("{}mm", l.mm())
    }
}
fn too_large(name: &str, authored: Length, used: Length, limit: Length) -> String {
    format!(
        "{name} {} is too large. This draft uses {}, the limit is {}",
        label(authored),
        label(used),
        label(limit)
    )
}
// At the limit itself an edge is about to vanish. Leave some of it.
fn short_of(limit: Length) -> Length {
    let um = limit.nm() * 95 / 100 / 1000;
    let um = if um >= 100 { um / 10 * 10 } else { um };
    Length::nanometres(um.max(1) * 1000).unwrap_or(limit)
}

/// The same evaluator, repeated after giving way where a solid failed.
pub(crate) fn evaluate(design: &mut Design, notes: &mut Vec<String>) -> Result<Scene> {
    loop {
        let error = match eval::evaluate(design) {
            Ok(scene) => return Ok(scene),
            Err(error) => error,
        };
        let failed = |f: &Feature| {
            let head = format!("line {} (", f.line);
            error.lines().any(|l| l.starts_with(&head))
        };
        let rows = eval::layouts(design);
        let before = notes.len();
        for f in design.features.iter_mut().filter(|f| failed(f)) {
            let head = format!("line {} ({})", f.line, f.name);
            match &mut f.op {
                Operation::Part(part) => {
                    if let Some(note) = settle(part, &rows) {
                        notes.push(format!("{head}: {note}"));
                    }
                }
                Operation::Instances(batch) => {
                    let component = Arc::make_mut(&mut batch.template);
                    for (member, part) in &mut component.members {
                        if let Some(note) = settle(part, &rows) {
                            notes.push(format!("{head}: {member}: {note}"));
                        }
                    }
                }
                _ => {}
            }
        }
        if notes.len() == before {
            return Err(error);
        }
    }
}

fn settle(part: &mut Part, rows: &BTreeMap<String, Layout>) -> Option<String> {
    let works = |p: &Part| eval::builds(p, rows);
    if works(part) {
        return None;
    }
    open_bend(part, &works).or_else(|| reduce(part, &works))
}

// A gentler bend keeps the thickness and both ends of a wire.
fn open_bend(part: &mut Part, works: &impl Fn(&Part) -> bool) -> Option<String> {
    let Profile::Tube {
        diameter,
        path: Path::Cubic(points),
    } = &part.profile
    else {
        return None;
    };
    let at = |t: f64| -> Option<Part> {
        let mut p = part.clone();
        p.profile = Profile::Tube {
            diameter: *diameter,
            path: Path::Cubic(ease(points, t).ok()?),
        };
        works(&p).then_some(p)
    };
    let mut best = at(1.)?;
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..10 {
        let t = (lo + hi) / 2.;
        if let Some(p) = at(t) {
            (hi, best) = (t, p);
        } else {
            lo = t;
        }
    }
    if let Some(p) = at((hi * 1.05).min(1.)) {
        best = p;
    }
    let Profile::Tube {
        path: Path::Cubic(eased),
        ..
    } = &best.profile
    else {
        return None;
    };
    let moved = crate::sweep::rail::departure(points, eased);
    let list = eased
        .iter()
        .map(|p| format!("({})", p.map(|v| format!("{}mm", v.mm())).join(",")))
        .collect::<Vec<_>>()
        .join(",");
    let note = format!(
        "the bend is too tight for a {} wire. This draft opens it, moving the path by up to {moved:.2}mm. To keep that use rail({},{list})",
        label(*diameter),
        label(*diameter)
    );
    *part = best;
    Some(note)
}

/// A size a draft may reduce, and the least share of it to keep.
type Size<'a> = (String, &'a mut Length, f64);
fn edges(stock: &mut Blank) -> Vec<Size<'_>> {
    match stock {
        Blank::Rounded { radius, .. } | Blank::RoundedPolygon { radius, .. } => {
            vec![("round".into(), radius, 0.)]
        }
        Blank::Filleted { radii, .. } => radii
            .iter_mut()
            .map(|(edge, r)| (format!("fillet {edge}"), r, 0.))
            .collect(),
        Blank::Box { bevel, .. } => vec![("bevel".into(), bevel, 0.)],
        Blank::Polygon { .. } => vec![],
    }
}
fn sizes(profile: &mut Profile) -> Vec<Size<'_>> {
    let mut found = match profile {
        Profile::Extrude { stock, .. } | Profile::Panel { stock, .. } => edges(stock),
        Profile::Rolled { radius, .. } => vec![("roll".into(), radius, 0.)],
        Profile::Revolve(r) => vec![("round".into(), &mut r.round, 0.)],
        Profile::Plate { bevel, .. } => vec![("bevel".into(), bevel, 0.)],
        Profile::Loft { rim: Some(rim), .. } => vec![("rim".into(), rim, 0.)],
        Profile::Sections {
            cut: Some(RailCut::Pocket { fillet, .. } | RailCut::Pockets { fillet, .. }),
            ..
        } => vec![("pocket fillet".into(), fillet, 0.)],
        // Last resort for a path that is already as gentle as its points allow.
        // Much thinner than authored it would no longer show the design.
        Profile::Tube { diameter, .. } => vec![("wire diameter".into(), diameter, 0.5)],
        Profile::Chamfered { cutter, width, .. } => vec![(format!("{cutter} chamfer"), width, 0.)],
        Profile::Filleted { cutter, radius, .. } => vec![(format!("{cutter} fillet"), radius, 0.)],
        Profile::Compose(steps) => steps
            .iter_mut()
            .flat_map(|(_, solid)| {
                let name = solid.name.clone();
                sizes(&mut solid.profile)
                    .into_iter()
                    .map(move |(size, l, least)| (format!("{name} {size}"), l, least))
            })
            .collect(),
        _ => vec![],
    };
    found.retain(|(_, l, _)| l.nm() > 1000);
    found
}

// Try each size on its own before touching several. The search needs only
// that a smaller size is no harder to build, and keeps what it has tried.
fn reduce(part: &mut Part, works: &impl Fn(&Part) -> bool) -> Option<String> {
    let mut source = part.clone();
    let authored: Vec<_> = sizes(&mut source.profile)
        .into_iter()
        .map(|(name, l, least)| (name, *l, least))
        .collect();
    let n = authored.len();
    let mut picks: Vec<Vec<usize>> = (0..n).map(|i| vec![i]).collect();
    if n > 1 {
        picks.push((0..n).collect());
    }
    for pick in picks {
        let scaled = |i: usize, share: f64| {
            let (_, size, least) = &authored[i];
            let um = |share: f64| size.nm() as f64 / 1000. * share;
            let um = um(share).floor().max(um(*least).ceil()).max(1.);
            Length::nanometres(um as i64 * 1000).unwrap_or(*size)
        };
        let with = |size: &dyn Fn(usize) -> Length| {
            let mut p = part.clone();
            let mut all = sizes(&mut p.profile);
            for &i in &pick {
                *all[i].1 = size(i);
            }
            drop(all);
            works(&p).then_some(p)
        };
        if with(&|i| scaled(i, 0.)).is_none() {
            continue;
        }
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..14 {
            let share = (lo + hi) / 2.;
            if with(&|i| scaled(i, share)).is_some() {
                lo = share;
            } else {
                hi = share;
            }
        }
        let limit = |i| scaled(i, lo);
        let below = |i| short_of(limit(i)).max(scaled(i, 0.));
        let (used, built): (&dyn Fn(usize) -> Length, _) = match with(&below) {
            Some(p) => (&below, p),
            None => (&limit, with(&limit)?),
        };
        let note = pick
            .iter()
            .map(|&i| too_large(&authored[i].0, authored[i].1, used(i), limit(i)))
            .collect::<Vec<_>>()
            .join(". ");
        *part = built;
        return Some(note);
    }
    None
}
