//! Outline alphabets. Labels lower to ordinary named extrusions, one per
//! glyph island, with through cuts for counters. No external fonts.
mod dial;
mod line;
mod panel;
mod sans;
use super::*;
use crate::turn::{Blank, Footprint, Prism};
use line::{Line, Loops};

pub(super) const GUIDE:&str="label badge = text(\"Caps Lock\",2.4mm,0.05mm) |> style(sans) |> weight(700) |> align(left) |> at(-9mm,3mm,10mm) |> color(#222222)
Text stands on the XY plane, rises along +Z and reads from above. Height is the capital height, centered on the placement. Use |> style(sans) for printed words and legends: smooth curves, true lowercase, natural letter widths and all ASCII punctuation plus ° – — ⌘. Add |> weight(300 to 700), default 500, |> align(left, center or right) for the edge of the ink, and |> track(0.1mm) for extra space between letters. Quoted text may hold any punctuation, e.g. text(\"{ [\",3mm,0.05mm). A quote followed by a comma or ) ends it.
The other styles place letters on a fixed center pitch, the optional fourth argument of text. No style: square capitals, pitch over 3/4 height, default height. style(panel): square 5x7 strokes with lowercase. style(matrix): the same for digital displays with a slashed zero, lowercase, colon, underscore and °, default pitch 6/7 height. style(dial): condensed capitals, precision numerals and °, pitch over 0.6 height, default 0.72. They have letters, digits, spaces, dot, dash, plus and slash.
Any style takes up to 48 characters. Add |> skin(...) with the same rows as the curved surface below to print on it. The grid keeps the coordinates of at. Add |> arc(30mm) to follow the top of a circle clockwise. The length is the radius to the character centers. The label placement is the center of the circle. Use |> glyph(\"e\",@outer,@counter) to replace each literal e. Supply local XY profiles centered at the letter in actual lengths. Both the outline and counters accept profile calls such as @oval(2mm,3mm). Repeat glyph for an island such as a dot. Rotate a group to mount a label on another face. Labels are separate solids.
";

// Each pair of digits is XY on a 6 by 8 grid. A space starts a counter.
fn glyph(c: char) -> Result<&'static str> {
    Ok(match c {
        'A' => "0028486050422210 234337",
        'B' => "000858676554636150 11515313 15555717",
        'C' => "10010718586766565717115152626150",
        'D' => "000848666240 114152564717",
        'E' => "006061111454551517676808",
        'F' => "00101454551517676808",
        'G' => "100107185867665657171151533334646150",
        'H' => "001014545060685855151808",
        'I' => "105051414757581817272111",
        'J' => "10010212115158686150",
        'K' => "001013245060356858141808",
        'L' => "006061111808",
        'M' => "001016335650606858351808",
        'N' => "00101650606858521808",
        'O' => "1050616758180701 11515717",
        'P' => "0010135364675808 14545717",
        'Q' => "106051626758180701 11413243525717",
        'R' => "001013335060435364675808 14545717",
        'S' => "00506163541417676818070413535101",
        'T' => "2040476768080727",
        'U' => "10506168585111180801",
        'V' => "20406858311808",
        'W' => "001033506068585235121808",
        'X' => "001034506044685835180824",
        'Y' => "204044685835180824",
        'Z' => "00606111676808075701",
        '0' => "1050616758180701 11515717",
        '1' => "10505141483816263111",
        '2' => "006061111353646758080757541403",
        '3' => "0050616354656758080757552524535101",
        '4' => "4050526263535848030242 134347",
        '5' => "0050616354141767680803535101",
        '6' => "1050616354141768180701 11515313",
        '7' => "203068080757",
        '8' => "1050616354656758180705140301 11515313 15555717",
        '9' => "005061675818070514545101 15555717",
        '-' => "03636404",
        '+' => "232030336364343727240403",
        '.' => "20404222",
        '/' => "00106858",
        _ => return Err(format!("unsupported label character {c:?}")),
    })
}
pub(super) fn parse(body: &str, vars: &Vars) -> Result<Instances> {
    let mut stages = body
        .strip_prefix('=')
        .ok_or("expected = text(...)")?
        .split("|>")
        .map(str::trim);
    let (kind, args) = assembly::call(stages.next().unwrap())?;
    let words = split(args, ',')?;

    if kind != "text" || !(3..=4).contains(&words.len()) {
        return Err("expected text(quoted string, height, depth, optional pitch)".into());
    }
    let text = edit::reveal(assembly::inside(words[0], '"', '"')?);
    let count = text.chars().count() as i64;
    let stages: Vec<_> = stages.map(assembly::call).collect::<Result<_>>()?;
    let sans = stages
        .iter()
        .any(|(k, v)| *k == "style" && v.trim() == "sans");
    if text.trim().is_empty()
        || count > 48
        || !sans && text.chars().any(|c| !c.is_ascii() && c != '°')
    {
        return Err(
            "label needs 1 to 48 visible ASCII characters or spaces (° on a dial or matrix)".into(),
        );
    }
    let dim = |s: &str| math::length(s, vars);
    let h = dim(words[1])?.nm();
    let depth = dim(words[2])?;
    let mut opts = Args::new();
    let mut style = None;
    let mut arc = None;
    let mut shapes = BTreeMap::<char, Vec<_>>::new();
    let mut pieces = 0;
    let mut weight = None;
    let mut align = None;
    let mut track = None;
    let mut skin = None;
    for (key, raw) in stages {
        let f = match key {
            "style"
                if style.is_none()
                    && matches!(raw.trim(), "sans" | "panel" | "dial" | "matrix") =>
            {
                style = Some(raw.trim());
                continue;
            }
            "weight" | "align" | "track" if !sans => {
                return Err(format!("{key} needs style(sans)"));
            }
            "weight" if weight.is_none() => {
                let v = raw.trim().parse::<u32>();
                let v = v.ok().filter(|v| (300..=700).contains(v));
                weight = Some(v.ok_or("weight needs a whole number from 300 to 700")?);
                continue;
            }
            "align" if align.is_none() => {
                align = Some(match raw.trim() {
                    "left" => 0,
                    "center" => 1,
                    "right" => 2,
                    _ => return Err("align needs left, center or right".into()),
                });
                continue;
            }
            "track" if track.is_none() => {
                track = Some(dim(raw.trim())?.nm());
                continue;
            }
            "arc" if arc.is_none() => {
                arc = Some(dim(raw.trim())?.nm());
                continue;
            }
            "skin" if skin.is_none() => {
                let grid = profiles::bind(&operations::SKIN, &split(raw, ',')?, vars, None)?.0;
                if grid.rings.is_empty() {
                    return Err("skin needs (y,@row) pairs".into());
                }
                skin = Some(grid);
                continue;
            }
            "glyph" => {
                let paths = split(raw, ',')?;
                if !(2..=4).contains(&paths.len()) {
                    return Err(
                        "glyph needs a character, an outer profile and up to two counters".into(),
                    );
                }
                let letter = edit::reveal(assembly::inside(paths[0], '"', '"')?);
                if letter.chars().count() != 1 || letter == " " || !text.contains(&*letter) {
                    return Err(
                        "glyph needs one visible character from the exact label text".into(),
                    );
                }
                pieces += 1;
                if pieces > 48 {
                    return Err("at most 48 custom glyph islands per label".into());
                }
                let mut loops = vec![];
                for path in &paths[1..] {
                    let name = path.strip_prefix('@').ok_or("expected @profile in glyph")?;
                    let xy = profiles::planar(name, vars)?;
                    if xy.len() < 6 {
                        return Err("each glyph loop needs at least three points".into());
                    }
                    loops.push(xy);
                }
                let entry = shapes.entry(letter.chars().next().unwrap()).or_default();
                if entry.contains(&loops) {
                    return Err("duplicate glyph island".into());
                }
                entry.push(loops);
                continue;
            }
            "at" => AT,
            "color" => COLOR,
            _ => {
                return Err("label supports at, color, style(sans, panel, dial or matrix), arc, skin and glyph, plus weight, align and track with style(sans)".into())
            }
        };
        let v = decode(
            &f,
            &split(
                if key == "color" {
                    raw.strip_prefix('#').unwrap_or(raw)
                } else {
                    raw
                },
                ',',
            )?,
            dim,
        )?;
        insert(&mut opts, key, v)?;
    }
    let zero = Length::default();
    let mut members = Vec::new();
    let origin: [Length; 3] = opts.get("at").map_or([zero; 3], Value::array);
    if skin.is_some() && arc.is_some() {
        return Err("a label follows skin or arc, not both".into());
    }
    let color = opts.get("color").map_or([32; 3], |v| v.color);
    let mut emit = |i: usize, j: usize, x: i64, mut loops: Vec<Vec<[Length; 2]>>| -> Result<()> {
        // Rigidly place each island and all its holes. Never bend
        // the outlines or recover a marking from a rendered texture.
        let at = if let Some(r) = arc {
            let (sin, cos) = (x as f64 / r as f64).sin_cos();
            let length = |n: f64| Length::nanometres(n.round() as i64);
            for p in loops.iter_mut().flatten() {
                let [a, b] = p.map(|v| v.nm() as f64);
                *p = [length(a * cos + b * sin)?, length(b * cos - a * sin)?];
            }
            [length(r as f64 * sin)?, length(r as f64 * cos)?, zero]
        } else {
            [Length::nanometres(x)?, zero, zero]
        };
        let stock = Blank::Polygon {
            heights: [zero, depth],
            outline: loops.remove(0),
        };
        let prisms = loops
            .into_iter()
            .enumerate()
            .map(|(k, p)| {
                (
                    format!("counter{k}"),
                    Prism {
                        add: false,
                        heights: [zero, depth],
                        outline: Footprint::Polygon(p),
                    },
                )
            })
            .collect();
        // The grid keeps its place on the surface. Each letter reads it from its own center.
        let profile = if let Some(grid) = &skin {
            let shift =
                |v: Length, k: usize| Length::nanometres(v.nm() - origin[k].nm() - at[k].nm());
            let rows = grid.dims.iter().zip(&grid.rings).map(|(y, row)| {
                let row = row.iter().map(|[x, z]| Ok([shift(*x, 0)?, *z]));
                Ok((shift(*y, 1)?, row.collect::<Result<_>>()?))
            });
            let form = crate::turn::Form {
                rows: rows.collect::<Result<_>>()?,
                datum: None,
                bowl: None,
                print: true,
            };
            Profile::Panel {
                stock,
                prisms,
                form,
            }
        } else {
            Profile::Extrude { stock, prisms }
        };
        let part = Part {
            profile,
            at,
            on: None,
            tint: None,
            color,
        };
        let name = if j == 0 {
            format!("glyph{i}")
        } else {
            format!("glyph{i}_island{j}")
        };
        members.push((name, part));
        Ok(())
    };
    let points = |p: &std::borrow::Cow<[Length]>| p.as_chunks::<2>().0.to_vec();
    let custom = |c: char| {
        shapes.get(&c).map(|paths| {
            let island = |loops: &Vec<_>| loops.iter().map(points).collect();
            paths.iter().map(island).collect::<Vec<Loops>>()
        })
    };
    if sans {
        if words.len() == 4 {
            return Err("style(sans) gives each letter its own width. Remove the fourth text argument, or use track(0.1mm) for extra space".into());
        }
        if h < 100_000 || depth.nm() < 1000 {
            return Err("style(sans) needs height >=0.1mm and depth >=1um".into());
        }
        let line = Line {
            height: h,
            weight: weight.unwrap_or(500),
            align: align.unwrap_or(1),
            track: track.unwrap_or(0),
            arc,
        };
        for letter in line.set(&text, custom)? {
            for (j, loops) in letter.islands.into_iter().enumerate() {
                emit(letter.index, j, letter.center, loops)?;
            }
        }
    } else {
        let dial = style == Some("dial");
        let matrix = style == Some("matrix");
        let panel = matrix || style == Some("panel");
        let pitch = if words.len() == 4 {
            dim(words[3])?.nm()
        } else if dial {
            h * 72 / 100
        } else if matrix {
            h * 6 / 7
        } else {
            h
        };
        let width = if dial { 3 * h / 5 } else { 3 * h / 4 };
        if h < 16000 || pitch <= width || depth.nm() < 1000 {
            return Err(format!(
                "label needs height >=16um and depth >=1um. For this height use pitch >= {:.6}mm",
                (width + 1) as f64 / 1e6
            ));
        }
        if let Some(r) = arc {
            let inner = (r - h / 2) as f64;
            let step = pitch as f64 / r as f64;
            if r <= h / 2
                || step * count as f64 > std::f64::consts::TAU
                || step <= 2. * (width as f64 / (2. * inner)).atan()
            {
                // atan(x) <= x gives a conservative radius that clears the
                // inner corners. The second bound keeps the run within one turn.
                let corners = h as f64 * pitch as f64 / (2. * (pitch - width) as f64);
                let wrap = pitch as f64 * count as f64 / std::f64::consts::TAU;
                let suggested = (corners.max(wrap) / 1000.).floor() + 1.;
                let mut detail=format!("arc needs room between characters within one turn. With this height and pitch, try radius {suggested}um or larger");
                // At the existing radius round the strict angular bound up
                // to a whole micrometre, then check the full run still fits.
                if inner > 0. {
                    let min_pitch =
                        (2. * r as f64 * (width as f64 / (2. * inner)).atan()).max(width as f64);
                    let um = (min_pitch / 1000.).floor() + 1.;
                    if um * 1000. * (count as f64) < std::f64::consts::TAU * r as f64 {
                        detail.push_str(&format!(
                            ". To keep this radius, set the fourth text argument to {um}um"
                        ));
                    }
                }
                return Err(detail);
            }
        }
        let ring = |path: &str, [w, y]: [i64; 2]| -> Result<Vec<[Length; 2]>> {
            path.as_bytes()
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| {
                    let centered = |v: u8, extent: i64| {
                        2 * i64::from((v as char).to_digit(36).unwrap()) - extent
                    };
                    let (width, scale) = if dial { (3 * h / 5, w) } else { (h, y) };
                    Ok([
                        Length::nanometres(centered(p[0], w) * width / (2 * scale))?,
                        Length::nanometres(centered(p[1], y) * h / (2 * y))?,
                    ])
                })
                .collect()
        };
        for (i, c) in text.chars().enumerate().filter(|(_, c)| *c != ' ') {
            let x = (2 * i as i64 + 1 - count) * pitch / 2;
            if let Some(islands) = custom(c) {
                for (j, loops) in islands.into_iter().enumerate() {
                    emit(i, j, x, loops)?;
                }
                continue;
            }
            let figure = match style {
                Some("dial") => dial::figure(c).map(|v| (v, [12, 20])),
                Some("matrix") => panel::figure(c).map(|v| (v, [10, 14])),
                _ => None,
            };
            let (encoded, grid) = if let Some(shape) = figure {
                shape
            } else if panel {
                (panel::glyph(c)?, [5, 7])
            } else {
                (glyph(c.to_ascii_uppercase())?, [6, 8])
            };
            for (j, shape) in encoded.split('|').enumerate() {
                let loops = shape.split_whitespace().map(|p| ring(p, grid));
                emit(i, j, x, loops.collect::<Result<_>>()?)?;
            }
        }
    }
    Ok(Instances {
        template: std::sync::Arc::new(Component {
            name: "Text".into(),
            arguments: vec![],
            members,
        }),
        placement: Placement::Sites(vec![Site {
            key: "line".into(),
            at: origin,
        }]),
        grouped: false,
        colors: BTreeMap::new(),
    })
}
