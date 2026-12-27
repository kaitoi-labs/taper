//! Resolve named relationships before making any triangles.
mod assembly;
mod dimension;
mod seat;
use crate::{design::*, Result};
pub use dimension::verify_checks;
pub use seat::seats;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Clone, Debug)]
pub struct Layout {
    pub keys: Vec<String>,
    pub centers: Vec<[f64; 2]>,
    pub minimum: Length,
    pub pitch: f64,
    pub footprint: Length,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Bore {
    pub hex: bool,
    pub key: String,
    pub x: f64,
    pub y: f64,
    pub radius: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Solid {
    Cast(Box<crate::cast::Body>),
    Grooved(Box<crate::sweep::route::groove::Body>),
    Composite(Box<crate::turn::Composite>),
    Shell(Box<crate::turn::wall::Resolved>),
    Revolve(crate::turn::Body),
    Panel(Box<crate::turn::Panel>),
    Dish(Box<crate::turn::Dish>),
    Extrude(Box<crate::turn::Extruded>),
    Sweep(crate::sweep::Sweep),
    Sheet(Box<crate::sweep::sheet::Sheet>),
    Route(Box<crate::sweep::route::Route>),
    Tube(crate::sweep::rail::Tube),
    Plate {
        width: f64,
        depth: f64,
        height: f64,
        holes: Vec<Bore>,
        bevel: f64,
    },
    Cylinder {
        radius: f64,
        height: f64,
    },
}
impl Solid {
    pub fn volume(&self) -> f64 {
        let circle = |r: f64| std::f64::consts::PI * r * r;
        match self {
            Self::Cast(c) => c.volume,
            Self::Grooved(b) => b.mesh.volume(),
            Self::Composite(c) => c.volume,
            Self::Revolve(b) => b.volume(),
            Self::Panel(b) => b.volume,
            Self::Dish(b) => b.volume,
            Self::Extrude(b) => b.boundary.volume,
            Self::Shell(b) => b.volume,
            Self::Sweep(s) => s.volume(),
            Self::Sheet(s) => s.volume,
            Self::Route(t) => t.volume,
            Self::Tube(t) => t.volume(),
            Self::Plate {
                width,
                depth,
                height,
                holes,
                bevel,
            } => {
                (width * depth
                    - 2. * bevel * bevel
                    - holes
                        .iter()
                        .map(|b| {
                            if b.hex {
                                1.5 * 3f64.sqrt() * b.radius * b.radius
                            } else {
                                circle(b.radius)
                            }
                        })
                        .sum::<f64>())
                    * height
            }
            Self::Cylinder { radius, height } => circle(*radius) * height,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Instance {
    pub frame: crate::frame::Frame,
    pub parent: Option<usize>,
    pub path: String,
    pub at: Point,
    pub color: Color,
    pub finish: Option<Finish>,
    pub solid: Arc<Solid>,
}
#[derive(Clone, Debug)]
pub struct Collection {
    pub template: Arc<Component>,
    pub row: Option<String>,
    pub count: usize,
}
/// An explicit mounting relationship. The display pass can match faces
/// without inferring contact from coincident bounds or part names.
#[derive(Clone, Debug)]
pub(crate) struct Seat {
    pub host: String,
    pub base: String,
    pub group: usize,
    pub size: Point,
    pub gap: f64,
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub(crate) seats: Vec<Seat>,
    pub(crate) collections: BTreeMap<String, Collection>,
    pub(crate) nodes: Vec<crate::frame::Node>,
    pub(crate) name: String,
    pub(crate) rows: BTreeMap<String, Layout>,
    pub(crate) instances: Vec<Instance>,
    fits: Vec<crate::fit::CheckedFit>,
    materials: Vec<Arc<Program>>,
    pub(crate) drafted: Vec<String>,
}
impl Scene {
    /// Sizes that gave way in a draft. Empty for a design built as authored.
    pub fn drafted(&self) -> &[String] {
        &self.drafted
    }
    pub(crate) fn material(&self, recipe: Recipe) -> Option<&Arc<Program>> {
        if let Motif::Field(id) | Motif::Object(id) = recipe.motif {
            self.materials.get(usize::from(id))
        } else {
            None
        }
    }
    // A private view for writers. Retain the evaluated world frame as
    // well as the exact chain of local transforms for hierarchical formats.
    pub(crate) fn isolate(&self, part: &Instance) -> Self {
        let mut nodes = Vec::new();
        let mut next = part.parent;
        while let Some(i) = next {
            let mut node = self.nodes[i].clone();
            next = node.parent;
            node.parent = next.map(|_| nodes.len() + 1);
            nodes.push(node);
        }
        let mut instance = part.clone();
        instance.parent = part.parent.map(|_| 0);
        Self {
            name: self.name.clone(),
            instances: vec![instance],
            nodes,
            rows: BTreeMap::new(),
            collections: BTreeMap::new(),
            seats: vec![],
            fits: Vec::new(),
            materials: self.materials.clone(),
            drafted: self.drafted.clone(),
        }
    }
    pub fn collections(&self) -> &BTreeMap<String, Collection> {
        &self.collections
    }
    pub fn groups(&self) -> &[crate::frame::Node] {
        &self.nodes
    }
    pub fn fits(&self) -> &[crate::fit::CheckedFit] {
        &self.fits
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn rows(&self) -> &BTreeMap<String, Layout> {
        &self.rows
    }
    pub fn parts(&self) -> &[Instance] {
        &self.instances
    }
}
fn layout(row: &Row) -> Result<Layout> {
    let n = row.keys.len();
    if !(2..=256).contains(&n) {
        return Err("require 2 to 256 members".into());
    }
    let mut seen = BTreeSet::new();
    for key in &row.keys {
        if !valid_name(key) || !seen.insert(key) {
            return Err(format!("invalid or duplicate member {key}"));
        }
    }
    let span = row.span.positive("span")?.nm();
    let dia = row.diameter.positive("diameter")?.nm();
    let margin = row.margin.nm();
    let gap = row.gap.nm();
    if gap < 0 || margin < 0 {
        return Err("negative gap or margin".into());
    }
    // Inputs are bounded at 10^10 nm with at most 256 terms.
    let needed = 2 * margin + n as i64 * dia + (n as i64 - 1) * gap;
    if span < needed {
        return Err(format!("conflict: 2 margins of {} mm + {n} diameters of {} mm + {} gaps of {} mm require {:.6} mm, got {:.6} mm, short by {:.6} mm. Use a span of at least {:.6} mm or explicitly relax the minimum gap.",
            row.margin.mm(),row.diameter.mm(),n-1,row.gap.mm(),needed as f64/1_000_000.,row.span.mm(),(needed-span) as f64/1_000_000.,needed as f64/1_000_000.));
    }
    let pitch = (span - 2 * margin - dia) as f64 / ((n - 1) * 1_000_000) as f64;
    let [x, y] = row.center.map(Length::mm);
    let centers = (0..n)
        .map(|i| [x + (i as f64 - (n - 1) as f64 / 2.) * pitch, y])
        .collect();
    Ok(Layout {
        keys: row.keys.clone(),
        centers,
        minimum: Length::nanometres(needed)?,
        pitch,
        footprint: row.diameter,
    })
}
fn row<'a>(rows: &'a BTreeMap<String, Layout>, name: &str) -> Result<&'a Layout> {
    rows.get(name).ok_or_else(|| format!("unknown row {name}"))
}
fn solid(part: &Part, rows: &BTreeMap<String, Layout>) -> Result<Solid> {
    match &part.profile {
        Profile::Compose(steps) => Ok(Solid::Composite(Box::new(crate::turn::Composite::resolve(
            steps,
        )?))),
        Profile::Chamfered {
            steps,
            cutter,
            end,
            width,
        }
        | Profile::Filleted {
            steps,
            cutter,
            end,
            radius: width,
        } => {
            let body = crate::turn::Composite::resolve(steps)?;
            let round = matches!(part.profile, Profile::Filleted { .. });
            Ok(Solid::Composite(Box::new(
                body.finish_bore(cutter, *end, *width, round)?,
            )))
        }
        Profile::Rib(_) | Profile::Groove(_) => {
            Err("surface detail needs a standalone host".into())
        }
        Profile::Shell(s) => Ok(Solid::Shell(Box::new(s.resolve()?))),
        Profile::Revolve(r) => Ok(Solid::Revolve(r.resolve()?)),
        Profile::Panel {
            stock,
            prisms,
            form,
        } => Ok(Solid::Panel(Box::new(crate::turn::Panel::resolve(
            stock, prisms, form,
        )?))),
        Profile::Dish { levels, form } => Ok(Solid::Dish(Box::new(crate::turn::Dish::resolve(
            levels, form,
        )?))),
        Profile::Extrude { stock, prisms } => Ok(Solid::Extrude(Box::new(
            crate::turn::Extruded::resolve(stock, prisms)?,
        ))),
        Profile::Cylinder { diameter, height } => Ok(Solid::Cylinder {
            radius: diameter.positive("diameter")?.mm() / 2.,
            height: height.positive("height")?.mm(),
        }),
        Profile::Rolled {
            heights,
            outline,
            radius,
            chord,
        } => Ok(Solid::Route(Box::new(crate::sweep::route::rolled(
            *heights, outline, *radius, *chord,
        )?))),
        Profile::Spline { levels, net } => Ok(Solid::Route(Box::new(crate::sweep::route::spline(
            levels, *net, None,
        )?))),
        Profile::SplineBlend { lower, upper, net } => Ok(Solid::Route(Box::new(
            crate::sweep::route::spline(lower, *net, Some(upper))?,
        ))),
        Profile::Sections {
            levels,
            fair,
            cage,
            slice,
            cut,
        } => Ok(Solid::Route(Box::new(crate::sweep::route::sections(
            levels,
            *fair,
            *cage,
            *slice,
            cut.as_ref(),
        )?))),
        Profile::Loft {
            bridge,
            rim,
            crown,
            fair,
            levels,
            centers,
            outline,
        } => Ok(Solid::Route(Box::new(crate::sweep::route::loft(
            levels, centers, outline, *fair, *crown, *rim, *bridge,
        )?))),
        Profile::SheetSpan {
            span,
            thickness,
            rows,
            closed,
        } => Ok(Solid::Sheet(Box::new(
            crate::sweep::sheet::Sheet::build(*thickness, rows, *closed, true, &[], &[vec![]], 1)?
                .retain_span(*span)?,
        ))),
        Profile::Sheet {
            windows,
            outline,
            fair,
            thickness,
            rows,
            closed,
        } => Ok(Solid::Sheet(Box::new(crate::sweep::sheet::Sheet::build(
            *thickness,
            rows,
            *closed,
            *fair,
            windows,
            std::slice::from_ref(outline),
            1,
        )?))),
        Profile::PatternedSheet {
            windows,
            outlines,
            thickness,
            rows,
            closed,
        } => Ok(Solid::Sheet(Box::new(crate::sweep::sheet::Sheet::build(
            *thickness, rows, *closed, true, windows, outlines, 1,
        )?))),
        Profile::TiledSheet {
            tiles,
            windows,
            outlines,
            thickness,
            rows,
            closed,
        } => Ok(Solid::Sheet(Box::new(crate::sweep::sheet::Sheet::build(
            *thickness, rows, *closed, true, windows, outlines, *tiles,
        )?))),
        Profile::Route(plan) => Ok(Solid::Route(Box::new(plan.resolve()?))),
        Profile::Tube { diameter, path } => Ok(Solid::Tube(crate::sweep::rail::Tube::resolve(
            *diameter, path,
        )?)),
        Profile::Sweep(s) => {
            s.check()?;
            Ok(Solid::Sweep(s.clone()))
        }
        Profile::Plate {
            size,
            bore,
            socket,
            bevel,
        } => {
            if bore.is_some() && socket.is_some() {
                return Err("only one row of cuts per plate is supported".into());
            }
            let hex = socket.is_some();
            let [width, depth, height] = crate::outline::box_size(*size, *bevel)?;
            let bevel = bevel.mm();
            let mut holes = Vec::new();
            if let Some((id, d)) = bore.as_ref().or(socket.as_ref()) {
                if part.on.is_some() {
                    return Err("unsupported drill pattern on repeated plate".into());
                }
                let l = row(rows, id)?;
                let radius = d.positive("cut size")?.mm() / if hex { 3f64.sqrt() } else { 2. };
                if l.pitch - 2. * radius < 1e-6 {
                    return Err("bores overlap or touch".into());
                }
                for (key, xy) in l.keys.iter().zip(&l.centers) {
                    let x = xy[0] - part.at[0].mm();
                    let y = xy[1] - part.at[1].mm();
                    if width / 2. - x.abs() - radius - bevel < 1e-6
                        || depth / 2. - y.abs() - radius * if hex { 3f64.sqrt() / 2. } else { 1. }
                            < 1e-6
                    {
                        return Err(format!("bore {id}.{key} reaches plate boundary"));
                    }
                    holes.push(Bore {
                        hex,
                        key: format!("{id}.{key}"),
                        x,
                        y,
                        radius,
                    })
                }
            }
            Ok(Solid::Plate {
                bevel,
                width,
                depth,
                height,
                holes,
            })
        }
    }
}
pub(crate) fn layouts(d: &Design) -> BTreeMap<String, Layout> {
    let rows = d.features.iter().filter_map(|f| match &f.op {
        Operation::Row(r) => Some((f.name.clone(), layout(r).ok()?)),
        _ => None,
    });
    rows.collect()
}
pub(crate) fn builds(part: &Part, rows: &BTreeMap<String, Layout>) -> bool {
    solid(part, rows).is_ok()
}
fn footprint(l: &Layout, shape: &Solid, x: f64) -> Result<()> {
    let w = match shape {
        Solid::Revolve(b) => b.extent() * 2.,
        Solid::Grooved(_) => return Err("groove after row placement".into()),
        Solid::Cast(_) => return Err("cast after row placement".into()),
        Solid::Composite(c) => c.extent * 2.,
        Solid::Panel(b) => b.stock.extent() * 2.,
        Solid::Dish(b) => b.extent() * 2.,
        Solid::Extrude(b) => b.extent() * 2.,
        Solid::Shell(b) => b.extent * 2.,
        Solid::Cylinder { radius, .. } => radius * 2.,
        Solid::Plate { width, .. } => *width,
        Solid::Sweep(s) => s.extent() * 2.,
        Solid::Sheet(s) => s.extent() * 2.,
        Solid::Route(t) => t.extent * 2.,
        Solid::Tube(t) => t.extent() * 2.,
    };
    if w + 2. * x.abs() > l.footprint.mm() + 1e-9 {
        return Err("part extends outside the declared row footprint".into());
    }
    Ok(())
}
fn build(scene: &mut Scene, name: &str, p: &Part) -> Result<()> {
    let parent = p.on.as_deref().map(|s| row(&scene.rows, s)).transpose()?;
    if let Some((key, _)) = &p.tint {
        if !parent.is_some_and(|l| l.keys.contains(key)) {
            return Err(format!("unknown tint member {key}"));
        }
    }
    let count = parent.map_or(1, |l| l.keys.len());
    if scene.instances.len() + count > MAX_INSTANCES {
        return Err("scene exceeds 2048 instances".into());
    }
    let shape = Arc::new(solid(p, &scene.rows)?);
    let [x, y, z] = p.at.map(Length::mm);
    if let Some(l) = parent {
        footprint(l, &shape, x)?;
    }
    for i in 0..count {
        let mut color = p.color;
        let (path, at) = if let Some(l) = parent {
            let key = &l.keys[i];
            if let Some((k, t)) = &p.tint {
                if k == key {
                    color = *t
                }
            }
            let [u, v] = l.centers[i];
            (
                format!("{}.{}.{}", p.on.as_ref().unwrap(), key, name),
                [u + x, v + y, z],
            )
        } else {
            (name.into(), [x, y, z])
        };
        scene.instances.push(Instance {
            frame: crate::frame::IDENTITY,
            parent: None,
            path,
            at,
            color,
            finish: None,
            solid: shape.clone(),
        });
    }
    Ok(())
}

pub fn evaluate(d: &Design) -> Result<Scene> {
    if !valid_name(&d.name) {
        return Err("bad design identifier".into());
    }
    let mut scene = Scene {
        collections: BTreeMap::new(),
        nodes: vec![],
        name: d.name.clone(),
        rows: BTreeMap::new(),
        instances: vec![],
        seats: vec![],
        fits: vec![],
        materials: vec![],
        drafted: vec![],
    };
    let mut seen = BTreeSet::new();
    for f in &d.features {
        if !f.has_valid_name() || !seen.insert(&f.name) {
            return Err(format!("invalid or duplicate name {}", f.name));
        }
        if let Operation::Material(program) = &f.op {
            if scene.materials.len() >= 16 {
                return Err("at most 16 materials".into());
            }
            scene.materials.push(program.clone());
        }
        if let Operation::Row(r) = &f.op {
            scene.rows.insert(
                f.name.clone(),
                layout(r).map_err(|e| format!("line {} ({}): {e}", f.line, f.name))?,
            );
        }
    }
    let mut shapes = BTreeMap::new();
    let mut total_bores = 0;
    let mut palette = BTreeMap::new();
    let mut named = BTreeMap::new();
    let mut recipes = BTreeSet::new();
    let mut default = None;
    // Local builds depend only on validated rows and the feature itself.
    // Report independent failures together. Never resolve references,
    // check fits or publish a scene if even one local build failed.
    let mut problems = Vec::new();
    for f in &d.features {
        if problems.len() == 8 {
            break;
        }
        if let Operation::Finish { surface, .. } | Operation::PartFinish { surface, .. } = &f.op {
            if surface.metallic > 100
                || surface.roughness > 100
                || surface.crease > 90
                || surface.effect.is_some_and(|(_, a)| a > 100)
            {
                return Err(format!(
                    "line {} ({}): surface percentages must be 0..100 and crease 0..90",
                    f.line, f.name
                ));
            }
            if let Some((crate::design::Effect::BrightGlow(n), _)) = surface.effect {
                if !(2..=100).contains(&n) {
                    return Err("bright glow multiplier must be 2..100".into());
                }
            }
            if !(1000..=3000).contains(&surface.ior_milli) {
                return Err(format!(
                    "line {} ({}): index of refraction must be 1..3",
                    f.line, f.name
                ));
            }
            if surface.gradient.is_some_and(|g| g.axis > 2) {
                return Err(format!(
                    "line {} ({}): invalid gradient axis",
                    f.line, f.name
                ));
            }
            if let Some(g) = surface.gradient {
                let mut previous = 0;
                for (at, _) in g.stops {
                    if at != 0 && (at <= previous || at >= 100) {
                        return Err("use increasing gradient stops inside 0..100".into());
                    }
                    previous = if at == 0 { 100 } else { at };
                }
                if !matches!(g.wave, [0, 0] | [1..=64, 1..=100]) {
                    return Err("wave needs 1..64 periods and 1..100 percent amplitude".into());
                }
            }
            if let Some(t) = surface.texture {
                t.repeat.positive("tile size")?;
                if let crate::design::Pattern::Procedural(r) = t.pattern {
                    r.height.positive("tile height")?;
                    if r.wear > 100 || r.relief > 100 || r.scatter > 100 {
                        return Err("procedural tiles require percentages in 0..100".into());
                    }
                    if r.dyes.is_some() && surface.gradient.is_some() {
                        return Err("choose either dyes or a gradient".into());
                    }
                    if let Motif::Field(_) | Motif::Object(_) = r.motif {
                        let program = scene.material(r).ok_or("missing material definition")?;
                        if matches!(r.motif, Motif::Object(_)) {
                            if t.axes.is_some() {
                                return Err(
                                    "object materials cannot use a planar projection".into()
                                );
                            }
                            if program.uses_uv {
                                return Err("object fields use local x, y, z in mm. Supply explicit coordinates for tile functions".into());
                            }
                        } else if program.spatial {
                            return Err("use material(name,object) for position, normal or curvature fields".into());
                        }
                        if r.dyes.is_some()
                            || (program.color.is_some() && surface.gradient.is_some())
                        {
                            return Err("choose one color source for a material".into());
                        }
                        if program.metallic.is_some()
                            && matches!(surface.effect, Some((Effect::Glass, _)))
                        {
                            return Err("glass cannot use metallic maps".into());
                        }
                        if program.emission.is_some()
                            && matches!(
                                surface.effect,
                                Some((Effect::Glow | Effect::BrightGlow(_), _))
                            )
                        {
                            return Err("choose either glow or a material emission map".into());
                        }
                    }
                    recipes.insert(r);
                    if recipes.len() > 16 {
                        return Err("at most 16 distinct procedural tiles".into());
                    }
                }
                if t.axes.is_some_and(|[a, b]| a >= b || b > 2) {
                    return Err(format!(
                        "line {} ({}): invalid texture axes",
                        f.line, f.name
                    ));
                }
            }
            if matches!(surface.effect, Some((crate::design::Effect::Glass, _)))
                && surface.metallic != 0
            {
                return Err(format!("line {} ({}): glass requires zero metalness. Use surface(0,10,40) |> glass(92)",f.line,f.name));
            }
            if let Operation::PartFinish { paths, .. } = &f.op {
                if paths.is_empty() {
                    return Err("expected a finish target".into());
                }
                for path in paths {
                    if named.insert(path.as_str(), *surface).is_some() {
                        return Err(format!("line {}: duplicate finish target {path}", f.line));
                    }
                }
                continue;
            }
            let Operation::Finish { colors, .. } = &f.op else {
                unreachable!()
            };
            if (colors.is_empty() && default.replace(*surface).is_some())
                || colors
                    .iter()
                    .any(|&rgb| palette.insert(rgb, *surface).is_some())
            {
                problems.push(format!(
                    "line {} ({}): duplicate finish target",
                    f.line, f.name
                ));
            }
        }
        if let Operation::Instances(batch) = &f.op {
            if let Err(e) = assembly::build(&mut scene, &f.name, batch, &mut shapes) {
                problems.push(format!("line {} ({}): {e}", f.line, f.name));
            }
        }
        if let Operation::Part(p) = &f.op {
            if matches!(p.profile, Profile::Rib(_) | Profile::Groove(_)) {
                continue;
            }
            if let Profile::Plate {
                bore: Some((row_name, _)),
                ..
            }
            | Profile::Plate {
                socket: Some((row_name, _)),
                ..
            } = &p.profile
            {
                if let Some(layout) = scene.rows.get(row_name) {
                    total_bores += layout.keys.len();
                }
                if total_bores > 2048 {
                    return Err("design exceeds 2048 holes".into());
                }
            }
            if let Err(e) = build(&mut scene, &f.name, p) {
                problems.push(format!("line {} ({}): {e}", f.line, f.name));
            }
        }
    }
    if !problems.is_empty() {
        return Err(problems.join("\n"));
    }
    if scene.instances.is_empty() {
        return Err("no solid parts".into());
    }
    for p in &mut scene.instances {
        p.finish = palette.get(&p.color).copied().or(default);
    }
    crate::frame::resolve(d, &mut scene)?;
    dimension::resolve(d, &mut scene)?;
    // Derive strips from the resolved host. They share its frame and stack
    // placement, but each copy samples a different part of the surface.
    let mut strip_budget = 131_072;
    let mut grooves = BTreeMap::new();
    for f in &d.features {
        if let Operation::Part(Part {
            profile: Profile::Groove(cut),
            ..
        }) = &f.op
        {
            grooves
                .entry(&cut.host)
                .or_insert_with(Vec::new)
                .push((f.name.clone(), (**cut).clone()));
            continue;
        }
        let Operation::Part(Part {
            profile: Profile::Rib(w),
            color,
            ..
        }) = &f.op
        else {
            continue;
        };
        let host = scene
            .instances
            .iter()
            .find(|p| p.path == w.host)
            .ok_or_else(|| format!("line {} ({}): unknown rib host {}", f.line, f.name, w.host))?
            .clone();
        let count = w.repeat.map_or(1, |(n, _)| usize::from(n));
        if scene.instances.len() + count > MAX_INSTANCES {
            return Err("too many rib instances".into());
        }
        let strips = crate::sweep::route::rib::build(&host.solid, w, &mut strip_budget)
            .map_err(|e| format!("line {} ({}): {e}", f.line, f.name))?;
        for (i, strip) in strips.into_iter().enumerate() {
            scene.instances.push(Instance {
                path: if w.repeat.is_some() {
                    format!("{}.i{i}", f.name)
                } else {
                    f.name.clone()
                },
                color: *color,
                finish: palette.get(color).copied().or(default),
                solid: Arc::new(Solid::Sheet(Box::new(strip))),
                ..host.clone()
            });
        }
    }
    for (name, cuts) in grooves {
        let host = scene
            .instances
            .iter_mut()
            .find(|p| &p.path == name)
            .ok_or_else(|| format!("unknown groove host {name}"))?;
        let body = crate::sweep::route::groove::build(&host.solid, cuts, &mut strip_budget)
            .map_err(|e| format!("grooves on {name}: {e}"))?;
        host.solid = Arc::new(Solid::Grooved(Box::new(body)));
    }
    for f in &d.features {
        if let Operation::Cast(plan) = &f.op {
            let (cast, consumed) = crate::cast::resolve(&scene, plan, &f.name)
                .map_err(|e| format!("line {} ({}): {e}", f.line, f.name))?;
            scene.instances.retain(|p| !consumed.contains(&p.path));
            scene.instances.push(Instance {
                finish: palette.get(&cast.color).copied().or(default),
                ..cast
            });
        }
    }
    if !named.is_empty() {
        for part in &mut scene.instances {
            if let Some(finish) = named.remove(part.path.as_str()) {
                part.finish = Some(finish);
            }
        }
        if let Some(path) = named.keys().next() {
            return Err(format!("unknown finish part {path}"));
        }
    }
    let mut checked = BTreeSet::new();
    for f in &d.features {
        if let Operation::Fit(fit) = &f.op {
            if !checked.insert(&fit.plate) {
                return Err(format!("duplicate fit for {}", fit.plate));
            }
            let record = crate::fit::verify(&scene, &f.name, fit)
                .map_err(|e| format!("line {} ({}): {e}", f.line, f.name))?;
            scene.fits.push(record);
        }
    }
    Ok(scene)
}
