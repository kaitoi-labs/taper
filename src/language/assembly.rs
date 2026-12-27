//! Compile each member against the same operation table as a block. Bind once
//! per distinct argument tuple. Site count never multiplies the member recipes.
use super::{math::Formula, *};
use std::sync::Arc;

pub(super) const OVERRIDE: &str = "override <instances>.<key>.<member> { color #RRGGBB }";
pub(super) fn layout_guide() -> String {
    use crate::turn::prism::{MAX_BORES, MAX_TOOLS};
    format!("layout pins = {{a:(-pitch,0mm),b:(pitch,2mm)}} shares local XY. Use instances posts = Pin(d) at @pins(z) or @pins(dx,dy,z) and |> holes = cutCylinder(low,high,@pins,d) or joinCylinder. Each tool counts separately, named holes_a, holes_b. Up to {MAX_TOOLS} general prisms or {MAX_BORES} separate cutCylinder through-holes inside a plain cylinder or box. See example screen.\n")
}
pub(super) const SYNTAX: &str = "Fields with named lengths accept positional values or all labels in any order, such as wall:3mm, base:4mm.\npart <name> = <constructor> [|> at(x,y,z)] [|> color(#RRGGBB)]
component <name>(<parameters>) { // one local member per line
  <member> = <constructor> [|> at(x,y,z)] [|> color(ink)]
}
Parameters used in color(ink) accept #RRGGBB. Other parameters are lengths.
Use color(#8899AA) for a literal, with six hexadecimal digits and no quotes. Six bare hex digits always mean a literal.
instances <name> = <component>(<arguments>) [grouped] at <placement>
grouped gives each key a shared parent and pivot at its placement
placement: {key:(x,y,z), ...} or row name or (x,y,z) with key origin
placement: [(x,y,z) for i in range(n)] or [(x,y,z) for i in [2,5,1]]
placement: ring(z,7) rotates the entire component about local x, y or z at equal intervals. Offset its members from the axis. Keys i0 to i6 have their own frames.
integer domain keys are i2, i5, i1 independent of order
edit <instances>.at, <instances>.<key>.at for explicit sites, <instances>.args or <instances>.<key>.<member>.color (inherit clears)
";

pub(super) fn inside(text: &str, left: char, right: char) -> Result<&str> {
    text.trim()
        .strip_prefix(left)
        .and_then(|s| s.strip_suffix(right))
        .ok_or_else(|| format!("expected {left}...{right}"))
}
pub(super) fn call(s: &str) -> Result<(&str, &str)> {
    let n = s.find('(').ok_or("expected a call")?;
    let name = s[..n].trim();
    id(name)?;
    Ok((name, inside(&s[n..], '(', ')')?))
}
pub(super) fn params(head: &str) -> Result<Vec<String>> {
    let names = split(inside(head, '(', ')')?, ',')?;
    if names.len() > 32 || names.iter().collect::<BTreeSet<_>>().len() != names.len() {
        return Err("expected up to 32 distinct parameters".into());
    }
    names.into_iter().map(id).collect()
}
pub(super) struct Recipe {
    name: String,
    op: &'static Spec,
    fields: Args,
    color_arg: Option<usize>,
    wall: BTreeMap<String, (&'static str, profiles::Binding)>,
    formulas: Vec<(&'static str, usize, profiles::Binding)>,
}
impl Recipe {
    pub fn new(text: &str, vars: &Vars, params: &[String], local: bool) -> Result<Self> {
        let (label, body) = text.split_once('=').ok_or("expected member = shape")?;
        if local && label.split_whitespace().next() == Some("part") && label.trim() != "part" {
            return Err("inside a component, omit 'part' and write member = shape".into());
        }
        let name = id(label.trim())?;
        let mut stages = body.split("|>").map(str::trim);
        let (shape, values) = call(stages.next().unwrap())?;
        if local && matches!(shape, "rib" | "groove") {
            return Err("rib and groove need a standalone host outside a component".into());
        }
        let (op, keys) = OPS
            .iter()
            .find_map(|op| {
                let (constructor, keys) = op.constructor?;
                (constructor == shape).then_some((op, keys))
            })
            .ok_or_else(|| {
                let owners = OPS
                    .iter()
                    .filter_map(|op| {
                        let (name, keys) = op.constructor?;
                        (op.field(shape).is_ok() && !keys.contains(&shape)).then_some(name)
                    })
                    .collect::<Vec<_>>();
                if owners.is_empty() {
                    format!("unknown constructor {shape}")
                } else {
                    format!(
                        "{shape} is a stage. Append |> {shape}(...) to a {} part",
                        owners.join(" or ")
                    )
                }
            })?;
        let mut recipe = Self {
            name,
            op,
            fields: Args::new(),
            color_arg: None,
            wall: BTreeMap::new(),
            formulas: vec![],
        };
        let mut inputs = split(values, ',')?;
        let mut offset = 0;
        let mut add = |field: &'static Field, words: &mut [&str]| -> Result<()> {
            let k = field.name;
            if local && matches!(k, "on" | "tint" | "bore" | "socket") {
                return Err(format!(
                    "local member {} cannot reference an external row via {k}",
                    recipe.name
                ));
            }
            if let [word] = words {
                if k == COLOR.name && !hex_color(word) {
                    if let Some(i) = params.iter().position(|p| p == *word) {
                        insert(&mut recipe.fields, k, Value::default())?;
                        recipe.color_arg = Some(i);
                        return Ok(());
                    }
                }
            }
            for (word, kind) in words.iter_mut().zip(field.kinds) {
                if matches!(kind, Rgb) {
                    *word = word.strip_prefix('#').unwrap_or(word);
                }
            }
            let (value, exprs) = profiles::bind(field, words, vars, Some(params))?;
            let start = insert(&mut recipe.fields, k, value)?;
            if !exprs.is_empty() {
                recipe.formulas.push((k, start, exprs))
            }
            Ok(())
        };
        for key in keys {
            let f = op.field(key)?;
            let end = if matches!(f.kinds, [Points] | [Extrusion] | [Space] | [Trace]) {
                inputs.len()
            } else {
                offset + f.kinds.len()
            };
            add(
                f,
                inputs
                    .get_mut(offset..end)
                    .ok_or("missing shape argument")?,
            )?;
            offset = end;
        }
        if offset != inputs.len() {
            return Err(format!("too many arguments for {shape}"));
        }
        for stage in stages {
            if let Some((key, expr)) = stage.split_once('=') {
                let key = key.trim();
                let (name, raw) = call(expr.trim())?;
                let mut field = [JOIN, PAD, CUT]
                    .into_iter()
                    .chain(PRISM_STAGES)
                    .find(|f| f.name == name)
                    .ok_or_else(|| format!("unknown named wall stage {name}"))?;
                field.kinds = &field.kinds[..field
                    .kinds
                    .iter()
                    .take_while(|k| !matches!(k, Optional(..)))
                    .count()];
                let mut insert_tool = |key: &str, exprs| -> Result<()> {
                    // Bound expansion here. The solid checks the full pattern after binding.
                    let (limit, kind) = if name == DRILL.name {
                        (crate::turn::prism::MAX_BORES, "through-holes")
                    } else {
                        (crate::turn::wall::MAX_FEATURES, "named wall operations")
                    };
                    if recipe.wall.len() >= limit {
                        return Err(format!("up to {limit} {kind} per part"));
                    }
                    if recipe
                        .wall
                        .insert(key.into(), (field.name, exprs))
                        .is_some()
                    {
                        return Err(format!("duplicate wall feature {key}"));
                    }
                    Ok(())
                };
                let words = split(raw, ',')?;
                match words.as_slice() {
                    [lo, hi, targets, d]
                        if (name == DRILL.name || name == BOSS.name)
                            && targets.starts_with('@') =>
                    {
                        id(key)?;
                        let centers = sites(&targets[1..], vars)?;
                        let tool = profiles::Binding::cylinders([lo, hi, d], vars, params)?;
                        for (site, center) in centers {
                            let member = id(&format!("{key}_{site}"))?;
                            insert_tool(&member, tool(*center))?;
                        }
                    }
                    _ => {
                        let (_, exprs) = profiles::bind(&field, &words, vars, Some(params))?;
                        insert_tool(key, exprs)?;
                    }
                }
                continue;
            }
            let (field, raw) = call(stage)?;
            if PRISM_STAGES.iter().any(|op| op.name == field) {
                return Err(format!("{field} requires a unique name on box, extrude, cylinder or revolve. Use |> feature = {field}(...)"));
            }
            let f = op.field(field)?;
            add(f, &mut split(raw, ',')?)?;
        }
        op.check(&recipe.name, &recipe.fields)?;
        Ok(recipe)
    }
    pub fn bind(&self, args: &[Argument]) -> Result<Part> {
        let mut fields = self.fields.clone();
        if let Some(i) = self.color_arg {
            let Argument::Color(rgb) = args[i] else {
                return Err(format!("{}.color: expected #RRGGBB", self.name));
            };
            fields.get_mut(COLOR.name).unwrap().color = rgb;
        }
        for (k, start, formulas) in &self.formulas {
            formulas
                .apply(fields.get_mut(*k).unwrap(), *start, args, k)
                .map_err(|e| format!("{}.{}: {e}", self.name, k))?;
        }
        let Operation::Part(mut p) = self.op.bind(fields)? else {
            unreachable!("part constructor")
        };
        if !self.wall.is_empty() {
            use crate::turn::{
                wall::{Action, Plan},
                Revolve, Section,
            };
            let values = |key: &str, exprs: &profiles::Binding| -> Result<Value> {
                let mut v = Value::default();
                exprs
                    .apply(&mut v, 0, args, key)
                    .map_err(|e| format!("{key}: {e}"))?;
                Ok(v)
            };
            if self
                .wall
                .values()
                .any(|(name, _)| PRISM_STAGES.iter().any(|f| f.name == *name))
            {
                let mut prisms = BTreeMap::new();
                for (key, (field, exprs)) in &self.wall {
                    if !PRISM_STAGES.iter().any(|f| f.name == *field) {
                        return Err("use only prism stages on this stock".into());
                    }
                    use crate::turn::Footprint;
                    let args = values(key, exprs)?;
                    let (heights, outline) = if *field == WEB.name {
                        let [low, high, x, y, width, radius] = args.array();
                        (
                            [low, high],
                            Footprint::Web {
                                end: [x, y],
                                width,
                                radius,
                            },
                        )
                    } else if *field == BOSS.name || *field == DRILL.name {
                        let [low, high, x, y, diameter] = args.array();
                        (
                            [low, high],
                            Footprint::Disk {
                                center: [x, y],
                                diameter,
                            },
                        )
                    } else {
                        let (h, p) = prism_input(&args, false);
                        (h, Footprint::Polygon(p))
                    };
                    prisms.insert(
                        key.clone(),
                        crate::turn::Prism {
                            add: *field == FUSE.name || *field == BOSS.name || *field == WEB.name,
                            heights,
                            outline,
                        },
                    );
                }
                use crate::turn::Blank;
                p.profile = match p.profile {
                    Profile::Cylinder { diameter, height } => Profile::Revolve(Revolve {
                        section: Section::Cylinder {
                            diameter,
                            height,
                            hollow: None,
                        },
                        round: Length::default(),
                        join: None,
                        radial: None,
                        prisms,
                    }),
                    Profile::Revolve(t) => Profile::Revolve(Revolve { prisms, ..t }),
                    Profile::Panel { stock, form, .. } => Profile::Panel {
                        stock,
                        form,
                        prisms,
                    },
                    Profile::Extrude { stock, .. } => Profile::Extrude { stock, prisms },
                    Profile::Plate {
                        size,
                        bevel,
                        bore: None,
                        socket: None,
                    } => Profile::Extrude {
                        stock: Blank::Box {
                            size,
                            bevel,
                            hollow: None,
                        },
                        prisms,
                    },
                    Profile::Shell(Plan {
                        width,
                        depth: Some(depth),
                        height,
                        hollow,
                        ..
                    }) => Profile::Extrude {
                        stock: Blank::Box {
                            size: [width, depth, height],
                            bevel: Length::default(),
                            hollow: Some(hollow),
                        },
                        prisms,
                    },
                    _ => return Err(
                        "prism stages require a box without row cuts, extrude, cylinder or revolve"
                            .into(),
                    ),
                };
                return Ok(p);
            }
            let mut plan = match p.profile {
                Profile::Shell(s) => s,
                Profile::Revolve(Revolve {
                    section:
                        Section::Cylinder {
                            diameter,
                            height,
                            hollow: Some(hollow),
                        },
                    join: None,
                    radial: None,
                    round,
                    prisms,
                }) if round == Length::default() && prisms.is_empty() => Plan {
                    width: diameter,
                    depth: None,
                    height,
                    hollow,
                    features: BTreeMap::new(),
                },
                _ => {
                    return Err(format!(
                        "{} needs a plain hollow cylinder or box for named wall features",
                        self.name
                    ))
                }
            };
            for (key, (field, exprs)) in &self.wall {
                let v = values(key, exprs)?;
                let op = if *field == JOIN.name {
                    Action::Grip(v.array())
                } else if *field == PAD.name {
                    Action::Pad(v.array())
                } else {
                    Action::Hole(v.array())
                };
                plan.features.insert(key.clone(), op);
            }
            p.profile = Profile::Shell(plan);
        }
        Ok(p)
    }
}

pub(super) fn invocation(text: &str) -> Result<(&str, &str, bool, &str)> {
    let (fun, site) = text
        .trim()
        .split_once(" at ")
        .ok_or("expected Component(...) at placement")?;
    let grouped = fun.trim_end().strip_suffix(" grouped");
    let (name, arguments) = call(grouped.unwrap_or(fun))?;
    Ok((name, arguments, grouped.is_some(), site.trim()))
}
fn xyz(text: &str, vars: &Vars, index: Option<&str>) -> Result<[Formula; 3]> {
    split(inside(text, '(', ')')?, ',')?
        .into_iter()
        .map(|s| Formula::compile(s, vars, &[], index))
        .collect::<Result<Vec<_>>>()?
        .try_into()
        .map_err(|_| "expected (x,y,z)".into())
}
fn site(key: String, f: &[Formula; 3], i: i64) -> Result<Site> {
    let at = |n: usize| f[n].value(&[], i).map_err(|e| format!("site {key}: {e}"));
    Ok(Site {
        at: [at(0)?, at(1)?, at(2)?],
        key,
    })
}
pub(super) fn entries(s: &str) -> Result<Vec<(&str, &str)>> {
    split(inside(s, '{', '}')?, ',')?
        .into_iter()
        .map(|pair| {
            let (key, pos) = pair.split_once(':').ok_or("expected key:position")?;
            Ok((key.trim(), pos.trim()))
        })
        .collect()
}
pub(super) type Layout = Vec<(String, [Length; 2])>;

pub(super) fn layout(body: &str, vars: &Vars) -> Result<Layout> {
    let points = entries(body.strip_prefix('=').ok_or("expected = before layout")?)?;
    if points.is_empty() || points.len() > MAX_INSTANCES {
        return Err(format!("expected 1..={MAX_INSTANCES} layout sites"));
    }
    let mut keys = BTreeSet::new();
    let mut out = Vec::with_capacity(points.len());
    for (key, pos) in points {
        if !keys.insert(key) {
            return Err(format!("duplicate layout key {key}"));
        }
        let xy = split(inside(pos, '(', ')')?, ',')?;
        let [x, y] = xy.as_slice() else {
            return Err(format!("expected {key}:(x,y) in layout"));
        };
        out.push((id(key)?, [math::length(x, vars)?, math::length(y, vars)?]));
    }
    Ok(out)
}

fn sites<'a>(name: &str, vars: &'a Vars) -> Result<&'a Layout> {
    vars.layouts
        .get(name)
        .ok_or_else(|| format!("unknown layout @{name}. Declare it before use"))
}

