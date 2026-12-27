//! Source operands are local definitions. Only the final part enters the scene.
use super::*;
use crate::design::{Boolean::*, BoreEnd};

const STAGES: [(Boolean, &str); 4] = [
    (Start, "combine"),
    (Union, "union"),
    (Subtract, "subtract"),
    (Intersect, "intersect"),
];
const ROTATE: Field = field(
    "rotate",
    &[Angle, Angle, Angle],
    true,
    "rotate about local X, Y, Z before translation, using angle parameters or multiples of 0.001deg",
);
pub(super) type Solids = BTreeMap<String, (Operand, usize)>;

pub(super) fn guide() -> String {
    let calls = STAGES
        .map(|(_, name)| format!("{name}(solid)"))
        .join(" |> ");
    format!("solid <name> = box(...)|extrude(...)|cylinder(...) [|> {}(x,y,z)] [|> at(x,y,z)]\n\
part <name> = {calls} [|> chamfer(cutter,entry|exit,width) or fillet(cutter,entry|exit,radius)] [|> at(x,y,z)] [|> color(#RRGGBB)]\n\
Start with one solid. Each subsequent operation accepts one or more operands in order. Use a declared solid or a local name: primitive(...) with optional rotation and placement. Declare reusable combinations with solid. Angles use deg. {}.\n\
Parallel local Z sections allow intersecting circles. A single cylinder also accepts smaller through drills across its curved wall. One full-length cutter may tilt and break across a flat end. Keep the center crossing between caps. For multiple drills keep the openings clear of the ends. For curved ends, intersect a larger upright cylinder with a smaller horizontal one. Extend both beyond the crossing, then subtract through drills parallel to and inside the smaller cylinder. For multiple holes use separate parallel cutters. On a final part, chamfer or fillet one opening of a named perpendicular through drill in round stock. Entry is closest to the cutter origin, exit is the opposite end. Width sets the radial and axial setbacks in each drill section. A fillet rolls one radius tangent to both walls. Set either size to zero for a sharp rim. Finish planar stock before drilling. Through drills may break across adjacent faces. For a shared gallery, keep the crossing inside the stock, clear of every step and end. Extend the cutters through the full section. Separate adjacent branches and avoid tangencies and vertices. Keep one connected shell. Limit {} expanded nodes and 80 distinct planes.\n",ROTATE.name,ROTATE.help,crate::design::MAX_NODES)
}

pub(super) fn operand(
    name: &str,
    rest: &str,
    vars: &Vars,
    defs: &Solids,
) -> Result<(Operand, usize)> {
    let (p, degrees, count) = parse(rest, vars, defs, true)?;
    Ok((
        Operand {
            name: name.into(),
            profile: p.profile,
            at: p.at,
            degrees: degrees.map(|v| (v / 1000) as i16),
            millidegrees: degrees.map(|v| (v % 1000) as i16),
        },
        count,
    ))
}

