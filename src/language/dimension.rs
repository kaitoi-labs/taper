//! Named dimensional relations share the length expression parser.
use super::*;

pub(super) const STACK: &str = "stack";
pub(super) const ASSERT: &str = "assert";
const GAP: &str = "gap";
const X: &str = "x";
const Y: &str = "y";
const Z: &str = "z";
const CLEARANCE: &str = "clearance";
const HEIGHT: &str = "height";
const OUTER: &str = "diameter";
const INNER: &str = "bore";

pub(super) fn guide() -> String {
    format!("{STACK} seat = {GAP}(base,lid) == 1mm sets the second part's Z from the first. Leave its Z at zero.\n{ASSERT} size = {HEIGHT}(base) == h checks actual geometry. Also world origin {X}(part), {Y}(part), {Z}(part), {GAP}(lower,upper), {OUTER}(part,z), {INNER}(part,z). Use == or >= and a length. Upright parts, including rounded turns. Gap along world Z. For assertions on moving parts, {GAP}(lower,upper,datum) and {HEIGHT}(part,datum) project onto the named part’s local +Z. Use {HEIGHT}(part,part) for local thickness. A projected gap does not check collisions. Sections use local Z inside a straight turned band, away from shoulders. {CLEARANCE}(host,pin,z) measures radial gap at host-local z inside a complete concentric bore in a plate, extrusion, drilled turn or straight turned sleeve.\nAfter instances posts, check every keyed site (including @layout or indexed placements). Use the alias for its members, plain names for shared parts. Assertions only, one per line. Use explicit assertions for rows and rings.\neach p in posts {{\n  {ASSERT} fit = {CLEARANCE}(base,p.stud,2mm) == 0.1mm\n}}\n")
}

pub fn seat_checks(scene: &crate::eval::Scene) -> Result<String> {
    let seats = crate::eval::seats(scene)?;
    if seats.is_empty() {
        return Err("no supported concentric seats found".into());
    }
    let mut text = String::new();
    for (i, (host, pin, z, gap)) in seats.iter().enumerate() {
        text.push_str(&format!(
            "{ASSERT} seat{i} = {CLEARANCE}({host},{pin},{z:.3}mm) == {gap:.3}mm\n"
        ));
    }
    crate::eval::verify_checks(scene, &checks(&text)?)?;
    Ok(text)
}
pub(super) fn parse(kind: &str, body: &str, vars: &Vars) -> Result<Dimension> {
    let expr = body
        .strip_prefix('=')
        .ok_or("expected = before measurement")?;
    let (lhs, relation, rhs) = if let Some((a, b)) = expr.split_once("==") {
        (
            a,
            if kind == STACK {
                Relation::Stack
            } else {
                Relation::Equal
            },
            b,
        )
    } else if let Some((a, b)) = expr.split_once(">=").filter(|_| kind == ASSERT) {
        (a, Relation::Minimum, b)
    } else {
        return Err(guide());
    };
    let path = |p: &str| {
        if p.split('.').all(valid_name) {
            Ok(p.to_owned())
        } else {
            Err(format!("invalid part path {p}"))
        }
    };
    let (name, args) = assembly::call(lhs.trim())?;
    let measure = match (name, split(args, ',')?.as_slice()) {
        (CLEARANCE, [a, b, z]) => Measure::Clearance(path(a)?, path(b)?, math::length(z, vars)?),
        (GAP, [a, b]) => Measure::Gap(path(a)?, path(b)?),
        (GAP, [a, b, axis]) if kind == ASSERT => Measure::GapAlong(path(a)?, path(b)?, path(axis)?),
        (HEIGHT, [p, axis]) if kind == ASSERT => Measure::HeightAlong(path(p)?, path(axis)?),
        (X, [p]) => Measure::X(path(p)?),
        (Y, [p]) => Measure::Y(path(p)?),
        (Z, [p]) => Measure::Z(path(p)?),
        (HEIGHT, [p]) => Measure::Height(path(p)?),
        (OUTER, [p, z]) => Measure::Diameter(path(p)?, math::length(z, vars)?),
        (INNER, [p, z]) => Measure::Bore(path(p)?, math::length(z, vars)?),
        _ => return Err(guide()),
    };
    Ok(Dimension {
        measure,
        relation,
        value: math::length(rhs, vars)?,
    })
}