fn placement(s: &str, vars: &Vars) -> Result<Placement> {
    if let Some(at) = s.strip_prefix('@') {
        let (name, offset) = call(at)?;
        let delta = split(offset, ',')?;
        let (dx, dy, z) = match delta.as_slice() {
            [z] => (0, 0, math::length(z, vars)?),
            [x, y, z] => (
                math::length(x, vars)?.nm(),
                math::length(y, vars)?.nm(),
                math::length(z, vars)?,
            ),
            _ => return Err("use @layout(z) or @layout(dx,dy,z)".into()),
        };
        let mut points = Vec::new();
        for (key, [x, y]) in sites(name, vars)? {
            points.push(Site {
                key: key.clone(),
                at: [
                    Length::nanometres(x.nm() + dx)?,
                    Length::nanometres(y.nm() + dy)?,
                    z,
                ],
            });
        }
        return Ok(Placement::Sites(points));
    }
    if valid_name(s) {
        return Ok(Placement::Row(s.into()));
    }
    if s.starts_with("ring(") {
        let (_, args) = call(s)?;
        let hint = "expected ring(axis,count), for example ring(z,7)";
        let (axis, n) = args.split_once(',').ok_or(hint)?;
        let axis = ["x", "y", "z"]
            .iter()
            .position(|&a| a == axis.trim())
            .ok_or(hint)?;
        return Ok(Placement::Ring {
            axis,
            count: n.trim().parse().map_err(|_| hint)?,
        });
    }
    let mut sites = Vec::new();
    if s.starts_with('{') {
        for (k, p) in entries(s)? {
            if sites.len() >= MAX_INSTANCES {
                return Err("too many sites".into());
            }
            sites.push(site(id(k)?, &xyz(p, vars, None)?, 0)?);
        }
    } else if s.starts_with('[') {
        let (point, rule) = inside(s, '[', ']')?
            .split_once(" for ")
            .ok_or("use keyed positions or a comprehension with integer keys")?;
        let (var, domain) = rule.split_once(" in ").ok_or("expected for i in domain")?;
        let var = id(var.trim())?;
        let f = xyz(point, vars, Some(&var))?;
        for i in indices::<u32>(domain, MAX_INSTANCES)? {
            sites.push(site(format!("i{i}"), &f, i.into())?);
        }
    } else {
        sites.push(site("origin".into(), &xyz(s, vars, None)?, 0)?);
    }
    Ok(Placement::Sites(sites))
}

