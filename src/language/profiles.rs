//! Evaluate named contours once on the length grid. Their vertices are intentional facets.
use super::{
    assembly::{call, inside},
    math::Formula,
    *,
};
pub(super) const GUIDE:&str="profile rim = [polar(23mm+cosTurn(2mm,8*i,96),i,96) for i in range(96)]
profile wave(h) = [(cosTurn(30mm,i,32),sinTurn(20mm,i,32),h+cosTurn(3mm,3*i,32)) for i in range(32)]
Use sheet(1mm,@wave(0mm),@wave(20mm)) |> closed(yes) for a hollow band with uneven rims. Omit closed for a strip. Match XYZ points by index. Bilinear cells preserve the sampled shape. Thickness is measured at samples, allow for thinning between samples on tight bends.
profile stroke = [(-8mm,2mm),(0mm,6mm),(8mm,2mm)]
profile wall = [(30mm,0mm),(27mm,10mm)]
profile fitted = wrap(@stroke,@wall,30mm,0.1mm)
Use spline(0.6mm,@fitted) or a named XYZ row for sheet, rail or route. wrap maps flat (arc length,height) samples onto a rising (radius,height) polyline. Angle = arc length / reference radius from -Y toward +X. The fourth argument adds radial lift. Four arguments map only the authored samples. For thin sheet edges use wrap(@stroke,@wall,30mm,0.1mm,20um) to follow each wall segment and limit chord error on straight links. Match row counts and check contact. The bound excludes subsequent smoothing, thickness and display tessellation.
profile slot(x,w) = rounded(x,20mm,w,12mm,3mm,50um)
profile opening = @slot(0mm,22mm)
rounded(centerX,centerY,width,height,cornerRadius,chordError) builds a counterclockwise polygon from the bottom edge. Width and height must exceed two radii. Reuse it for stock or tools. With pocket(0deg,-8mm,@opening), profile Y gives height Z.
Use loft((0mm,@rim),(24mm,@neck)) for different XY outlines at rising heights. Use CCW loops with aligned first points. Equal counts pair by index, otherwise by perimeter. To return inside, use matching counts, step inward at the same height, then descend to the base for a sleeve or stop higher for a floor. No slice or side cut on returns.
profile flute(r,d) = [polar(r-raisedCos(d,4*i,96,5),i,96) for i in range(96)]
Join point lists with + to walk each side of a profile separately. Break lines after = or on either side of +. Each list has its own optional index. For example profile rib(w,h) = [(scale(w,i,4),sinTurn(-h,i,8)) for i in range(5)] + [(scale(w,4-j,4),h+sinTurn(h,j,8)) for j in range(5)]. The sampled limit applies to the whole path.
A profile can also take length arguments without a loop, including cubic controls. For example profile arch(w,h) = [(0mm,0mm),(w,0mm),cubic((w,h),(0mm,h),(0mm,0mm),50um)]. Component lengths also work in calls like @flute(width/2,depth), including on loft levels and cutting tools. Use @flute(20mm,1mm) directly or name the result with profile lip = @flute(20mm,1mm). An alias can also specialize an earlier profile, for example profile rim(r) = @flute(r,1mm). Use up to eight levels. Arguments are lengths. raisedCos(d,i,n,p) is d times ((1+cos(2πi/n))/2)^p. Power 1 to 128. Higher gives a narrower crest. For irregular spacing use signed profile indices, e.g. for i in [-3,-1,0,1,3]. Keep range counts and placement indices nonnegative.
Use extrude(0mm,5mm,@rim), cutPrism(low,high,@rim), outline(@rim) or centers(@rim).
In a profile or a top-level prism or outline, after a point use cubic((x1,y1),(x2,y2),(endX,endY),100um) for two absolute control points, an endpoint and a maximum profile chord error. An ending cubic can return to the first point. Curves become straight segments even in STEP. Allow up to 256 vertices in extruded stock, 128 in a polygon tool or loft outline. Count all generated points and cubic subdivisions. In components use a named profile.
Use [(x,y),...] or [(x,y) for i in range(n)] with a literal count from 2 to 128. cosTurn(length,i,n) and sinTurn(length,i,n) project a length at i/n turns from +X. polar(radius,i,n) is a point. Repeat a group for teeth or flutes, e.g. [polar(12mm,2*i,48),polar(13mm,2*i+1,48) for i in range(24)] gives 24 ridges in 48 points. Omit the repeated point at the seam and choose enough samples. Prism coordinates are literal, loft and route outlines scale around their area centroid. Chord targets preserve these authored facets.
";
// Compile a bounded motif once. Calls only bind length arguments, never
// substitute source or execute another definition.
type XY = [Formula; 2];
enum Segment {
    Point(XY),
    Spatial(Box<[Formula; 3]>),
    Cubic(Box<[XY; 3]>, Formula),
}
pub(super) struct Family {
    arity: usize,
    body: Body,
}
enum Body {
    Lists(Vec<Run>),
    Rounded(Box<[Formula; 6]>, Option<Rc<Slack>>),
    Wrapped(Box<Wrap>),
    Forward(Box<Call>),
    Row(Vec<Length>),
}
// A mapped row lowers to ordinary XYZ samples. No extra path or surface
// representation survives binding. Its inputs can only be planar profiles.
struct Wrap {
    path: Vec<Length>,
    call: Option<Call>,
    wall: Vec<[Length; 2]>,
    pitch: Formula,
    lift: Formula,
    chord: Option<Formula>,
}
impl Wrap {
    fn sample(&self, args: &[Argument]) -> Result<Vec<Length>> {
        let pitch = self
            .pitch
            .value(args, 0)?
            .positive("reference radius")?
            .nm() as f64;
        let lift = self.lift.value(args, 0)?.nm() as f64;
        let sampled;
        let points = if let Some(c) = &self.call {
            sampled = c.sample(args)?;
            &sampled
        } else {
            &self.path
        };
        let chord = self
            .chord
            .as_ref()
            .map(|v| v.value(args, 0)?.positive("wrap chord"))
            .transpose()?;
        let points = points.as_chunks::<2>().0;
        let mut out = Vec::with_capacity(3 * points.len());
        let radius = |z| -> Result<f64> {
            let i = self.wall.partition_point(|p| p[1] < z).max(1);
            if z < self.wall[0][1] || i >= self.wall.len() {
                return Err("wrap height outside wall profile".into());
            }
            let [r0, z0] = self.wall[i - 1];
            let [r1, z1] = self.wall[i];
            let t = (z.nm() - z0.nm()) as f64 / (z1.nm() - z0.nm()) as f64;
            let r = r0.nm() as f64 + (r1.nm() - r0.nm()) as f64 * t + lift;
            Length::nanometres(r.round() as i64)?.positive("wrapped radius")?;
            Ok(if chord.is_some() { r } else { r.round() })
        };
        let mut emit = |s: f64, z: f64, r: f64| -> Result<()> {
            if out.len() >= 3 * crate::turn::prism::MAX_STOCK {
                return Err("wrapped profile exceeds sample limit".into());
            }
            let (sin, cos) = (s / pitch).sin_cos();
            for v in [r * sin, -r * cos, z] {
                out.push(Length::nanometres(v.round() as i64)?);
            }
            Ok(())
        };
        let [s, z] = points[0];
        emit(s.nm() as f64, z.nm() as f64, radius(z)?)?;
        for pair in points.windows(2) {
            let [s, z] = pair[1];
            let end = s.nm() as f64;
            if let Some(limit) = chord {
                let [a, h] = pair[0];
                let lo = self.wall.partition_point(|p| p[1] <= h.min(z));
                let hi = self.wall.partition_point(|p| p[1] < h.max(z));
                let start = a.nm() as f64;
                let mut prev = (start, h.nm() as f64, radius(h)?);
                // Each straight meridian interval has linear radius and
                // longitude. Split at corners even on a descending stroke.
                let mut span = |x: f64, y: Length| -> Result<()> {
                    let (x0, y0, r0) = prev;
                    let r = radius(y)?;
                    let y = y.nm() as f64;
                    let theta = ((x - x0) / pitch).abs();
                    // Linear interpolation error <= max |p''| / (8 n²).
                    // The radial and angular acceleration terms are orthogonal.
                    let curvature = theta * (r0.max(r) * theta).hypot(2. * (r - r0));
                    // Reserve one nm for rounding the three coordinates.
                    let step = (limit.nm() - 1) as f64;
                    if step == 0. {
                        return Err("wrap chord must exceed 1nm".into());
                    }
                    let n = (curvature / (8. * step)).sqrt().ceil().max(1.) as usize;
                    for j in 1..n {
                        let t = j as f64 / n as f64;
                        emit(x0 + (x - x0) * t, y0 + (y - y0) * t, r0 + (r - r0) * t)?;
                    }
                    emit(x, y, r)?;
                    prev = (x, y, r);
                    Ok(())
                };
                for j in lo..hi {
                    let y = self.wall[if h < z { j } else { hi - 1 - (j - lo) }][1];
                    let t = (y.nm() - h.nm()) as f64 / (z.nm() - h.nm()) as f64;
                    span(start + (end - start) * t, y)?;
                }
                span(end, z)?;
            } else {
                emit(end, z.nm() as f64, radius(z)?)?;
            }
        }
        Ok(out)
    }
}
struct Run {
    indices: Vec<i32>,
    segments: Vec<Segment>,
}
impl Family {
    fn spatial(&self) -> bool {
        matches!(self.body, Body::Wrapped(_) | Body::Row(_))
            || matches!(&self.body, Body::Forward(c) if c.family.spatial())
            || matches!(&self.body,Body::Lists(runs) if runs.iter().flat_map(|r| &r.segments).any(|s|matches!(s,Segment::Spatial(_))))
    }
    fn sample(&self, args: &[Argument]) -> Result<Vec<Length>> {
        if self.arity != args.len() {
            return Err(format!("profile needs {} length arguments", self.arity));
        }
        let runs = match &self.body {
            Body::Lists(runs) => runs,
            Body::Wrapped(w) => return w.sample(args),
            Body::Forward(c) => return c.sample(args),
            Body::Row(points) => return Ok(points.clone()),
            Body::Rounded(dims, slack) => {
                let mut values = [Length::default(); 6];
                for (v, f) in values.iter_mut().zip(dims.iter()) {
                    *v = f.value(args, 0)?;
                }
                if let Some(slack) = slack {
                    let [_, _, w, h, r, _] = &mut values;
                    slack.corner([*w, *h], r);
                }
                return crate::outline::rounded(values);
            }
        };
        let limit = crate::turn::prism::MAX_STOCK;
        if self.spatial() {
            let mut points = Vec::new();
            for run in runs {
                for &i in &run.indices {
                    for step in &run.segments {
                        let Segment::Spatial(xyz) = step else {
                            return Err("use only (x,y,z) points in a sheet row".into());
                        };
                        for f in xyz.iter() {
                            points.push(f.value(args, i64::from(i))?);
                        }
                    }
                }
            }
            return Ok(points);
        }
        let mut out = Vec::with_capacity(runs.iter().map(Run::len).sum());
        for run in runs {
            run.append(args, &mut out)?;
        }
        if matches!(
            runs.last().and_then(|run| run.segments.last()),
            Some(Segment::Cubic(..))
        ) && out.last() == out.first()
        {
            out.pop();
        }
        if !(2..=limit).contains(&out.len()) {
            return Err(format!("profile requires 2 to {limit} sampled points"));
        }
        Ok(out.into_iter().flatten().collect())
    }
    fn literal(points: &[&str], vars: &Vars) -> Result<Self> {
        Ok(Self {
            arity: 0,
            body: Body::Lists(vec![Run::compile(points, None, vars, &[])?]),
        })
    }
    fn compile(input: &str, vars: &Vars, params: &[String]) -> Result<Self> {
        if input.starts_with("wrap") {
            let ("wrap", raw) = call(input)? else {
                return Err("expected wrap".into());
            };
            let mut fields = split(raw, ',')?;
            let chord = if fields.len() == 5 {
                Some(Formula::compile(fields.pop().unwrap(), vars, params, None)?)
            } else {
                None
            };
            let [path, wall, pitch, lift] = fields
                .try_into()
                .map_err(|_| "use wrap(@path,@wall,referenceRadius,lift[,chord])")?;
            let xy = |word: &str, names: &[String], pending: &mut Vec<Call>| {
                resolve(
                    word.strip_prefix('@')
                        .ok_or("wrap needs named XY profiles")?,
                    vars,
                    names,
                    None,
                    pending,
                    false,
                )
                .map(|p| p.into_owned())
            };
            let mut pending = vec![];
            let path = xy(path, params, &mut pending)?;
            let wall = xy(wall, &[], &mut vec![])?;
            let wall = wall.as_chunks::<2>().0.to_vec();
            if wall.windows(2).any(|a| a[1][1] <= a[0][1]) || wall.iter().any(|p| p[0].nm() <= 0) {
                return Err("wrap needs positive radii at strictly rising heights".into());
            }
            return Ok(Self {
                arity: params.len(),
                body: Body::Wrapped(Box::new(Wrap {
                    path,
                    call: pending.pop(),
                    wall,
                    pitch: Formula::compile(pitch, vars, params, None)?,
                    lift: Formula::compile(lift, vars, params, None)?,
                    chord,
                })),
            });
        }
        if let Some(raw) = input
            .strip_prefix("rounded")
            .filter(|r| r.trim_start().starts_with('('))
        {
            let args = split(inside(raw.trim(), '(', ')')?, ',')?;
            let args: [&str; 6] = args
                .try_into()
                .map_err(|_| "use rounded(centerX,centerY,width,height,radius,chordError)")?;
            let [x, y, w, h, r, tol] = args.map(|s| Formula::compile(s, vars, params, None));
            return Ok(Self {
                arity: params.len(),
                body: Body::Rounded(Box::new([x?, y?, w?, h?, r?, tol?]), vars.slack.clone()),
            });
        }
        if !input.ends_with(']') {
            return Err("expected a profile point list ending in ]".into());
        }
        let mut runs = vec![];
        let mut total = 0;
        for list in split(input, '+')? {
            let source = inside(list, '[', ']')?;
            let (points, rule) = source
                .split_once(" for ")
                .map_or((source, None), |(p, r)| (p, Some(r)));
            let run = Run::compile(&split(points, ',')?, rule, vars, params)?;
            total += run.len();
            if total > crate::turn::prism::MAX_STOCK {
                return Err(format!(
                    "profile exceeds {} points before sampling",
                    crate::turn::prism::MAX_STOCK
                ));
            }
            runs.push(run);
        }
        if total < 2 {
            return Err("profile requires at least two points".into());
        }
        Ok(Self {
            arity: params.len(),
            body: Body::Lists(runs),
        })
    }
}

