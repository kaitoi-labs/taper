//! The block language is a front end. Field signatures drive discovery and decoding.
/// Maximum UTF-8 bytes per design, including comments and whitespace.
pub const MAX_SOURCE_BYTES: usize = 1 << 20;

mod fields;
mod finish;
use fields::decode;
mod assembly;
mod brief;
mod composition;
pub use brief::brief;
mod dimension;
pub use dimension::{check_guide, checks, seat_checks};
mod edit;
pub use edit::apply as edited;
#[cfg(feature = "mechanism")]
pub(crate) use edit::{reveal, Statement};
mod survey;
pub(crate) use survey::explain;
use survey::Reader;
mod material;
mod math;
mod motion;
mod operations;
use crate::draft::Slack;
use crate::{design::*, Result};
use operations::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};
pub type Overrides = BTreeMap<String, String>;
mod lettering;
mod profiles;
#[derive(Default)]
struct Vars {
    functions: BTreeMap<String, math::Function>,
    layouts: BTreeMap<String, assembly::Layout>,
    angles: BTreeMap<String, i32>,
    lengths: BTreeMap<String, Length>,
    profiles: BTreeMap<String, Vec<Length>>,
    families: BTreeMap<String, std::sync::Arc<profiles::Family>>,
    slack: Option<Rc<Slack>>,
}