// Resolve only the part operands. The existing dimension parser handles all
// arithmetic and the existing evaluator measures the same named assertions.
pub(super) fn at_site(
    rule: &Dimension,
    alias: &str,
    owner: &str,
    key: &str,
    component: &Component,
) -> Result<Dimension> {
    let mut result = rule.clone();
    let mut used = false;
    let mut bind = |path: &mut String| -> Result<()> {
        if let Some((prefix, member)) = path.split_once('.') {
            if prefix != alias || !component.members.iter().any(|(name, _)| name == member) {
                return Err(format!("unknown member {path} in {owner}"));
            }
            *path = format!("{owner}.{key}.{member}");
            used = true;
        }
        Ok(())
    };
    match &mut result.measure {
        Measure::GapAlong(a, b, axis) => {
            bind(a)?;
            bind(b)?;
            bind(axis)?;
        }
        Measure::Gap(a, b) | Measure::Clearance(a, b, _) | Measure::HeightAlong(a, b) => {
            bind(a)?;
            bind(b)?;
        }
        Measure::X(p)
        | Measure::Y(p)
        | Measure::Z(p)
        | Measure::Height(p)
        | Measure::Bore(p, _)
        | Measure::Diameter(p, _) => bind(p)?,
    }
    if !used {
        return Err(format!("expected a reference to {alias}.member"));
    }
    Ok(result)
}

pub fn check_guide() -> String {
    format!("Generate independent dimensional checks from the written requirements below. A revision supersedes only what it changes. Use only the brief. No tools, code fences or commentary. Return at most 16 lines, one assertion per line, with unique ASCII identifiers starting with a letter. Example syntax:\n\
{ASSERT} extent = {HEIGHT}(stem) == 23mm\n\
{ASSERT} clearance = {GAP}(stem,cap) >= 2mm\n\
{ASSERT} middle = {OUTER}(stem,5mm) == 8mm\n\
{ASSERT} opening = {INNER}(stem,5mm) == 4mm\n\
Also use {X}(part), {Y}(part), {Z}(part) for world coordinates of the part origin. Use exact part names. Use only == or >= with signed decimal literals followed by mm. Check upright world heights and vertical gaps from lower top to upper bottom. Section heights are local to a cylinder or straight-sided turned part. Choose points strictly inside bands away from any corner height. Bore means inner diameter, zero for solid sections. Cover independent sizes, internal details, positions and relationships. Preserve minimums as inequalities. Never invent constraints on free dimensions. Use at most three decimal places in mm. Equality is exact, so on slopes use exactly representable midpoints and check the arithmetic. For a specified step, recess or floor, probe both sides of the change in the relevant diameter or bore, e.g. 0.05mm below and above a shoulder on straight cylindrical bands. Prioritize distinct constraints over redundant ones. If nothing is measurable return UNSUPPORTED.")
}

/// A separate assertion file has no access to mutable design variables.
pub fn checks(source: &str) -> Result<Vec<(String, Dimension)>> {
    let mut rules = Vec::new();
    let mut names = BTreeSet::new();
    for stmt in edit::statements(source)? {
        let line = stmt.first;
        let (kind, rest) = stmt
            .code
            .split_once(char::is_whitespace)
            .filter(|(k, _)| *k == ASSERT)
            .ok_or_else(|| format!("line {line}: only {ASSERT} is allowed in a checks file"))?;
        let eq = rest
            .find('=')
            .ok_or_else(|| format!("line {line}: expected ="))?;
        let (name, body) = rest.split_at(eq);
        let name = id(name.trim())?;
        if !names.insert(name.clone()) {
            return Err(format!("line {line}: duplicate check {name}"));
        }
        let label = format!("line {line} ({name})");
        let rule = parse(kind, body, &Vars::default()).map_err(|e| format!("{label}: {e}"))?;
        rules.push((label, rule));
    }
    if rules.is_empty() {
        return Err("empty checks file".into());
    }
    Ok(rules)
}