impl Run {
    fn len(&self) -> usize {
        self.indices.len() * self.segments.len()
    }
    fn append(&self, args: &[Argument], out: &mut Vec<[Length; 2]>) -> Result<()> {
        let limit = crate::turn::prism::MAX_STOCK;
        for &i in &self.indices {
            let at = |[x, y]: &XY| -> Result<_> {
                Ok([x.value(args, i64::from(i))?, y.value(args, i64::from(i))?])
            };
            for step in &self.segments {
                match step {
                    Segment::Spatial(_) => {
                        return Err("XYZ profiles are only valid in sheet rows".into())
                    }
                    Segment::Point(p) => out.push(at(p)?),
                    Segment::Cubic(ctrl, tol) => {
                        let [a, b, c] = &**ctrl;
                        crate::outline::cubic(
                            out,
                            [at(a)?, at(b)?, at(c)?],
                            tol.value(args, i64::from(i))?,
                            limit,
                        )?;
                    }
                }
                if out.len() > limit + 1 {
                    return Err(format!("profile exceeds {limit} sampled points"));
                }
            }
        }
        Ok(())
    }
    fn compile(steps: &[&str], rule: Option<&str>, vars: &Vars, params: &[String]) -> Result<Self> {
        if steps.is_empty() {
            return Err("empty profile list".into());
        }
        let limit = crate::turn::prism::MAX_CORNERS;
        let (index, indices) = if let Some(rule) = rule {
            let (key, domain) = rule
                .split_once(" in ")
                .ok_or("expected for i in range(n)")?;
            let key = id(key.trim())?;
            if params.contains(&key) {
                return Err("profile index shadows a parameter".into());
            }
            let ids = assembly::indices(domain, limit)?;
            if ids.len() < 2 {
                return Err(format!("profile range needs 2 to {limit} samples"));
            }
            (Some(key), ids)
        } else {
            if steps.len() > limit {
                return Err(format!("profile list exceeds {limit} points"));
            }
            (None, vec![0])
        };
        let limit = crate::turn::prism::MAX_STOCK;
        if steps.len() > limit / indices.len() {
            return Err(format!("repeated profile exceeds {limit} points"));
        }
        let coord = |x: &str| Formula::compile(x, vars, params, index.as_deref());
        let point = |pair: &str| -> Result<XY> {
            let coords = split(inside(pair.trim(), '(', ')')?, ',')?;
            let [x, y] = coords.as_slice() else {
                return Err("expected (x,y)".into());
            };
            Ok([coord(x)?, coord(y)?])
        };
        let mut segments = Vec::with_capacity(steps.len());
        for step in steps {
            let step = step.trim();
            if step.starts_with('(') {
                if let [x, y, z] = split(inside(step, '(', ')')?, ',')?.as_slice() {
                    segments.push(Segment::Spatial(Box::new([
                        coord(x)?,
                        coord(y)?,
                        coord(z)?,
                    ])));
                } else {
                    segments.push(Segment::Point(point(step)?));
                }
                continue;
            }
            let (kind, raw) = call(step)?;
            let args = split(raw, ',')?;
            segments.push(match (kind, args.as_slice()) {
                ("polar", [_, _, _]) => Segment::Point([
                    coord(&format!("cosTurn({raw})"))?,
                    coord(&format!("sinTurn({raw})"))?,
                ]),
                ("cubic", [a, b, end, tol]) => {
                    Segment::Cubic(Box::new([point(a)?, point(b)?, point(end)?]), coord(tol)?)
                }
                _ => {
                    return Err(
                        "use (x,y), polar(radius,i,n) or cubic((x1,y1),(x2,y2),(x,y),100um)".into(),
                    )
                }
            });
        }
        Ok(Self { indices, segments })
    }
}
// Calls share compiled geometry. Only component arguments and a
// destination depend on the enclosing field. An adaptive cubic may
// change its point count between two instances of the same recipe.
struct Call {
    family: std::sync::Arc<Family>,
    arguments: Vec<Formula>,
    ring: Option<usize>,
}
impl Call {
    fn sample(&self, args: &[Argument]) -> Result<Vec<Length>> {
        let lengths = self
            .arguments
            .iter()
            .map(|f| f.value(args, 0).map(Argument::Length))
            .collect::<Result<Vec<_>>>()?;
        self.family.sample(&lengths)
    }
}