// Profiles can straddle zero. Site indices also become keys and stay unsigned.
pub(super) fn indices<T: std::str::FromStr + From<u16>>(
    domain: &str,
    limit: usize,
) -> Result<Vec<T>> {
    let overflow = || format!("index list exceeds {limit} entries");
    if domain.trim().starts_with('[') {
        let words = split(inside(domain, '[', ']')?, ',')?;
        if words.len() > limit {
            return Err(overflow());
        }
        words
            .into_iter()
            .map(|v| {
                v.trim()
                    .parse()
                    .map_err(|_| format!("invalid list index {v:?}"))
            })
            .collect()
    } else {
        let (function, n) = call(domain.trim())?;
        if function != "range" {
            return Err("expected range(n) or integer list".into());
        }
        let n = n
            .trim()
            .parse::<u16>()
            .map_err(|_| "expected an unsigned integer")?;
        if n as usize > limit {
            return Err(overflow());
        }
        Ok((0..n).map(T::from).collect())
    }
}
pub(super) fn appearance(s: &str) -> Result<(&str, Color)> {
    let (path, body) = s
        .split_once('{')
        .ok_or("expected override path { color RRGGBB }")?;
    let text = body.strip_suffix('}').ok_or("expected } after override")?;
    let words = text.split_whitespace().collect::<Vec<_>>();
    let ["color", rgb] = words.as_slice() else {
        return Err("expected color RRGGBB".into());
    };
    Ok((
        path.trim(),
        decode(
            &COLOR,
            &[rgb.strip_prefix('#').unwrap_or(rgb)],
            |_| unreachable!(),
        )?
        .color,
    ))
}

