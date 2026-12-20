//! Presentation rules are applied once, after all instance overrides.
use super::*;
pub(super) const NAME: &str = "finish";
pub(super) const GUIDE:&str="
finish <name> = surface(metallic,roughness,crease) [|> planes] [|> ior(index)] [|> gradient(axis,#low,#high) [|> stop(percent,#rgb)]... [|> wave(periods,amplitude)]] [|> texture(pattern,axes,repeat)] [|> effect(percent)] on #RRGGBB [#RRGGBB ...]
Use whole percentages 0..100 and whole degrees 0..90 (0 flat). Use * for the scene default. Exact colors win.
Use planes on machined panels to keep reflections flat beside narrow bevels. Texture repeats weave, brush or grain over xy, xz, yz or box (nearest plane per face) in local coordinates, e.g. texture(weave,xz,12mm). GLB only.
Use gradient(z,#18364D,#77BABB) to replace the selected base color from local minimum to maximum x, y or z in linear light. Each part restarts the ramp. GLB and preview only. Add up to six increasing stop positions strictly inside 0..100. Optional wave(8,5) moves the ramp up and down eight times around the local bounding box center, by 5% of the axial span. Use 1..64 periods, 1..100 amplitude. Colors interpolate between mesh vertices. Place rows at sharp changes.
Set the nonmetal index of refraction with ior(1.46), from 1 to 3 in thousandths. Default 1.5.\nChoose at most one effect. glass(92) transmits through a nonmetal, opacity(40) alpha blends, glow(80) emits the base color and coat(70) adds clear lacquer. GLB and preview only.
";

pub(super) fn parse(body: &str) -> Result<Operation> {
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
                axes: match axes.trim() {
                    "xy" => Some([0, 1]),
                    "xz" => Some([0, 2]),
                    "yz" => Some([1, 2]),
                    "box" => None,
                    _ => return Err(GUIDE.into()),
                },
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