#[derive(Default)]
pub(super) struct Binding {
    dims: Vec<Formula>,
    calls: Vec<Call>,
}
impl Binding {
    // The same tool is applied at each center. Compile its lengths once.
    pub fn cylinders(
        [lo, hi, d]: [&str; 3],
        vars: &Vars,
        params: &[String],
    ) -> Result<impl Fn([Length; 2]) -> Self> {
        let [lo, hi, d] = [lo, hi, d].map(|s| Formula::compile(s, vars, params, None));
        let (lo, hi, d) = (lo?, hi?, d?);
        Ok(move |[x, y]: [Length; 2]| Self {
            dims: vec![
                lo.clone(),
                hi.clone(),
                Formula::constant(x),
                Formula::constant(y),
                d.clone(),
            ],
            calls: vec![],
        })
    }

    pub fn is_empty(&self) -> bool {
        self.dims.is_empty() && self.calls.is_empty()
    }
    pub fn apply(&self, v: &mut Value, start: usize, args: &[Argument], key: &str) -> Result<()> {
        // Named tools begin with an empty value. Other fields reserve slots during decoding.
        if v.dims.is_empty() {
            v.dims.resize(self.dims.len(), Length::default());
        }
        for (dim, f) in v.dims[start..].iter_mut().zip(&self.dims) {
            *dim = f.value(args, 0)?;
        }
        for call in &self.calls {
            let p = call.sample(args)?;
            if let Some(index) = call.ring {
                if matches!(key, "rows" | "guides") {
                    *v.rows.get_mut(index).ok_or("missing sheet row")? =
                        p.as_chunks::<3>().0.to_vec();
                    continue;
                }
                *v.rings.get_mut(index).ok_or("missing profile ring")? =
                    p.as_chunks::<2>().0.to_vec();
            } else {
                if matches!(key, "knots" | "poles") {
                    fields::path_count(key, p.len() / 3)?;
                }
                if p.len() < 6 && key != "centers" {
                    return Err("polygon needs at least three profile points".into());
                }
                v.dims.extend(p);
            }
        }
        Ok(())
    }
}