struct Definition {
    params: Vec<String>,
    members: Vec<Recipe>,
    colors: BTreeSet<usize>,
    bound: BTreeMap<Vec<Argument>, Arc<Component>>,
}
#[derive(Default)]
pub(super) struct Library {
    definitions: BTreeMap<String, Definition>,
    owners: BTreeMap<String, usize>,
    bound_count: usize,
    placed: usize,
    repeated: usize,
}
impl Library {
    pub fn each(
        &mut self,
        header: &str,
        lines: &mut std::slice::Iter<'_, edit::Statement>,
        line: &mut usize,
        vars: &Vars,
        names: &mut BTreeSet<String>,
        design: &mut Design,
    ) -> Result<()> {
        const LIMIT: usize = MAX_INSTANCES * 8;
        let hint = "expected each alias in collection {";
        let words: Vec<_> = header
            .strip_suffix('{')
            .ok_or(hint)?
            .split_whitespace()
            .collect();
        let [alias, "in", owner] = words.as_slice() else {
            return Err(hint.into());
        };
        if !valid_name(alias) || names.contains(*alias) {
            return Err(format!("invalid or shadowed alias {alias}"));
        }
        let idx = self
            .owners
            .get(*owner)
            .ok_or_else(|| format!("unknown collection {owner}"))?;
        let Operation::Instances(batch) = &design.features[*idx].op else {
            unreachable!()
        };
        let Placement::Sites(sites) = &batch.placement else {
            return Err(format!(
                "each requires keyed sites on {owner}, use explicit assertions for a row or ring"
            ));
        };
        let mut checks = Vec::new();
        loop {
            let stmt = lines.next().ok_or("each missing closing brace")?;
            *line = stmt.first;
            if stmt.code == "}" {
                break;
            }
            let (_, rest) = stmt
                .code
                .split_once(char::is_whitespace)
                .filter(|(op, _)| *op == dimension::ASSERT)
                .ok_or("each accepts only assertions")?;
            let eq = rest.find('=').ok_or("expected = after assertion name")?;
            let name = id(rest[..eq].trim())?;
            let rule = dimension::parse(dimension::ASSERT, &rest[eq..], vars)?;
            self.repeated += sites.len();
            if self.repeated > LIMIT {
                return Err(format!(
                    "too many repeated checks (limit {LIMIT} per design)"
                ));
            }
            checks.push((stmt.first, name, rule));
        }
        if checks.is_empty() || sites.is_empty() {
            return Err("empty each block or collection".into());
        }
        let mut expanded = Vec::with_capacity(sites.len() * checks.len());
        for site in sites {
            for (number, label, rule) in &checks {
                *line = *number;
                // The site identity is independent of order and of the member path.
                let name = format!("{owner}.{}:{label}", site.key);
                if !names.insert(name.clone()) {
                    return Err(format!("duplicate check {name}"));
                }
                let d = dimension::at_site(rule, alias, owner, &site.key, &batch.template)?;
                expanded.push(Feature {
                    name,
                    line: *number,
                    op: Operation::Dimension(d),
                });
            }
        }
        design.features.extend(expanded);
        Ok(())
    }