#[derive(Clone, Copy)]
enum KindUnit {
    Length,
    Rotation,
}
#[derive(Clone, Copy)]
enum Kind {
    Dim,
    Named(&'static str),
    NamedAngle(&'static str),
    Optional(&'static str, &'static str, KindUnit),
    Points,
    Space,
    Trace,
    Extrusion,
    Count,
    Id,
    Pin,
    EdgeName,
    Keys,
    Paths,
    Members,
    Rgb,
    Angle,
    Flag,
    SheetFair,
}
use Kind::*;
impl Kind {
    fn description(&self) -> &'static str {
        match self {
            Count => "count",
            Angle => "degrees",
            Flag => "yes|no",
            SheetFair => "yes|no|fit",
            Dim => "length",
            Named(n) | NamedAngle(n) | Optional(n, ..) => n,
            Points => "(length,length)...",
            Space => "(x,y,z),...",
            Trace => "(angle,z),...",
            Extrusion => "low high (x,y)...",
            Id => "name",
            Pin => "part|instances.member",
            EdgeName => "corner|tool.corner",
            Keys => "name...",
            Paths => "path...",
            Members => "path path[:blend]...",
            Rgb => "rgb",
        }
    }
    fn label(self) -> Option<&'static str> {
        match self {
            Named(n) | NamedAngle(n) | Optional(n, ..) => Some(n),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Field {
    name: &'static str,
    kinds: &'static [Kind],
    optional: bool,
    help: &'static str,
}
const fn field(
    name: &'static str,
    kinds: &'static [Kind],
    optional: bool,
    help: &'static str,
) -> Field {
    Field {
        name,
        kinds,
        optional,
        help,
    }
}
struct Spec {
    name: &'static str,
    fields: &'static [Field],
    constructor: Option<(&'static str, &'static [&'static str])>,
    lower: fn(&Args) -> Operation,
}
/// Highest supported script level. Unmarked designs keep their original syntax.
pub const LANGUAGE_VERSION: u32 = 1;

fn language_guide() -> String {
    format!("Optional language {LANGUAGE_VERSION} on its own line immediately after design declares the minimum script level. This engine supports through level {LANGUAGE_VERSION}.\n")
}

pub fn spec() -> String {
    let mut out =
        String::from("design <name>\nlength|param <name> = <length expression>\nlengths in mm or um, parentheses, + - and integer * /\n");
    out.push_str(&language_guide());
    out.push_str(math::GUIDE);
    out.push_str(profiles::GUIDE);
    out.push_str(finish::GUIDE);
    out.push_str(lettering::GUIDE);
    out.push_str(&dimension::guide());
    out.push_str(assembly::SYNTAX);
    out.push_str(&assembly::layout_guide());
    out.push_str(&composition::guide());
    out.push_str(assembly::OVERRIDE);
    out.push_str(motion::GUIDE);
    out.push('\n');
    for f in PRISM_STAGES {
        if !matches!(f.kinds, [Extrusion]) {
            let args = f
                .kinds
                .iter()
                .copied()
                .filter_map(Kind::label)
                .collect::<Vec<_>>()
                .join(",");
            if f.name == WEB.name {
                out.push_str(&format!("|> key = {}({args}) {}\n", f.name, f.help));
                continue;
            }
            out.push_str(&format!("|> key = {}({args}) to {} a vertical cylinder from low to high at (x,y). Use the full diameter. Combine with polygon tools.\n",f.name,f.help));
            continue;
        }
        out.push_str(&format!("|> key = {}(low,high,(x,y),...) to {} a vertical prism on box, extrude, or plain turned stock. Use two opposite XY corners for a rectangle or 3 to {} vertices for a simple polygon. Inside corners are allowed. Avoid crossings, repeated points and collinear edges. Up to {} tools with {} total polygon corners. Joins precede cuts. Keep crossings off sloping walls.\n",f.name,f.help,crate::turn::prism::MAX_CORNERS,crate::turn::prism::MAX_TOOLS,crate::turn::prism::TOOL_CORNERS));
    }
    out.push_str(&format!("Hollow cylinders and boxes accept named +X wall stages, up to {}. Use |> name = {}(x,z,rx,rz,diameter), |> lug = {}(x,z,width,thickness), |> lug.pin = {}(diameter,z) through the pad, or |> vent = {}(diameter,z) directly through the wall. Centered operations require separate openings.\n", crate::turn::wall::MAX_FEATURES, JOIN.name,PAD.name,CUT.name,CUT.name));
    out.push_str(&format!(
        "radial patterns use 1 to {} outward axes. A single cut requires a wider inner bore. Join first, drill through, then slot the rim. Cut accepts up to {} rows. Offset and tilt default to zero.\n",
        crate::turn::radial::MAX_ARMS,crate::turn::radial::MAX_CUTS
    ));
    for op in OPS {
        if let Some((name, fields)) = op.constructor {
            if fields
                .iter()
                .any(|key| matches!(op.field(key).unwrap().kinds, [Space] | [Trace] | [Count]))
            {
                let params = fields
                    .iter()
                    .map(|key| brief::arguments(op.field(key).unwrap()))
                    .collect::<Vec<_>>()
                    .join(",");
                let description = match name {
                    "rib" | "groove" => op.field("trace").unwrap().help,
                    "sheet" => op.field("rows").unwrap().help,
                    "route" | "loft" => op.field(fields[0]).unwrap().help,
                    _ => "sweeps a circular section perpendicular to the path",
                };
                out.push_str(&format!("\n{name}({params}) {description}\n"));
            } else if matches!(op.field(fields[0]).unwrap().kinds, [Extrusion]) {
                out.push_str(&format!(
                    "\n{name}(low,high,(x,y),...) uses {}\n",
                    EXTRUDE.help
                ));
            } else if matches!(op.field(fields[0]).unwrap().kinds, [Points]) {
                out.push_str(&format!("\n{name}((r,z),...) {}\n", profile_guide()));
            } else {
                let count: usize = fields
                    .iter()
                    .map(|key| op.field(key).unwrap().kinds.len())
                    .sum();
                out.push_str(&format!(
                    "\n{name}({count} lengths) uses {} in order, then |> stages for the other fields\n",
                    fields.join(", ")
                ));
            }
        }
        out.push_str(&format!("\n{} <name> {{\n", op.name));
        for f in op.fields {
            let sig = f
                .kinds
                .iter()
                .map(Kind::description)
                .collect::<Vec<_>>()
                .join(" ");
            out.push_str(&format!(
                "  {} {}  // {}{}\n",
                f.name,
                sig,
                if f.optional { "optional, " } else { "" },
                f.help
            ));
        }
        out.push_str("}\n");
    }
    out
}
#[derive(Default, Clone)]
struct Value {
    dims: Vec<Length>,
    rings: Vec<Vec<[Length; 2]>>,
    rows: Vec<Vec<[Length; 3]>>,
    ids: Vec<String>,
    member_blends: BTreeMap<String, Length>,
    angles: Vec<i16>,
    turns: Vec<i32>,
    rotation: [i32; 3],
    counts: [u8; 5],
    windows: Vec<[u8; 5]>,
    increments: bool,
    flag: bool,
    fit: bool,
    color: Color,
}
impl Value {
    fn array<const N: usize>(&self) -> [Length; N] {
        self.dims
            .as_slice()
            .try_into()
            .expect("operation specification matches typed constructor")
    }
}
type Args = BTreeMap<String, Value>;
fn insert(args: &mut Args, key: &str, value: Value) -> Result<usize> {
    if key == WINDOW.name {
        args.entry(key.into())
            .or_default()
            .windows
            .push(value.counts);
        return Ok(0);
    }
    if let Some(old) = args.get_mut(key) {
        if key == FILLET.name && !value.ids.is_empty() {
            old.ids.extend(value.ids);
        } else if key != CUT.name {
            return Err(format!("duplicate field {key}"));
        }
        let start = old.dims.len();
        old.dims.extend(value.dims);
        old.angles.extend(value.angles);
        Ok(start)
    } else {
        args.insert(key.into(), value);
        Ok(0)
    }
}
fn part(a: &Args, profile: Profile) -> Operation {
    Operation::Part(Part {
        profile,
        at: a.get(AT.name).map_or([Length::default(); 3], Value::array),
        on: a.get("on").map(|v| v.ids[0].clone()),
        color: a.get("color").map_or([185, 190, 194], |v| v.color),
        tint: a.get("tint").map(|v| (v.ids[0].clone(), v.color)),
    })
}
fn hex_color(s: &str) -> bool {
    s.len() == 6 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
fn id(s: &str) -> Result<String> {
    if valid_name(s) {
        Ok(s.into())
    } else {
        Err(format!("invalid identifier {s:?}"))
    }
}
/// Use the model's millidegree grammar for physical tolerances.
#[cfg(feature = "mechanism")]
pub(crate) fn angle_literal(token: &str) -> Result<f64> {
    Ok(f64::from(fields::rotation_angle(token, &Vars::default())?) / 1000.)
}

/// A length with explicit units, using the same grammar as the model.
pub fn length_literal(token: &str) -> Result<Length> {
    dim(token, &Vars::default())
}
fn dim(token: &str, vars: &Vars) -> Result<Length> {
    let (sign, s) = token.strip_prefix('-').map_or((1, token), |v| (-1, v));
    if let Some(v) = vars.lengths.get(s) {
        return Length::nanometres(sign * v.nm());
    }
    let (raw, places) = if let Some(v) = s.strip_suffix("mm") {
        (v, 6)
    } else if let Some(v) = s.strip_suffix("um") {
        (v, 3)
    } else {
        return Err(format!(
            "expected a declared length or mm/um value, got {token}"
        ));
    };
    Length::nanometres(sign * decimal(raw, places, token)?)
}
fn decimal(raw: &str, places: usize, token: &str) -> Result<i64> {
    let (whole, fraction) = raw.split_once('.').unwrap_or((raw, ""));
    let digits = whole.bytes().chain(fraction.bytes());
    if raw.is_empty() || raw.ends_with('.') || !digits.clone().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid dimension {token}"));
    }
    // Parse directly on the expression grid. An exact coordinate and
    // the minimum thickness of a feature have different constraints.
    let tail = fraction.trim_end_matches('0');
    if tail.len() > places {
        return Err(format!(
            "{token} is off the 1 nm grid. Use up to six decimal places in mm or three in um"
        ));
    }
    let value = whole
        .bytes()
        .chain(tail.bytes())
        .try_fold(0i64, |n, d| {
            n.checked_mul(10)?.checked_add(i64::from(d - b'0'))
        })
        .and_then(|n| n.checked_mul(10i64.pow((places - tail.len()) as u32)))
        .ok_or("length too large")?;
    Ok(value)
}
fn control_sheet(args: &Args) -> bool {
    args.contains_key("guides") || args.contains_key("symmetry")
}

impl Spec {
    // Accumulate once, after all parameter expressions have been bound. The
    // geometry kernel sees exactly the same absolute path in either spelling.
    fn bind(&self, mut args: Args) -> Result<Operation> {
        if self.name == "rib" && args.contains_key("width") == args.contains_key("opposite") {
            return Err("rib needs either width(length) or opposite((angle,z),...)".into());
        }
        let fit = args.get("fair").is_some_and(|v| v.fit);
        if fit && args.contains_key("guides") {
            return Err(
                "use fair(fit) for approximate samples or guides for exact crossings".into(),
            );
        }
        if control_sheet(&args) {
            let closed = args.get("closed").is_some_and(|v| v.flag);
            if args.get("fair").is_some_and(|v| !v.flag) {
                return Err("guides and symmetry require a fair sheet. Omit fair(no)".into());
            }
            use crate::sweep::sheet::guides;
            if let Some(symmetry) = args.get("symmetry") {
                let axis = match symmetry.ids[0].as_str() {
                    "x" => 0,
                    "y" => 1,
                    "z" => 2,
                    _ => return Err("symmetry expects x, y or z".into()),
                };
                for key in ["rows", "guides"] {
                    if let Some(v) = args.get_mut(key) {
                        guides::reflect(&mut v.rows, axis, closed, key == "guides")?;
                    }
                }
            }
            if let Some(rails) = args.get("guides") {
                let net = guides::network(&args["rows"].rows, &rails.rows, closed)?;
                args.get_mut("rows").unwrap().rows = net;
            }
        }
        if fit {
            let closed = args.get("closed").is_some_and(|v| v.flag);
            let rows = &mut args.get_mut("rows").unwrap().rows;
            *rows = crate::sweep::sheet::guides::fit(rows, closed)?;
        }
        if let Some(mut v) = args.remove("fitRoll") {
            if args.contains_key("roll") {
                return Err("choose roll or fitRoll".into());
            }
            let (heights, outline) = prism_input(&args[EXTRUDE.name], true);
            let [min, max, chord] = v.array();
            v.dims = vec![
                crate::turn::prism::fit_roll(heights, &outline, min, max, chord)?,
                chord,
            ];
            args.insert("roll".into(), v);
        }
        if args.contains_key("roll") && args.contains_key("round") {
            return Err("choose roll for the end rims or round for vertical corners".into());
        }
        if args.contains_key("datum") && !args.contains_key("skin") {
            return Err("datum requires skin".into());
        }
        if args.contains_key("roll") && (args.contains_key("skin") || args.contains_key("bowl")) {
            return Err("use round instead of roll on a curved panel".into());
        }
        if args.get("skin").is_some_and(|v| v.rings.is_empty()) {
            return Err("skin needs (y,@row) pairs".into());
        }
        if self.name == "loft" {
            let spline = args.get("spline").map_or("no", |s| s.ids[0].as_str());
            if !matches!(spline, "yes" | "no" | "net" | "fit") {
                return Err("expected spline(yes), spline(net), spline(fit) or spline(no)".into());
            }
            if args.contains_key("blendTo") && (spline == "no" || args["levels"].rings.is_empty()) {
                return Err("blendTo needs two sets of (z,@profile) levels and spline(net), spline(yes) or spline(fit)".into());
            }
            if spline != "no"
                && ([
                    "slice", "cage", "band", "recess", "pocket", "inlay", "pierce",
                ]
                .iter()
                .any(|k| args.contains_key(*k))
                    || args.get("fair").is_some_and(|v| !v.flag))
            {
                return Err("spline uses smooth rails and full profiles. Remove cage, cuts, slice or fair(no)".into());
            }
            if args.contains_key("skin") {
                let other = [
                    "spline", "cage", "slice", "recess", "band", "pocket", "inlay", "pierce",
                    "fair", "crown", "rim", "centers", "outline",
                ];
                if let Some(key) = other.iter().find(|k| args.contains_key(**k)) {
                    return Err(format!("a loft with skin does not support {key}"));
                }
            }
            for key in [
                "spline", "cage", "slice", "recess", "band", "pocket", "inlay", "pierce", "skin",
            ] {
                if args.contains_key(key) && args["levels"].rings.is_empty() {
                    return Err(format!("{key} needs loft stations with named profiles"));
                }
            }
            if spline == "fit" {
                for key in ["levels", "blendTo"] {
                    if let Some(v) = args.get_mut(key) {
                        for row in &mut v.rings {
                            crate::sweep::sheet::guides::contour(row)?;
                        }
                    }
                }
            }
            let tools = ["pocket", "inlay", "pierce"]
                .iter()
                .filter(|k| args.contains_key(**k))
                .count();
            if tools > 1
                || tools == 1
                    && ["band", "slice", "recess"]
                        .iter()
                        .any(|k| args.contains_key(*k))
            {
                return Err("use pocket, pierce or inlay alone on the full named loft".into());
            }
            if args.contains_key("recess") && args.contains_key("band") {
                return Err("choose recess for the body or band for the insert".into());
            }
        }
        if args.get("levels").is_some_and(|v| !v.rings.is_empty())
            && (args.contains_key("outline")
                || args.contains_key("centers")
                || args.contains_key("rim")
                || args.contains_key("bridge")
                || args.contains_key("crown"))
        {
            return Err("loft profiles already specify their positions and shapes. Use numeric levels for outline, crown, rim, bridge or centers".into());
        }
        if args.contains_key("seat") && !args.contains_key("wall") && !args.contains_key("patch") {
            return Err("seat requires a wall or patch".into());
        }
        if args.contains_key("wall") && args.contains_key("patch") {
            return Err("choose one attachment, wall or patch".into());
        }
        if let Some(v) = args.get_mut("knots") {
            v.dims = crate::sweep::rail::interpolate(v.dims.as_chunks::<3>().0)?;
        }
        if let Some(v) = args.get_mut(PROFILE.name).filter(|v| v.increments) {
            let mut z = 0;
            for h in v.dims.iter_mut().skip(1).step_by(2) {
                z += h.nm();
                *h = Length::nanometres(z)?;
            }
        }
        if let Some(v) = args.get_mut(FILLET.name).filter(|v| !v.ids.is_empty()) {
            // Expand sets after expressions bind, keeping component argument offsets stable.
            let mut edges = BTreeMap::new();
            for (path, &r) in v.ids.iter().zip(&v.dims) {
                let (prefix, key) = path
                    .rfind('.')
                    .map_or(("", path.as_str()), |i| path.split_at(i + 1));
                let names = if key == "vertical" {
                    &crate::turn::prism::CORNERS[..]
                } else {
                    std::slice::from_ref(&key)
                };
                for name in names {
                    if edges.insert(format!("{prefix}{name}"), r).is_some() {
                        return Err(format!("duplicate fillet on {prefix}{name}"));
                    }
                }
            }
            (v.ids, v.dims) = edges.into_iter().unzip();
        }
        Ok((self.lower)(&args))
    }

    fn field(&self, key: &str) -> Result<&'static Field> {
        self.fields
            .iter()
            .find(|f| f.name == key)
            .ok_or_else(|| {
                let hint = if key == HOLLOW.name && self.fields.iter().any(|f| f.name == PROFILE.name) {
                    ". Draw both the outside and inside in one profile. For a through opening keep every radius positive"
                } else {
                    ""
                };
                format!("unknown {} field {key}{hint}", self.name)
            })
    }
    fn check(&self, name: &str, args: &Args) -> Result<()> {
        let fair = control_sheet(args) || args.get("fair").is_some_and(|v| v.flag);
        if self.name == "sheet" && args.contains_key("span") {
            if !fair {
                return Err(
                    "span requires a fair sheet. Use fair(yes), fair(fit) or guides".into(),
                );
            }
            if ["window", "tiles", "outline", "outlines"]
                .iter()
                .any(|k| args.contains_key(*k))
            {
                return Err(
                    "span requires an untrimmed sheet. Omit windows, tiles and outlines".into(),
                );
            }
        }
        if let Some(t) = args.get("tiles") {
            if t.counts[0] < 2 || !fair {
                return Err("use tiles with fair(yes) and at least two repeats".into());
            }
        }
        if let Some(shapes) = args.get("outlines") {
            if args.contains_key("outline") || !fair {
                return Err("use outlines with fair(yes) and omit the shared outline".into());
            }
            if args
                .get(WINDOW.name)
                .is_none_or(|v| v.windows.len() != shapes.rings.len())
            {
                return Err(
                    "outlines needs one @profile or slot per window in declaration order".into(),
                );
            }
        }
        if self.name == "route"
            && ["oval", "rectangle", "outline"]
                .iter()
                .filter(|k| args.contains_key(**k))
                .count()
                != 1
        {
            return Err("route requires exactly one oval, rectangle or outline".into());
        }
        if self.name == "plate"
            && args.contains_key(FILLET.name)
            && [ROUND.name, HOLLOW.name, "bevel", "socket", "bore"]
                .iter()
                .any(|k| args.contains_key(*k))
        {
            return Err("fillet needs plain box stock. Use named prisms for cuts and joins".into());
        }
        if self.name == "plate"
            && args.contains_key(ROUND.name)
            && [HOLLOW.name, "bevel", "socket", "bore"]
                .iter()
                .any(|k| args.contains_key(*k))
        {
            return Err("round requires a box without bevel, hollow or row cuts. Use named cuts inside the flat face".into());
        }
        if args.contains_key(HOLLOW.name)
            && ["bevel", "socket", "bore"]
                .iter()
                .any(|k| args.contains_key(*k))
        {
            return Err("a hollow box cannot also use plate bevel, socket or bore".into());
        }
        if self.field(PATH.name).is_ok() {
            if args.contains_key(PATH.name) != args.contains_key(TUBE.name)
                || args.get(PATH.name).is_some_and(|p| p.dims.len() != 8)
            {
                return Err("joinPath requires four (x,z) points and tube(width,start,end)".into());
            }
            if [JOIN, PAD, PATH]
                .iter()
                .filter(|f| args.contains_key(f.name))
                .count()
                > 1
            {
                return Err("use only one attachment on a turned part".into());
            }
        }
        if (args.contains_key(RELIEF.name)
            || args.contains_key(CUT.name)
            || args.contains_key(ADD.name)
            || args.contains_key(SLOT.name))
            && !args.contains_key(RADIAL.name)
        {
            return Err(format!(
                "{name} needs radial(count, angle) for cut, slot, relief or join"
            ));
        }
        for f in self.fields.iter().filter(|f| !f.optional) {
            if !args.contains_key(f.name) {
                return Err(format!("{name} is missing {}", f.name));
            }
        }
        Ok(())
    }
}

// Split only at separators outside nested positions, lists and expressions.
pub(crate) fn split(text: &str, delimiter: char) -> Result<Vec<&str>> {
    let mut fields = vec![];
    let mut depth = 0usize;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.checked_sub(1).ok_or("unexpected closing delimiter")?
            }
            _ if depth == 0 && (c == delimiter || delimiter == ' ' && c.is_whitespace()) => {
                let s = text[start..i].trim();
                if !s.is_empty() || delimiter != ' ' {
                    fields.push(s);
                }
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err("unclosed expression or list".into());
    }
    let s = text[start..].trim();
    if !s.is_empty() {
        fields.push(s)
    }
    Ok(fields)
}
fn field_args<'a>(f: &Field, text: &'a str) -> Result<Vec<&'a str>> {
    if matches!(f.kinds, [Dim]) {
        return Ok(vec![text]);
    }
    if matches!(f.kinds, [Rgb]) {
        return Ok(vec![text.strip_prefix('#').unwrap_or(text)]);
    }
    if let [Id | EdgeName, Dim] = f.kinds {
        let (key, value) = text
            .split_once(char::is_whitespace)
            .ok_or("expected a name and length")?;
        return Ok(vec![key, value.trim()]);
    }
    // Only a top-level comma separates field arguments. A point's two
    // coordinates always contain a comma, even in a space-separated block.
    if text.contains(',') {
        let args = split(text, ',')?;
        if args.len() > 1 || !matches!(f.kinds, [Points] | [Extrusion] | [Space] | [Trace]) {
            return Ok(args);
        }
    }
    split(text, ' ')
}

pub fn parse(source: &str, overrides: &Overrides) -> Result<Design> {
    if overrides.is_empty() {
        parse_source(source)
    } else {
        parse_source(&edit::apply(source, overrides)?)
    }
}

fn parse_source(source: &str) -> Result<Design> {
    parse_recording(source, &mut |_| {})
}

/// Read a script whose rounded corners may give way.
pub(crate) fn parse_draft(source: &str, slack: &Rc<Slack>) -> Result<Design> {
    let mut reader = Reader::drafting(slack.clone());
    read(&edit::statements(source)?, &mut |_| {}, &mut reader, None)
}

pub(crate) struct Declaration<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    pub expression: &'a str,
    pub line: usize,
    pub value: f64,
    pub unit: &'static str,
}