fn profile_call(name: &str, vars: &Vars, params: &[String], ring: Option<usize>) -> Result<Call> {
    let (key, raw) = if name.contains('(') {
        call(name)?
    } else {
        (name, "")
    };
    let family = vars
        .families
        .get(key)
        .ok_or_else(|| format!("unknown profile function {key}"))?;
    let arguments = if raw.is_empty() {
        vec![]
    } else {
        split(raw, ',')?
    }
    .into_iter()
    .map(|s| Formula::compile(s, vars, params, None))
    .collect::<Result<Vec<_>>>()?;
    if family.arity != arguments.len() {
        return Err(format!("profile needs {} length arguments", family.arity));
    }
    Ok(Call {
        family: family.clone(),
        arguments,
        ring,
    })
}
fn resolve<'a>(
    name: &str,
    vars: &'a Vars,
    params: &[String],
    ring: Option<usize>,
    pending: &mut Vec<Call>,
    spatial: bool,
) -> Result<std::borrow::Cow<'a, [Length]>> {
    use std::borrow::Cow;
    if !spatial && !name.contains('(') {
        return vars
            .profiles
            .get(name)
            .map(|v| Cow::Borrowed(v.as_slice()))
            .ok_or_else(|| format!("unknown profile {name}"));
    }
    let c = profile_call(name, vars, params, ring)?;
    if c.family.spatial() != spatial {
        return Err("use XYZ profiles for sheet rows and paths and XY profiles elsewhere".into());
    }
    if params.is_empty() {
        return Ok(Cow::Owned(c.sample(&[])?));
    }
    // Leave an empty ring or tail for Binding::apply.
    pending.push(c);
    Ok(Cow::Borrowed(&[]))
}
pub(super) fn planar<'a>(name: &str, vars: &'a Vars) -> Result<std::borrow::Cow<'a, [Length]>> {
    resolve(name, vars, &[], None, &mut vec![], false)
}