    pub fn define(
        &mut self,
        name: String,
        params: Vec<String>,
        members: Vec<Recipe>,
    ) -> Result<()> {
        let mut seen = BTreeSet::new();
        if members.is_empty() || members.iter().any(|r| !seen.insert(&r.name)) {
            return Err(format!("{name}: empty definition or duplicate member"));
        }
        self.definitions.insert(
            name,
            Definition {
                params,
                colors: members.iter().filter_map(|r| r.color_arg).collect(),
                members,
                bound: BTreeMap::new(),
            },
        );
        Ok(())
    }
    pub fn instantiate(
        &mut self,
        name: &str,
        body: &str,
        vars: &Vars,
        design: &Design,
    ) -> Result<Instances> {
        let (kind, raw, grouped, at) = invocation(
            body.strip_prefix('=')
                .ok_or("expected = before instance call")?,
        )?;
        let def = self
            .definitions
            .get_mut(kind)
            .ok_or_else(|| format!("unknown component {kind}"))?;
        let values = split(raw, ',')?;
        if values.len() != def.params.len() {
            return Err(format!("{kind} needs {} arguments", def.params.len()));
        }
        let mut args = Vec::with_capacity(values.len());
        for (i, text) in values.into_iter().enumerate() {
            let arg = if def.colors.contains(&i) {
                let rgb = text
                    .strip_prefix('#')
                    .filter(|s| hex_color(s))
                    .ok_or_else(|| format!("{kind}.{}: expected #RRGGBB", def.params[i]))?;
                Argument::Color(decode(&COLOR, &[rgb], |_| unreachable!())?.color)
            } else {
                Argument::Length(
                    math::length(text, vars)
                        .map_err(|e| format!("{kind}.{}: {e}", def.params[i]))?,
                )
            };
            args.push(arg);
        }
        let template = if let Some(t) = def.bound.get(&args) {
            Arc::clone(t)
        } else {
            self.bound_count += def.members.len();
            if self.bound_count > MAX_INSTANCES {
                return Err("too many component specializations".into());
            }
            let members = def
                .members
                .iter()
                .map(|r| Ok((r.name.clone(), r.bind(&args)?)))
                .collect::<Result<_>>()?;
            let template = Arc::new(Component {
                name: kind.into(),
                arguments: args.clone(),
                members,
            });
            def.bound.insert(args, template.clone());
            template
        };
        let placement = placement(at, vars)?;
        // Charge the minimum for a row here. The scene resolves the actual
        // row length, including forward references, against the same cap.
        let sites = match &placement {
            Placement::Sites(v) => v.len(),
            Placement::Row(_) => 2,
            Placement::Ring { count, .. } => *count,
        };
        if sites == 0 || sites > (MAX_INSTANCES - self.placed) / template.members.len() {
            return Err(format!(
                "{name}: require 1..={MAX_INSTANCES} solids per scene"
            ));
        }
        self.placed += sites * template.members.len();
        self.owners.insert(name.to_owned(), design.features.len());
        Ok(Instances {
            template,
            grouped: grouped || matches!(placement, Placement::Ring { .. }),
            placement,
            colors: BTreeMap::new(),
        })
    }
    pub fn override_color(&self, text: &str, d: &mut Design) -> Result<()> {
        let hint = |reason: &str| {
            let path = text.split('{').next().unwrap_or_default().trim();
            let owner = path.split('.').next().unwrap_or_default();
            let mut detail = format!("{reason}. Use {OVERRIDE}");
            if let Some(&i) = self.owners.get(owner) {
                if let Operation::Instances(inst) = &d.features[i].op {
                    let members = inst
                        .template
                        .members
                        .iter()
                        .take(6)
                        .map(|(m, _)| m.as_str())
                        .collect::<Vec<_>>();
                    detail.push_str(&format!(". Select a member of {owner} such as {}. Component arguments are set on the instances call",members.join(", ")));
                }
            }
            detail
        };
        let (path, color) = appearance(text).map_err(|e| hint(&e))?;
        let parts = path.split('.').collect::<Vec<_>>();
        let [name, site, member] = parts.as_slice() else {
            return Err(hint("expected instances.key.member"));
        };
        let i = *self
            .owners
            .get(*name)
            .ok_or_else(|| format!("unknown instances {name}"))?;
        let Operation::Instances(inst) = &mut d.features[i].op else {
            unreachable!()
        };
        if inst
            .colors
            .insert((id(site)?, id(member)?), color)
            .is_some()
        {
            return Err(format!("duplicate override {path}"));
        }
        Ok(())
    }
}