pub(super) fn parse(
    rest: &str,
    vars: &Vars,
    defs: &Solids,
    local: bool,
) -> Result<(Part, [i32; 3], usize)> {
    let (label, body) = rest.split_once('=').ok_or("expected name = shape")?;
    let stages = split(body, '|')?;
    let first = *stages.first().ok_or("expected a shape")?;
    if body.trim_end().ends_with('|') {
        return Err("expected a stage after |".into());
    }
    let combined = assembly::call(first)?.0 == STAGES[0].1;
    if !combined && !local {
        return Ok((
            assembly::Recipe::new(rest, vars, &[], false)?.bind(&[])?,
            [0; 3],
            1,
        ));
    }
    let mut fields = Args::new();
    let mut inputs = Vec::new();
    let mut count = 1;
    let mut finish = None;
    let mut names = BTreeSet::new();
    for (i, stage) in stages.into_iter().enumerate() {
        let stage = if i == 0 {
            stage
        } else {
            stage.strip_prefix('>').ok_or("use |> between stages")?
        };
        let (name, raw) = assembly::call(stage.trim())?;
        if i == 0 && !combined {
            continue;
        }
        if let Some(&(op, _)) = STAGES.iter().find(|(_, key)| *key == name) {
            if !fields.is_empty() || finish.is_some() {
                return Err(
                    "finish solid operations before edge finishing, placement or color".into(),
                );
            }
            if !combined || (i == 0) != (op == Start) {
                return Err("begin with combine(name), then union, subtract or intersect".into());
            }
            let items = split(raw, ',')?;
            if items.is_empty()
                || raw.trim_end().ends_with(',')
                || (op == Start && items.len() != 1)
            {
                return Err(format!(
                    "{name} needs {} solid",
                    if op == Start {
                        "exactly one"
                    } else {
                        "at least one"
                    }
                ));
            }
            for item in items {
                let (input, n) = if let Some((key, shape)) = item.split_once(':') {
                    let key = id(key.trim())?;
                    if key == label.trim() || defs.contains_key(&key) || !names.insert(key.clone())
                    {
                        return Err(format!("duplicate local solid {key}"));
                    }
                    if shape
                        .split_once('(')
                        .is_some_and(|(call, _)| call.trim() == STAGES[0].1)
                    {
                        return Err("declare nested combinations separately with solid".into());
                    }
                    operand(&key, &format!("{key}={shape}"), vars, defs)?
                } else {
                    let key = id(item)?;
                    defs.get(&key)
                        .ok_or_else(|| format!("unknown solid {key}, declare it before use"))?
                        .clone()
                };
                count += n;
                if count > crate::design::MAX_NODES {
                    return Err(format!(
                        "composition exceeds {} expanded nodes",
                        crate::design::MAX_NODES
                    ));
                }
                inputs.push((op, input));
            }
        } else if matches!(name, "chamfer" | "fillet") && combined && !local {
            if !fields.is_empty() || finish.is_some() {
                return Err(
                    "use one chamfer or fillet after the cuts and before placement or color".into(),
                );
            }
            let args = split(raw, ',')?;
            let [tool, side, size] = args.as_slice() else {
                return Err(format!("use {name}(cutter,entry|exit,size)"));
            };
            let end = match side.trim() {
                "entry" => BoreEnd::Entry,
                "exit" => BoreEnd::Exit,
                _ => return Err("choose entry or exit along the cutting cylinder".into()),
            };
            finish = Some((
                name,
                id(tool.trim())?,
                end,
                math::length(size.trim(), vars)?,
            ));
        } else {
            let field = match name {
                n if n == AT.name => AT,
                n if n == ROTATE.name && local => {
                    if fields.contains_key(AT.name) {
                        return Err("rotate before at on a solid".into());
                    }
                    ROTATE
                }
                n if n == COLOR.name && !local => COLOR,
                _ => {
                    return Err(format!(
                        "unsupported {name} stage on this solid. Place color on the final part"
                    ))
                }
            };
            insert(
                &mut fields,
                name,
                fields::placement(
                    &field,
                    &split(
                        if name == COLOR.name {
                            raw.trim().strip_prefix('#').unwrap_or(raw)
                        } else {
                            raw
                        },
                        ',',
                    )?,
                    vars,
                    |v| math::length(v, vars),
                )?,
            )?;
        }
    }
    let profile = if let Some((op, cutter, end, width)) = finish {
        if op == "fillet" {
            Profile::Filleted {
                steps: inputs,
                cutter,
                end,
                radius: width,
            }
        } else {
            Profile::Chamfered {
                steps: inputs,
                cutter,
                end,
                width,
            }
        }
    } else if combined {
        Profile::Compose(inputs)
    } else {
        let p = assembly::Recipe::new(&format!("{label}={first}"), vars, &[], true)?.bind(&[])?;
        match p.profile {
            Profile::Plate { .. } | Profile::Cylinder { .. } | Profile::Extrude { .. } => p.profile,
            _ => return Err("use a box, extrude, cylinder or combine for a solid".into()),
        }
    };
    let Operation::Part(p) = part(&fields, profile) else {
        unreachable!()
    };
    let angles = fields.get(ROTATE.name).map_or([0; 3], |v| v.rotation);
    Ok((p, angles, count))
}
