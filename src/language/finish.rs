//! Presentation rules are applied once, after all instance overrides.
use super::*;
pub(super) const NAME: &str = "finish";
pub(super) const GUIDE:&str="
finish <name> = surface(metallic,roughness,crease) [|> planes] [|> ior(index)] [|> gradient(axis,#low,#high) [|> stop(percent,#rgb)]... [|> wave(periods,amplitude)]] [|> texture(pattern,axes,repeat)] [|> effect(percent)] on #RRGGBB [#RRGGBB ...]
Use whole percentages 0..100 and whole degrees 0..90 (0 flat). Use * for the scene default. Exact colors win.
Use planes on machined panels to keep reflections flat beside narrow bevels. Texture repeats weave, brush or grain over xy, xz, yz or box (nearest plane per face) in local coordinates, e.g. texture(weave,xz,12mm). GLB only.
For an editable PBR tile use grain(xy,120mm,40mm), stamp(xz,5.68mm,5.26mm) or noise(yz,8mm,8mm) in place of texture. Choose xy, xz, yz or box. Optionally follow with seed(7), dyes(#271910,#BC8652), wear(20), relief(50) or scatter(35). Whole percentages, seed 0..65535. Dyes replace the base color. Use on part grip or on part dials.a.grip dials.b.grip for exact paths, which win over colors. Up to 16 distinct recipes.
Declare material name { on a line, one field = expression per line, then }. Set color, roughness, metallic, height or emission. Use rgb(r,g,b) or #RRGGBB for colors and emission, numbers in 0..1 for other outputs. Reference earlier fields by name.
Apply with |> material(name,xy,40mm,12mm) for repeating u,v on xy/xz/yz/box or |> material(name,object) for local x,y,z in mm, normals nx,ny,nz and approximate cavity,ridge masks. Optional seed and relief. Object maps use UV charts and cost one map set per distinct shape and recipe.
Optional detail(0.4mm) on its own line in a material targets three GLB texels across that feature. Repeats use 64..1024 px per axis, object maps 128..1024 px per side, up to 4194304 pixels across distinct layouts. Smaller features can blur at the cap. Omit for fixed sizes. Quick previews stay at 256 px.
Use + - * /, mm(length), abs sqrt floor fract clamp sin cos wave atan2 min max step, remap(lo,hi,t), smoothstep(lo,hi,t), mix(a,b,t), noise3(x,y,z), noise(n), cells(n) or edge(n). The last three take (a,b,n) for explicit coordinates. Period n is a whole literal 1..128. Up to 32 assignments and 96 operations per material.
Use gradient(z,#18364D,#77BABB) to replace the selected base color from local minimum to maximum x, y or z in linear light. Each part restarts the ramp. GLB and preview only. Add up to six increasing stop positions strictly inside 0..100. Optional wave(8,5) moves the ramp up and down eight times around the local bounding box center, by 5% of the axial span. Use 1..64 periods, 1..100 amplitude. Colors interpolate between mesh vertices. Place rows at sharp changes.
Set the nonmetal index of refraction with ior(1.46), from 1 to 3 in thousandths. Default 1.5.\nChoose at most one effect. glass(92) transmits through a nonmetal, opacity(40) alpha blends, glow(80) emits the base color, glow(80,4) multiplies it by 4 (whole multiplier 1..100) and coat(70) adds clear lacquer. GLB and preview only.
";

pub(super) fn parse(
    body: &str,
    vars: &Vars,
    materials: &BTreeMap<String, u8>,
) -> Result<Operation> {
    let (call, targets) = body
        .strip_prefix('=')
        .and_then(|s| s.split_once(" on "))
        .ok_or(GUIDE)?;
    use crate::design::{Effect, Pattern, Texture};
    let mut modifiers = call.split("|>");
    let call = modifiers.next().unwrap();
    let (name, values) = assembly::call(call.trim())?;
    let args = split(values, ',')?;
    if name != "surface" || args.len() != 3 {
        return Err(GUIDE.into());
    }
    let value = |x: &str| x.trim().parse::<u8>().map_err(|_| GUIDE);
    let color = |word: &str| {
        let rgb = word.trim().strip_prefix('#').ok_or(GUIDE)?;
        Ok::<_, String>(decode(&COLOR, &[rgb], |_| unreachable!())?.color)
    };
    let mut index = None;
    let mut surface = Finish {
        ior_milli: 1500,
        metallic: value(args[0])?,
        roughness: value(args[1])?,
        crease: value(args[2])?,
        planes: false,
        texture: None,
        gradient: None,
        effect: None,
    };
    let mut controls = BTreeSet::new();
    for item in modifiers.map(str::trim) {
        if item == "planes" && !surface.planes && surface.crease > 0 {
            surface.planes = true;
            continue;
        }
        let (name, x) = assembly::call(item)?;
        if name == "gradient" && surface.gradient.is_none() {
            let args = split(x, ',')?;
            let [axis, lo, hi] = args.as_slice() else {
                return Err(GUIDE.into());
            };
            surface.gradient = Some(crate::design::Gradient {
                axis: ["x", "y", "z"]
                    .iter()
                    .position(|&a| a == axis.trim())
                    .ok_or("gradient axis must be x, y or z")?,
                low: color(lo)?,
                high: color(hi)?,
                stops: Default::default(),
                wave: [0; 2],
            });
        } else if name == "stop" || name == "wave" {
            let g = surface
                .gradient
                .as_mut()
                .ok_or("use gradient before stop or wave")?;
            let args = split(x, ',')?;
            let [first, second] = args.as_slice() else {
                return Err(GUIDE.into());
            };
            if name == "stop" {
                let slot = g
                    .stops
                    .iter_mut()
                    .find(|s| s.0 == 0)
                    .ok_or("at most six gradient stops")?;
                let at = value(first)?;
                if at == 0 {
                    return Err("gradient stops must be inside 0..100".into());
                }
                *slot = (at, color(second)?);
            } else {
                if g.wave != [0; 2] {
                    return Err("only one wave per gradient".into());
                }
                g.wave = [value(first)?, value(second)?];
                if g.wave == [0; 2] {
                    return Err("use a positive wave count and amplitude".into());
                }
            }
        } else if matches!(name, "grain" | "stamp" | "noise" | "material")
            && surface.texture.is_none()
        {
            let args = split(x, ',')?;
            let (motif, args) = match name {
                "grain" => (Motif::Wood, args.as_slice()),
                "stamp" => (Motif::Stamp, args.as_slice()),
                "noise" => (Motif::Noise, args.as_slice()),
                _ => {
                    let [key, rest @ ..] = args.as_slice() else {
                        return Err(GUIDE.into());
                    };
                    let id = materials.get(key.trim()).ok_or_else(|| {
                        format!("unknown material {key}, define it before the finish")
                    })?;
                    if matches!(rest,[mode] if mode.trim()=="object") {
                        (Motif::Object(*id), rest)
                    } else {
                        (Motif::Field(*id), rest)
                    }
                }
            };
            let (axes, repeat, height) = if matches!(motif, Motif::Object(_)) {
                // Object-space coordinates are in millimeters. There is no tile period.
                let unit = Length::nanometres(1_000_000)?;
                (None, unit, unit)
            } else {
                let [plane, width, height] = args else {
                    return Err(GUIDE.into());
                };
                (
                    projection(plane)?,
                    math::length(width.trim(), vars)?.positive("tile width")?,
                    math::length(height.trim(), vars)?.positive("tile height")?,
                )
            };
            surface.texture = Some(Texture {
                axes,
                repeat,
                pattern: Pattern::Procedural(Recipe {
                    motif,
                    height,
                    seed: 0,
                    dyes: None,
                    wear: 0,
                    relief: 45,
                    scatter: 30,
                }),
            });
        } else if matches!(name, "seed" | "dyes" | "wear" | "relief" | "scatter") {
            let Some(Texture {
                pattern: Pattern::Procedural(recipe),
                ..
            }) = &mut surface.texture
            else {
                return Err(format!("use grain, stamp, noise or material before {name}"));
            };
            if matches!(recipe.motif, Motif::Field(_) | Motif::Object(_))
                && !matches!(name, "seed" | "relief")
            {
                return Err(format!(
                    "express {name} in the material block or use seed or relief"
                ));
            }
            if !controls.insert(name) {
                return Err(format!("duplicate {name}"));
            }
            match name {
                "dyes" => {
                    let args = split(x, ',')?;
                    let [a, b] = args.as_slice() else {
                        return Err("expected dyes(#RRGGBB,#RRGGBB)".into());
                    };
                    recipe.dyes = Some([color(a)?, color(b)?]);
                }
                "seed" => recipe.seed = x.trim().parse().map_err(|_| "seed must be 0..65535")?,
                "wear" => recipe.wear = value(x)?,
                "relief" => recipe.relief = value(x)?,
                _ => recipe.scatter = value(x)?,
            }
        } else if name == "texture" && surface.texture.is_none() {
            let args = split(x, ',')?;
            let [pattern, axes, repeat] = args.as_slice() else {
                return Err(GUIDE.into());
            };
            surface.texture = Some(Texture {
                pattern: match pattern.trim() {
                    "weave" => Pattern::Weave,
                    "brush" => Pattern::Brush,
                    "grain" => Pattern::Grain,
                    _ => return Err(GUIDE.into()),
                },
                axes: projection(axes)?,
                repeat: length_literal(repeat.trim())?.positive("tile size")?,
            });
        } else if name == "ior" && index.is_none() {
            let hint = "expected ior(1.46) from 1 to 3 in thousandths";
            let n = x.trim().parse::<f64>().map_err(|_| hint)?;
            let milli = (1000. * n).round() as u16;
            if !(1.0..=3.0).contains(&n) || f64::from(milli) / 1000. != n {
                return Err(hint.into());
            }
            index = Some(milli);
        } else if surface.effect.is_none() {
            if name == "glow" {
                if let Some((amount, strength)) = x.split_once(',') {
                    let strength = strength
                        .trim()
                        .parse::<u8>()
                        .ok()
                        .filter(|n| (1..=100).contains(n))
                        .ok_or("expected glow(percent, multiplier) with whole multiplier 1..100")?;
                    let effect = if strength == 1 {
                        Effect::Glow
                    } else {
                        Effect::BrightGlow(strength)
                    };
                    surface.effect = Some((effect, value(amount)?));
                    continue;
                }
            }
            let kind = match name {
                "glass" => Effect::Glass,
                "coat" => Effect::Coat,
                "glow" => Effect::Glow,
                "opacity" => Effect::Opacity,
                _ => return Err(GUIDE.into()),
            };
            surface.effect = Some((kind, value(x)?));
        } else {
            return Err(GUIDE.into());
        }
    }
    surface.ior_milli = index.unwrap_or(1500);
    let mut words = targets.split_whitespace();
    if words.next() == Some("part") {
        let paths = words.map(String::from).collect::<Vec<_>>();
        if paths.is_empty() {
            return Err("expected one or more part paths".into());
        }
        return Ok(Operation::PartFinish { surface, paths });
    }
    let mut colors = vec![];
    if targets.trim() != "*" {
        for word in targets.split_whitespace() {
            colors.push(color(word)?);
        }
        if colors.is_empty() {
            return Err(GUIDE.into());
        }
    }
    Ok(Operation::Finish { surface, colors })
}

fn projection(plane: &str) -> Result<Option<[usize; 2]>> {
    match plane.trim() {
        "xy" => Ok(Some([0, 1])),
        "xz" => Ok(Some([0, 2])),
        "yz" => Ok(Some([1, 2])),
        "box" => Ok(None),
        _ => Err("choose xy, xz, yz or box projection".into()),
    }
}
