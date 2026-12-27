//! Decode field values shared by block syntax and expressions.
use super::*;

pub(super) fn rotation_angle(token: &str, vars: &Vars) -> Result<i32> {
    let (sign, s) = token.strip_prefix('-').map_or((1, token), |v| (-1, v));
    if let Some(v) = vars.angles.get(s) {
        return Ok(sign * v);
    }
    let raw = (if sign > 0 {
        s.strip_prefix('+').unwrap_or(s)
    } else {
        s
    })
    .strip_suffix("deg")
    .ok_or_else(|| format!("expected an angle parameter or degrees, e.g. -12.5deg, got {token}"))?;
    let n = decimal(raw, 3, token)
        .map_err(|_| format!("invalid angle {token}. Use a multiple of 0.001deg"))?;
    if n > 720000 {
        return Err("angle outside ±720deg".into());
    }
    Ok(sign * n as i32)
}
pub(super) fn placement(
    field: &Field,
    words: &[&str],
    vars: &Vars,
    mut length: impl FnMut(&str) -> Result<Length>,
) -> Result<Value> {
    if matches!(field.kinds, [Trace]) {
        if !(2..=32).contains(&words.len()) {
            return Err("surface trace needs 2 to 32 (angle,z) points".into());
        }
        let mut v = Value::default();
        for w in words {
            let pair = w
                .strip_prefix('(')
                .and_then(|s| s.strip_suffix(')'))
                .ok_or("expected (angle,z), e.g. (-45deg,8mm)")?;
            let coords = split(pair, ',')?;
            let [a, z] = coords.as_slice() else {
                return Err("expected (angle,z)".into());
            };
            v.turns.push(rotation_angle(a, vars)?);
            v.dims.push(length(z)?);
        }
        return Ok(v);
    }
    if field.name == "wall" && matches!(field.kinds, [Id, Angle, Dim]) {
        let [host, angle, z] = words else {
            return Err("wall expects a host, angle and local height".into());
        };
        return Ok(Value {
            ids: vec![id(host)?],
            turns: vec![rotation_angle(angle, vars)?],
            dims: vec![length(z)?],
            ..Default::default()
        });
    }
    if field.name != "rotate" {
        return decode(field, words, length);
    }
    let [x, y, z] = words else {
        return Err("rotate expects three angles, e.g. 0deg 0deg 17.5deg".into());
    };
    Ok(Value {
        rotation: [
            rotation_angle(x, vars)?,
            rotation_angle(y, vars)?,
            rotation_angle(z, vars)?,
        ],
        ..Default::default()
    })
}