pub(super) fn define(name: String, body: &str, vars: &mut Vars) -> Result<()> {
    let (head, input) = body.split_once('=').ok_or("expected = before profile")?;
    let input = input.trim();
    let params = if head.trim().is_empty() {
        vec![]
    } else {
        let names = assembly::params(head.trim())?;
        if names.is_empty() {
            return Err("use at least one length parameter".into());
        }
        names
    };
    let points = if let Some(key) = input.strip_prefix('@') {
        if !params.is_empty() {
            // One previously defined callee per wrapper. Bound both sampling
            // and drop depth without duplicating expressions or point lists.
            let call = profile_call(key, vars, &params, None)?;
            let mut target = &call.family;
            let mut depth = 1;
            while let Body::Forward(next) = &target.body {
                depth += 1;
                if depth > 8 {
                    return Err("profile forwarding exceeds eight levels".into());
                }
                target = &next.family;
            }
            let family = Family {
                arity: params.len(),
                body: Body::Forward(Box::new(call)),
            };
            vars.families.insert(name, family.into());
            return Ok(());
        }
        let id = key.split_once('(').map_or(key, |(id, _)| id.trim());
        if vars.families.get(id).is_some_and(|f| f.spatial()) {
            let row = resolve(key, vars, &[], None, &mut vec![], true)?;
            let body = Body::Row(row.into_owned());
            vars.families.insert(name, Family { arity: 0, body }.into());
            return Ok(());
        }
        planar(key, vars)?.into_owned()
    } else {
        let family = Family::compile(input, vars, &params)?;
        if !params.is_empty() || family.spatial() {
            vars.families.insert(name, family.into());
            return Ok(());
        }
        family.sample(&[])?
    };
    vars.profiles.insert(name, points);
    Ok(())
}