// Report exactly the declarations and units recognized by the compiler.
// No second grammar, geometry evaluation or retained metadata on the scene.
pub(crate) fn parse_recording(
    source: &str,
    record: &mut dyn FnMut(Declaration<'_>),
) -> Result<Design> {
    read(
        &edit::statements(source)?,
        record,
        &mut Reader::default(),
        None,
    )
}

// Only an explicit inspection asks for the typed contents of a mechanism.
// All other passes, including pose edits and previews, read the same geometry.
#[cfg(feature = "mechanism")]
pub(crate) fn read_motion(source: &str, visit: &mut motion::Visitor<'_>) -> Result<()> {
    if source.contains("mechanism") {
        read(
            &edit::statements(source)?,
            &mut |_| {},
            &mut Reader::default(),
            Some(visit),
        )?;
    }
    Ok(())
}

fn read(
    lines: &[edit::Statement],
    record: &mut dyn FnMut(Declaration<'_>),
    reader: &mut Reader,
    mut motion: Option<&mut motion::Visitor<'_>>,
) -> Result<Design> {
    let mut design = Design {
        name: String::new(),
        features: vec![],
    };
    let mut names = BTreeSet::new();
    let slack = reader.slack.clone();
    let mut vars = Vars {
        slack: slack.clone(),
        ..Vars::default()
    };
    let mut library = assembly::Library::default();
    let mut solids = composition::Solids::new();
    let mut materials = BTreeMap::new();
    let mut letters = 0;
    let mut has_mechanism = false;
    let mut it = lines.iter();
    let mut line = 0;
    let mut parse_file = |it: &mut std::slice::Iter<'_, edit::Statement>,
                          line: &mut usize,
                          reader: &mut Reader|
     -> Result<()> {
        while let Some(stmt) = it.next() {
            *line = stmt.first;
            if let Some(slack) = &slack {
                slack.line.set(*line);
            }
            let text = stmt.code.as_str();
            // Blocks read below by their own parser are checked up front.
            let whole = text.starts_with("each ")
                || text.starts_with("material ")
                || text.starts_with("mechanism ");
            let block = it.as_slice().iter().take_while(|s| whole && s.code != "}");
            if let Some((at, e)) = std::iter::once(stmt)
                .chain(block)
                .find_map(|s| s.fault.clone())
            {
                if design.name.is_empty() {
                    design.name = "untitled".into();
                }
                *line = at;
                return Err(e);
            }
            let (kind, rest) = text.split_once(char::is_whitespace).ok_or("missing name")?;
            let rest = rest.trim();
            if design.name.is_empty() {
                if kind != "design" {
                    design.name = "untitled".into();
                    return Err("start with design <name>".into());
                }
                design.name = id(rest)?;
                continue;
            }
            if kind == "language" {
                return Err(edit::LANGUAGE_POSITION.into());
            }
            if kind == "mechanism" {
                if has_mechanism {
                    return Err("only one mechanism block is supported".into());
                }
                has_mechanism = true;
                let (name, fields) = motion::block(rest, it, line)?;
                if let Some(visit) = motion.as_mut() {
                    visit(&design.name, name, fields, line)?;
                }
                continue;
            }
            if kind == "each" {
                library.each(rest, it, line, &vars, &mut names, &mut design)?;
                continue;
            }
            if kind == "override" {
                library.override_color(rest, &mut design)?;
                continue;
            }
            let (label, body) = rest.split_at(
                rest.find(|c: char| c.is_whitespace() || matches!(c, '(' | '='))
                    .unwrap_or(rest.len()),
            );
            let name = id(label)?;
            let body = body.trim();
            if !names.insert(name.clone()) {
                reader.duplicate(&name, kind, *line)?;
            }
            reader.declare(&name, kind, *line);
            let op = match kind {
                finish::NAME => finish::parse(body, &vars, &materials)?,
                "material" => {
                    if body != "{" || materials.len() >= 16 {
                        return Err(
                            "expected material name { ... } with at most 16 materials".into()
                        );
                    }
                    let mut builder = material::Builder::default();
                    loop {
                        let field = it
                            .next()
                            .ok_or_else(|| format!("{name} missing closing brace"))?;
                        *line = field.first;
                        if field.code == "}" {
                            break;
                        }
                        builder.bind(&field.code, &vars)?;
                    }
                    materials.insert(name.clone(), materials.len() as u8);
                    Operation::Material(std::sync::Arc::new(builder.finish()?))
                }
                dimension::STACK | dimension::ASSERT => {
                    Operation::Dimension(dimension::parse(kind, body, &vars)?)
                }
                "label" => {
                    let batch = lettering::parse(body, &vars)?;
                    letters += batch.template.members.len();
                    if letters > MAX_INSTANCES {
                        return Err("too many letter solids".into());
                    }
                    Operation::Instances(batch)
                }
                "layout" => {
                    let layout = assembly::layout(body, &vars)?;
                    vars.layouts.insert(name, layout);
                    continue;
                }
                "fn" => {
                    let function = math::Function::compile(&name, body, &vars)?;
                    vars.functions.insert(name, function);
                    continue;
                }
                "profile" => {
                    profiles::define(name, body, &mut vars)?;
                    continue;
                }
                "length" | "param" => {
                    let expr = body.strip_prefix('=').ok_or("expected = before length")?;
                    let mut emit = |value, unit| {
                        record(Declaration {
                            name: &name,
                            kind,
                            line: *line,
                            expression: expr.trim(),
                            value,
                            unit,
                        })
                    };
                    if kind == "param" && expr.trim().ends_with("deg") {
                        let value = fields::rotation_angle(expr.trim(), &vars)?;
                        emit(f64::from(value) / 1000.0, "deg");
                        vars.angles.insert(name, value);
                        continue;
                    }
                    let v = math::length(expr, &vars)?;
                    emit(v.mm(), "mm");
                    vars.lengths.insert(name, v);
                    continue;
                }
                "component" => {
                    let params =
                        assembly::params(body.strip_suffix('{').ok_or("expected component body")?)?;
                    let mut members = Vec::new();
                    let mut whole = true;
                    loop {
                        let field = it
                            .next()
                            .ok_or_else(|| format!("{name} missing closing brace"))?;
                        *line = field.first;
                        if field.code == "}" {
                            break;
                        }
                        let member = match &field.fault {
                            Some((at, e)) => {
                                *line = *at;
                                Err(e.clone())
                            }
                            None => assembly::Recipe::new(&field.code, &vars, &params, true),
                        };
                        match member {
                            Ok(member) => members.push(member),
                            Err(e) => {
                                reader.within(&name, *line, &field.code, e)?;
                                whole = false;
                            }
                        }
                    }
                    if !whole && members.is_empty() {
                        reader.lose(&name, kind);
                        continue;
                    }
                    library.define(name, params, members)?;
                    continue;
                }
                "instances" => {
                    Operation::Instances(library.instantiate(&name, body, &vars, &design)?)
                }
                "solid" => {
                    if solids.len() >= MAX_NODES {
                        return Err(format!("at most {MAX_NODES} solid definitions"));
                    }
                    let operand = composition::operand(&name, rest, &vars, &solids)?;
                    solids.insert(name, operand);
                    continue;
                }
                "part" => Operation::Part(composition::parse(rest, &vars, &solids, false)?.0),
                _ => {
                    if body != "{" {
                        return Err(format!("expected a length declaration or block. For a parameter use param {name} = 12mm, replacing the example value"));
                    }
                    let op = OPS
                        .iter()
                        .find(|op| op.name == kind)
                        .ok_or_else(|| format!("unsupported operation {kind}"))?;
                    let mut args = Args::new();
                    let mut whole = true;
                    loop {
                        let field = it
                            .next()
                            .ok_or_else(|| format!("{name} missing closing brace"))?;
                        *line = field.first;
                        if field.code == "}" {
                            break;
                        }
                        let mut bind = || -> Result<()> {
                            if let Some((at, e)) = &field.fault {
                                *line = *at;
                                return Err(e.clone());
                            }
                            let (key, raw) = field
                                .code
                                .split_once(char::is_whitespace)
                                .ok_or("expected field value")?;
                            let f = op.field(key)?;
                            let values = field_args(f, raw.trim())?;
                            insert(&mut args, key, profiles::bind(f, &values, &vars, None)?.0)?;
                            Ok(())
                        };
                        if let Err(e) = bind() {
                            reader.within(&name, *line, &field.code, e)?;
                            whole = false;
                        }
                    }
                    if !whole {
                        reader.lose(&name, kind);
                        continue;
                    }
                    op.check(&name, &args)?;
                    op.bind(args)?
                }
            };
            design.features.push(Feature {
                name,
                line: stmt.first,
                op,
            });
        }
        if design.features.is_empty() {
            return Err("empty design".into());
        }
        Ok(())
    };
    while let Err(e) = parse_file(&mut it, &mut line, reader) {
        reader.resume(lines, &mut it, line, e)?;
        if it.len() == 0 {
            break;
        }
    }
    Ok(design)
}
/// Preserve comments and untouched statements. Validate the new source before publication.
pub fn rewrite(source: &str, settings: &Overrides) -> Result<String> {
    let out = edit::apply(source, settings)?;
    crate::eval::evaluate(&parse_source(&out)?)?;
    Ok(out)
}