pub(super) fn decode(
    f: &Field,
    words: &[&str],
    mut length: impl FnMut(&str) -> Result<Length>,
) -> Result<Value> {
    let mut v = Value::default();
    if matches!(f.kinds, [Space]) {
        if f.name == "levels" {
            if !(2..=crate::turn::MAX_POINTS).contains(&words.len()) {
                return Err("loft expects 2 to 64 (width,depth,z) levels".into());
            }
        } else if f.name == "leads" {
            if !matches!(words.len(), 2 | 4) {
                return Err(
                    "leads expects two terminal points or (start, start control, end control, end)"
                        .into(),
                );
            }
        } else {
            path_count(f.name, words.len())?;
        }
        for word in words {
            let xyz = word
                .strip_prefix('(')
                .and_then(|s| s.strip_suffix(')'))
                .ok_or("expected (x,y,z)")?;
            let coordinates = split(xyz, ',')?;
            if coordinates.len() != 3 {
                return Err("expected (x,y,z)".into());
            }
            for c in coordinates {
                v.dims.push(length(c)?)
            }
        }
        return Ok(v);
    }
    if matches!(f.kinds, [Points] | [Extrusion]) {
        let prism = matches!(f.kinds, [Extrusion]);
        let words = if prism {
            let max = if f.name == EXTRUDE.name {
                crate::turn::prism::MAX_STOCK
            } else {
                crate::turn::prism::MAX_CORNERS
            };
            if !(4..=max + 2).contains(&words.len()) {
                return Err(format!(
                    "{} expects two heights and 2 to {max} XY pairs",
                    f.name
                ));
            }
            v.dims.extend([length(words[0])?, length(words[1])?]);
            &words[2..]
        } else {
            words
        };
        let profile = f.name == PROFILE.name;
        let solid = profile && words.first() == Some(&SOLID);
        let words = &words[usize::from(solid)..];
        let mm = profile && words.first() == Some(&MILLIMETRES);
        let words = &words[usize::from(mm)..];
        v.increments = profile && words.first() == Some(&STEPS);
        let words = &words[usize::from(v.increments)..];
        let min = if solid || f.name == "centers" { 2 } else { 3 };
        let max = if f.name == "outline" {
            crate::sweep::route::MAX_CORNERS
        } else {
            crate::turn::MAX_POINTS - if solid { 2 } else { 0 }
        };
        if !prism && !(min..=max).contains(&words.len()) {
            return Err(format!(
                "{} expects {min} to {max} coordinate pairs, got {}",
                f.name,
                words.len()
            ));
        }
        let expected = if prism {
            "(x,y), for example (-1mm,-4mm),(1mm,4mm)"
        } else if matches!(f.name, "outline" | "centers") {
            "(x,y)"
        } else if profile {
            "(radius,height)"
        } else {
            "(x,z)"
        };
        let mut coordinate = |s: &str| {
            if mm
                && s.strip_prefix('-')
                    .unwrap_or(s)
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b == b'.')
            {
                length(&format!("{s}{MILLIMETRES}"))
            } else {
                length(s)
            }
        };
        for (i, word) in words.iter().enumerate() {
            let invalid = || format!("{} point {} expected {expected}, got {word}", f.name, i + 1);
            let pair = word
                .strip_prefix('(')
                .and_then(|s| s.strip_suffix(')'))
                .ok_or_else(invalid)?;
            let fields = split(pair, ',')?;
            if fields.len() != 2 {
                return Err(invalid());
            }
            // Compile the endpoint heights through the same path as the
            // authored pairs so parameter edits keep the caps horizontal.
            let cap = if v.increments { "0mm" } else { fields[1] };
            let mut z = fields[1];
            if solid && i == 0 {
                v.dims.extend([coordinate("0mm")?, coordinate(z)?]);
                z = cap;
            }
            v.dims.extend([coordinate(fields[0])?, coordinate(z)?]);
            if solid && i + 1 == words.len() {
                v.dims.extend([coordinate("0mm")?, coordinate(cap)?]);
            }
        }
        return Ok(v);
    }
    if matches!(f.kinds, [Paths] | [Members]) {
        for &word in words {
            let word = if let Some((path, width)) = word.split_once(':') {
                if !matches!(f.kinds, [Members]) {
                    return Err("only cast members take blend widths".into());
                }
                v.member_blends.insert(path.into(), length(width)?);
                path
            } else {
                word
            };
            for key in word.split('.') {
                id(key)?;
            }
            v.ids.push(word.to_string());
        }
        return Ok(v);
    }
    if matches!(f.kinds, [Keys]) {
        v.ids = words.iter().map(|s| id(s)).collect::<Result<_>>()?;
        return Ok(v);
    }
    if words.len() > f.kinds.len()
        || f.kinds[words.len()..]
            .iter()
            .any(|k| !matches!(k, Optional(..)))
    {
        let required = f
            .kinds
            .iter()
            .filter(|k| !matches!(k, Optional(..)))
            .count();
        if required < f.kinds.len() {
            return Err(format!(
                "{} expects {required} to {} arguments",
                f.name,
                f.kinds.len()
            ));
        }
        return Err(format!("{} expects {} values", f.name, f.kinds.len()));
    }
    // Named arguments are put in signature order before compiling formulas.
    // A call uses either all labels or none.
    let named =
        f.kinds.first().and_then(|k| k.label()).is_some() && words.iter().any(|w| w.contains(':'));
    let mut values = BTreeMap::new();
    if named {
        for word in words {
            let (name, value) = word
                .split_once(':')
                .ok_or("use all argument labels or none")?;
            let name = name.trim();
            if !f.kinds.iter().any(|k| k.label() == Some(name)) {
                return Err(format!("unknown {} argument {name}", f.name));
            }
            if values.insert(name, value.trim()).is_some() {
                return Err(format!("duplicate {} argument {name}", f.name));
            }
        }
    }
    let mut counts = v.counts.iter_mut();
    for (i, k) in f.kinds.iter().enumerate() {
        let raw = if named {
            k.label().and_then(|n| values.get(n).copied())
        } else {
            words.get(i).copied()
        };
        let s = match (raw, k) {
            (Some(value), _) => value,
            (None, Optional(_, default, _)) => *default,
            _ => {
                return Err(format!(
                    "missing {} argument {}",
                    f.name,
                    k.label().unwrap_or("value")
                ))
            }
        };
        match k {
            Count => {
                *counts.next().ok_or("too many integer arguments")? =
                    s.parse().map_err(|_| "expected an unsigned integer")?;
            }
            Angle | NamedAngle(_) | Optional(_, _, KindUnit::Rotation) => {
                v.angles.push(crate::design::checked_degrees(
                    s.strip_suffix("deg")
                        .and_then(|d| d.parse::<i16>().ok())
                        .ok_or("expected integer degrees with a deg suffix")?,
                )?)
            }
            SheetFair if s == "fit" => {
                v.flag = true;
                v.fit = true;
            }
            Flag | SheetFair => {
                v.flag = match s {
                    "yes" => true,
                    "no" => false,
                    _ if matches!(k, SheetFair) => return Err("expected yes, no or fit".into()),
                    _ => return Err("expected yes or no".into()),
                }
            }
            Id => v.ids.push(id(s)?),
            Dim | Named(_) | Optional(_, _, KindUnit::Length) => v.dims.push(length(s)?),
            Points | Extrusion | Space | Trace => unreachable!(),
            Pin | EdgeName => {
                let names = s.split('.').map(id).collect::<Result<Vec<_>>>()?;
                if names.len() > 2 {
                    return Err(if matches!(k, EdgeName) {
                        "use corner or tool.corner for a fillet"
                    } else {
                        "use a part or instances.member for pins"
                    }
                    .into());
                }
                v.ids.push(names.join("."));
            }
            Rgb => {
                if !hex_color(s) {
                    return Err("expected six hex digits for color, e.g. color(#8899AA) without quotes. Use a declared color parameter only inside its component".into());
                }
                for i in 0..3 {
                    v.color[i] =
                        u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|_| "bad color")?
                }
            }
            Keys | Paths | Members => unreachable!(),
        }
    }
    Ok(v)
}

pub(super) fn path_count(name: &str, n: usize) -> Result<()> {
    if name == "knots" {
        if !(2..=crate::sweep::rail::MAX_KNOTS).contains(&n) {
            return Err(format!(
                "spline needs 2 to {} points",
                crate::sweep::rail::MAX_KNOTS
            ));
        }
    } else if !(4..=crate::sweep::rail::MAX_POLES).contains(&n) || !(n - 1).is_multiple_of(3) {
        return Err("expected four control points plus three per continuation".into());
    }
    Ok(())
}