// Block fields evaluate now. Local components retain formulas for later binding.
pub(super) fn bind(
    field: &Field,
    words: &[&str],
    vars: &Vars,
    params: Option<&[String]>,
) -> Result<(Value, Binding)> {
    let mut calls = vec![];
    let mut profile = |key: &str, ring| {
        resolve(
            key,
            vars,
            params.unwrap_or_default(),
            ring,
            &mut calls,
            matches!(field.name, "rows" | "guides" | "knots" | "poles"),
        )
    };
    let mut formulas = vec![];
    let mut coord = |s: &str| {
        if let Some(params) = params {
            formulas.push(Formula::compile(s, vars, params, None)?);
            Ok(Length::default())
        } else {
            math::length(s, vars)
        }
    };
    let v = if matches!(field.name, "knots" | "poles")
        && words.len() == 1
        && words[0].starts_with('@')
    {
        let p = profile(&words[0][1..], None)?;
        let v = Value {
            dims: p.into_owned(),
            ..Value::default()
        };
        if calls.is_empty() {
            fields::path_count(field.name, v.dims.len() / 3)?;
        }
        v
    } else if field.name == "outlines" {
        if !(1..=crate::sweep::sheet::MAX_WINDOWS).contains(&words.len()) {
            return Err("outlines expects 1 to 64 entries".into());
        }
        let mut v = Value::default();
        for &word in words {
            if word == "slot" {
                v.rings.push(vec![]);
            } else {
                let key = word
                    .strip_prefix('@')
                    .ok_or("use @profile or slot in outlines")?;
                let p = profile(key, Some(v.rings.len()))?;
                v.rings.push(p.as_chunks::<2>().0.to_vec());
            }
        }
        v
    } else if matches!(field.name, "rows" | "guides") {
        if !(2..=crate::turn::MAX_POINTS).contains(&words.len()) {
            return Err("sheet needs 2 to 64 named XYZ rows".into());
        }
        let mut v = Value::default();
        for word in words {
            let p = profile(
                word.strip_prefix('@')
                    .ok_or("use @profile for each XYZ row")?,
                Some(v.rows.len()),
            )?;
            v.rows.push(p.as_chunks::<3>().0.to_vec());
        }
        v
    } else if field.name == "blendTo"
        || (matches!(field.name, "levels" | "skin") && words.iter().any(|w| w.contains('@')))
    {
        if field.name == "skin" && !(2..=4).contains(&words.len()) {
            return Err("skin needs 2 to 4 rows of (y,@profile)".into());
        }
        if !(2..=crate::turn::MAX_POINTS).contains(&words.len()) {
            return Err("loft needs 2 to 64 levels".into());
        }
        let mut v = Value::default();
        for pair in words {
            let tuple = split(inside(pair, '(', ')')?, ',')?;
            let [z, key] = tuple.as_slice() else {
                return Err(if field.name == "skin" {
                    "use (y,@profile) for every row"
                } else {
                    "use (z,@profile) for every level"
                }
                .into());
            };
            let key = key.strip_prefix('@').ok_or("expected @profile")?;
            let p = profile(key, Some(v.rings.len()))?;
            v.rings.push(p.as_chunks::<2>().0.to_vec());
            v.dims.push(coord(z)?);
        }
        v
    } else if matches!(field.name, "pocket" | "inlay" | "pierce") {
        let start = if field.name == "pierce" { 1 } else { 2 };
        let key = words
            .get(start)
            .and_then(|s| s.strip_prefix('@'))
            .ok_or("expected opening outline @profile")?;
        let n = words[start..]
            .iter()
            .take_while(|x| x.starts_with('@'))
            .count();
        if n > 16 || (n != 1 && field.name == "inlay") {
            return Err("use one profile per inlay and at most 16 per pocket or pierce".into());
        }
        let mut args = words[..start].to_vec();
        args.push(key.split_once('(').map_or(key, |(name, _)| name.trim()));
        args.extend_from_slice(&words[start + n..]);
        let mut v = decode(field, &args, coord)?;
        for name in &words[start..start + n] {
            let key = &name[1..];
            let p = profile(key, Some(v.rings.len()))?;
            v.rings.push(p.as_chunks::<2>().0.to_vec());
        }
        v
    } else if words.last().is_some_and(|s| s.starts_with('@'))
        || words.iter().any(|s| s.starts_with("cubic("))
    {
        let mut v = Value::default();
        let contour = match (field.kinds, words) {
            ([Extrusion], [lo, hi, rest @ ..]) => {
                v.dims.extend([coord(lo)?, coord(hi)?]);
                rest
            }
            ([Points], rest) if matches!(field.name, "outline" | "centers") => rest,
            _ => {
                return Err(
                    "use a profile after two prism heights, in outline or in centers".into(),
                )
            }
        };
        let points = if let [name] = contour {
            let name = name
                .strip_prefix('@')
                .ok_or("expected @profile or profile points")?;
            profile(name, None)?
        } else {
            if params.is_some_and(|p| !p.is_empty()) {
                return Err("define a named profile outside the component and use @profile for the sampled curve".into());
            }
            let family = Family::literal(contour, vars)?;
            if family.spatial() {
                return Err("expected (x,y)".into());
            }
            std::borrow::Cow::Owned(family.sample(&[])?)
        };
        if calls.is_empty() && points.len() < 6 && field.name != "centers" {
            return Err("polygon needs at least three profile points".into());
        }
        v.dims.extend_from_slice(&points);
        if params.is_some() {
            formulas.extend(points.iter().copied().map(Formula::constant));
        }
        v
    } else {
        fields::placement(field, words, vars, coord)?
    };
    Ok((
        v,
        Binding {
            dims: formulas,
            calls,
        },
    ))
}
