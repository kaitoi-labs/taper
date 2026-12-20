//! A compact outline alphabet. Labels lower to ordinary named extrusions, one
//! per glyph island, with through cuts for counters. No external fonts.
mod dial;
mod panel;
use super::*;
use crate::turn::{Blank, Footprint, Prism};

pub(super) const GUIDE:&str="label badge = text(\"ABC 123\",6mm,0.3mm) |> style(matrix) |> at(0mm,0mm,10mm) |> color(#222222)
Text is centered in XY, rises along +Z, and reads from above. Height, depth and optional fourth argument (center pitch) are lengths. For the standard and panel styles, pitch defaults to height and must exceed 3/4 height. Up to 48 letters A-Z, digits, spaces, dot, dash, plus or slash. Lowercase folds to capitals by default. For digital labels start with |> style(matrix). Its joined 5x7 strokes, slashed zero and stepped digits use pitch 6/7 of height by default. Use pitch > 3/4 height. It supports lowercase, colon, underscore and °. Use |> style(panel) for a square unslashed zero. Use |> style(dial) for condensed capitals, precision numerals and ° with pitch > 0.6 height (default 0.72). Add |> arc(30mm) to follow the top of a circle clockwise. The length is the radius to the character centers. The label placement is the center of the circle. Use |> glyph(\"e\",@outer,@counter) to replace each literal e. Supply local XY profiles centered at the letter in actual lengths. Both the outline and counters accept profile calls such as @oval(2mm,3mm). Repeat glyph for an island such as a dot. Rotate a group to mount a label on another face. Labels are separate solids.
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
    let text = assembly::inside(words[0], '"', '"')?;
    let count = text.chars().count() as i64;
    if text.trim().is_empty() || count > 48 || text.chars().any(|c| !c.is_ascii() && c != '°') {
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
    for stage in stages {
        let (key, raw) = assembly::call(stage)?;
        let f = match key {
            "style" if style.is_none() && matches!(raw.trim(), "panel" | "dial" | "matrix") => {
                style = Some(raw.trim());
                continue;
            }
            "arc" if arc.is_none() => {
                arc = Some(dim(raw.trim())?.nm());
                continue;
            }
            "glyph" => {
                let paths = split(raw, ',')?;
                if !(2..=4).contains(&paths.len()) {
                    return Err(
                        "glyph needs a character, an outer profile and up to two counters".into(),
                    );
                }
                let letter = assembly::inside(paths[0], '"', '"')?;
                if letter.chars().count() != 1 || letter == " " || !text.contains(letter) {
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
                let entry = shapes.entry(letter.as_bytes()[0] as char).or_default();
                if entry.contains(&loops) {
                    return Err("duplicate glyph island".into());
                }
                entry.push(loops);
                continue;
            }
            "at" => AT,
            "color" => COLOR,
            _ => {
                return Err(
                    "label supports at, color, style(panel, dial or matrix), arc and glyph".into(),
                )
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
    let zero = Length::default();
    let mut members = Vec::new();
    let ring = |path: &str, [w, y]: [i64; 2]| -> Result<Vec<[Length; 2]>> {
        path.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| {
                let centered =
                    |v: u8, extent: i64| 2 * i64::from((v as char).to_digit(36).unwrap()) - extent;
                let (width, scale) = if dial { (3 * h / 5, w) } else { (h, y) };
                Ok([
                    Length::nanometres(centered(p[0], w) * width / (2 * scale))?,
                    Length::nanometres(centered(p[1], y) * h / (2 * y))?,
                ])
            })
            .collect()
    };
    for (i, c) in text.chars().enumerate().filter(|(_, c)| *c != ' ') {
        let x = Length::nanometres((2 * i as i64 + 1 - count) * pitch / 2)?;
        let mut emit = |j: usize, mut loops: Vec<Vec<[Length; 2]>>| -> Result<()> {
            // Rigidly place each island and all its holes. Never bend
            // the outlines or recover a marking from a rendered texture.
            let at = if let Some(r) = arc {
                let (sin, cos) = (x.nm() as f64 / r as f64).sin_cos();
                let length = |n: f64| Length::nanometres(n.round() as i64);
                for p in loops.iter_mut().flatten() {
                    let [a, b] = p.map(|v| v.nm() as f64);
                    *p = [length(a * cos + b * sin)?, length(b * cos - a * sin)?];
                }
                [length(r as f64 * sin)?, length(r as f64 * cos)?, zero]
            } else {
                [x, zero, zero]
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
            let part = Part {
                profile: Profile::Extrude { stock, prisms },
                at,
                on: None,
                tint: None,
                color: opts.get("color").map_or([32; 3], |v| v.color),
            };
            let name = if j == 0 {
                format!("glyph{i}")
            } else {
                format!("glyph{i}_island{j}")
            };
            members.push((name, part));
            Ok(())
        };
        if let Some(custom) = shapes.get(&c) {
            for (j, paths) in custom.iter().enumerate() {
                emit(
                    j,
                    paths
                        .iter()
                        .map(|p| p.as_chunks::<2>().0.to_vec())
                        .collect(),
                )?;
            }
        } else {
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
                emit(
                    j,
                    shape
                        .split_whitespace()
                        .map(|p| ring(p, grid))
                        .collect::<Result<_>>()?,
                )?;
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
            at: opts.get("at").map_or([zero; 3], Value::array),
        }]),
        grouped: false,
        colors: BTreeMap::new(),
    })
}
