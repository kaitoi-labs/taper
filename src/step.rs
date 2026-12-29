//! Direct AP214 boundary representation for resolved bodies.
//! A cylinder uses two half-circle edges per cap and two cylindrical faces.
//! Edges are shared with opposite traversal by adjacent face bounds.
use crate::{
    design::Point,
    eval::{Scene, Solid},
    producer::Producer,
};
use std::fmt::Write;
mod assembly;
mod turn;

const OVERSIZE: &str = "STEP assembly exceeds the 128 MiB writing budget";

type Id = i32;
type Ring = Vec<Id>;
struct Shell {
    low: Ring,
    high: Ring,
    sides: Vec<Id>,
}
#[derive(Clone, Copy)]
pub(crate) enum Encoding {
    Independent,
    SharedV3,
    SharedV4,
    SharedV5,
    Shared,
}

// Before bundle-v8 only STEP recorded the package name and version.
// Recover just those values, never a saved design name or whole header.
impl Producer {
    pub(crate) fn recorded(bytes: &[u8]) -> Option<Self> {
        let line = bytes.split(|&b| b == b'\n').nth(3)?;
        let (_, fields) = std::str::from_utf8(line).ok()?.split_once("(''),(''),'")?;
        let (name, version) = fields.strip_suffix("','');")?.split_once("','")?;
        Some(Self {
            legacy: true,
            ..Self::from_fields(name, version)?
        })
    }
}

// Only geometric values are reusable. A vertex, edge or face is a
// topological identity even when all its coordinates happen to agree.
#[derive(PartialEq, Eq, Hash)]
enum Geometry {
    Point([u64; 3]),
    Direction([u64; 3]),
    Axis([Id; 3]),
    Vector(Id),
}
struct Writer {
    grouped: bool,
    values: Option<std::collections::HashMap<Geometry, Id>>,
    frame: crate::frame::Frame,
    text: String,
    n: Id,
}
fn real(x: f64) -> String {
    format!("{x:.12}")
}
fn xyz(v: Point, compact: bool) -> String {
    let [a, b, c] = v.map(|n| {
        let mut s = real(n);
        if compact {
            // Retain the decimal point that distinguishes STEP reals.
            s.truncate(s.trim_end_matches('0').len());
        }
        s
    });
    format!("({a},{b},{c})")
}
fn bits(v: Point) -> [u64; 3] {
    v.map(|x| if x == 0. { 0 } else { x.to_bits() })
}
fn refs(v: &[Id]) -> String {
    v.iter()
        .map(|i| format!("#{i}"))
        .collect::<Vec<_>>()
        .join(",")
}
fn reverse(r: &[Id]) -> Ring {
    r.iter().rev().map(|i| -i).collect()
}
fn flag(v: bool) -> &'static str {
    if v {
        ".T."
    } else {
        ".F."
    }
}
const Z: Point = [0., 0., 1.];
const X: Point = [1., 0., 0.];

impl Writer {
    fn entity(&mut self, s: impl AsRef<str>) -> Id {
        self.n += 1;
        writeln!(self.text, "#{}={};", self.n, s.as_ref()).unwrap();
        self.n
    }
    fn geometry(&mut self, key: Geometry, render: impl FnOnce(bool) -> String) -> Id {
        if let Some(&id) = self.values.as_ref().and_then(|m| m.get(&key)) {
            return id;
        }
        let id = self.entity(render(self.values.is_some()));
        if let Some(map) = self.values.as_mut().filter(|m| m.len() < 4096) {
            map.insert(key, id);
        }
        id
    }
    fn point(&mut self, p: Point) -> Id {
        let p = self.frame.point(p);
        self.geometry(Geometry::Point(bits(p)), |compact| {
            format!("CARTESIAN_POINT('',{})", xyz(p, compact))
        })
    }
    fn direction(&mut self, v: Point) -> Id {
        let v = self.frame.vector(v);
        self.geometry(Geometry::Direction(bits(v)), |compact| {
            format!("DIRECTION('',{})", xyz(v, compact))
        })
    }
    fn axis(&mut self, p: Point, z: Point, x: Point) -> Id {
        let o = self.point(p);
        let axis = self.direction(z);
        let reference = self.direction(x);
        self.geometry(Geometry::Axis([o, axis, reference]), |_| {
            format!("AXIS2_PLACEMENT_3D('',#{o},#{axis},#{reference})")
        })
    }
    fn plane(&mut self, p: Point, z: Point, x: Point) -> Id {
        let a = self.axis(p, z, x);
        self.entity(format!("PLANE('',#{a})"))
    }
    fn vertex(&mut self, p: Point) -> Id {
        let pt = self.point(p);
        self.entity(format!("VERTEX_POINT('',#{pt})"))
    }
    fn line(&mut self, p: Point, d: Point) -> Id {
        let o = self.point(p);
        let axis = self.direction(d);
        let v = self.geometry(Geometry::Vector(axis), |_| format!("VECTOR('',#{axis},1.)"));
        self.entity(format!("LINE('',#{o},#{v})"))
    }
    fn edge(&mut self, a: Id, b: Id, curve: Id) -> Id {
        self.entity(format!("EDGE_CURVE('',#{a},#{b},#{curve},.T.)"))
    }
    fn bound(&mut self, ring: &[Id], outer: bool) -> Id {
        let edges: Vec<_> = ring
            .iter()
            .map(|e| {
                self.entity(format!(
                    "ORIENTED_EDGE('',*,*,#{},{})",
                    e.abs(),
                    flag(*e > 0)
                ))
            })
            .collect();
        let e = self.entity(format!("EDGE_LOOP('',({}))", refs(&edges)));
        let kind = if outer {
            "FACE_OUTER_BOUND"
        } else {
            "FACE_BOUND"
        };
        self.entity(format!("{kind}('',#{e},.T.)"))
    }
    fn face(&mut self, surface: Id, loops: &[Ring], sense: bool) -> Id {
        let bounds: Vec<_> = loops
            .iter()
            .enumerate()
            .map(|(i, r)| self.bound(r, i == 0))
            .collect();
        self.entity(format!(
            "ADVANCED_FACE('',({}),#{surface},{})",
            refs(&bounds),
            flag(sense)
        ))
    }
    // A rectangular outer boundary or an exact circular outer/inner boundary.
    fn walls(&mut self, base: Point, h: f64, profile: Outline, outer: bool) -> Shell {
        self.trimmed_walls(base, h, profile, outer, None)
    }
    fn trimmed_walls(
        &mut self,
        base: Point,
        h: f64,
        profile: Outline,
        outer: bool,
        mut front: Option<Vec<Ring>>,
    ) -> Shell {
        let [x, y, z] = base;
        let points = match profile {
            Outline::Polygon(ref pts) => pts.iter().map(|v| [x + v[0], y + v[1], z]).collect(),
            Outline::Round(r) if front.is_some() => vec![[x, y - r, z], [x, y + r, z]],
            Outline::Round(r) => vec![[x + r, y, z], [x - r, y, z]],
        };
        let mut up = vec![];
        let mut low = vec![];
        let mut high = vec![];
        let mut sides = vec![];
        let mut vertices = vec![];
        for &p in &points {
            let a = self.vertex(p);
            let b = self.vertex([p[0], p[1], z + h]);
            let line = self.line(p, Z);
            up.push(self.edge(a, b, line));
            vertices.push((a, b));
        }
        let mut surfaces = vec![];
        for (i, &p) in points.iter().enumerate() {
            let j = (i + 1) % points.len();
            let q = points[j];
            let (bottom, top, surface) = match profile {
                Outline::Round(r) => {
                    let a = self.axis(base, Z, X);
                    let b = self.axis([x, y, z + h], Z, X);
                    let l = self.entity(format!("CIRCLE('',#{a},{})", real(r)));
                    let u = self.entity(format!("CIRCLE('',#{b},{})", real(r)));
                    let s = self.entity(format!("CYLINDRICAL_SURFACE('',#{a},{})", real(r)));
                    (l, u, s)
                }
                Outline::Polygon(..) => {
                    let dx = q[0] - p[0];
                    let dy = q[1] - p[1];
                    let len = dx.hypot(dy);
                    let t = [dx / len, dy / len, 0.];
                    let l = self.line(p, t);
                    let u = self.line([p[0], p[1], z + h], t);
                    let s = self.plane(p, [t[1], -t[0], 0.], t);
                    (l, u, s)
                }
            };
            low.push(self.edge(vertices[i].0, vertices[j].0, bottom));
            high.push(self.edge(vertices[i].1, vertices[j].1, top));
            surfaces.push(surface);
        }
        for (i, &s) in surfaces.iter().enumerate() {
            let j = (i + 1) % points.len();
            let ring = vec![low[i], up[j], -high[i], -up[i]];
            let ring = if outer { ring } else { reverse(&ring) };
            let mut bounds = vec![ring];
            if i == 0 {
                if let Some(v) = &mut front {
                    bounds.append(v);
                }
            }
            sides.push(self.face(s, &bounds, outer));
        }
        Shell {
            low: if outer { reverse(&low) } else { low },
            high: if outer { high } else { reverse(&high) },
            sides,
        }
    }
    // Casts and locally grooved parts keep a shared boundary. Preserve
    // shared point identities instead of exporting independent triangles.
    fn faceted(
        &mut self,
        label: &str,
        vertices: &[Point],
        triangles: &[[u32; 3]],
        sign: f64,
    ) -> crate::Result<Id> {
        // The placement needs any reference direction nonparallel to
        // the normal. Reuse two directions and the polygon's origin.
        let x_axis = self.direction([1., 0., 0.]);
        let y_axis = self.direction([0., 1., 0.]);
        let local = |[x, y, z]: Point| [x * sign, y, z];
        let points: Vec<_> = vertices.iter().map(|&p| self.point(local(p))).collect();
        let mut faces = Vec::with_capacity(triangles.len());
        for mut t in triangles.iter().copied() {
            if sign < 0. {
                t.swap(1, 2);
            }
            let ids = t.map(|i| points[i as usize]);
            let ring = self.entity(format!("POLY_LOOP('',({}))", refs(&ids)));
            let boundary = self.entity(format!("FACE_OUTER_BOUND('',#{ring},.T.)"));
            let [a, b, c] = t.map(|i| local(vertices[i as usize]));
            let x = crate::mesh::sub(b, a);
            let normal = crate::mesh::cross(x, crate::mesh::sub(c, a));
            let length = crate::mesh::dot(normal, normal).sqrt();
            let axis = self.direction(normal.map(|x| x / length));
            let reference = if normal[0].abs() < 0.8 * length {
                x_axis
            } else {
                y_axis
            };
            let origin = ids[0];
            let placement = self.entity(format!(
                "AXIS2_PLACEMENT_3D('',#{origin},#{axis},#{reference})"
            ));
            let plane = self.entity(format!("PLANE('',#{placement})"));
            faces.push(self.entity(format!("FACE_SURFACE('',(#{boundary}),#{plane},.T.)")));
            self.check_size()?;
        }
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(&faces)));
        Ok(self.entity(format!("FACETED_BREP('{label}',#{shell})")))
    }
    // Curved faces of a joined shape. Two faces meet on one edge curve.
    fn skin(&mut self, label: &str, s: &crate::cast::skin::Skin) -> crate::Result<Id> {
        let knots = |n: usize| {
            let m: Vec<_> = (0..=n)
                .map(|i| if i % n == 0 { "4" } else { "1" })
                .collect();
            let k: Vec<_> = (0..=n).map(|i| format!("{i}.")).collect();
            (m.join(","), k.join(","))
        };
        let mut vertices = std::collections::BTreeMap::new();
        let mut edges: Vec<Option<Id>> = vec![None; s.edges.len()];
        let mut find = std::collections::HashMap::new();
        for (k, (line, _)) in s.edges.iter().enumerate() {
            let n = line.len() - 1;
            find.insert((line[0], line[1]), (k, 1, line[n]));
            find.insert((line[n], line[n - 1]), (k, -1, line[0]));
        }
        let mut trace = |w: &mut Self, side: &[u32]| -> crate::Result<Ring> {
            let mut ring = vec![];
            let mut i = 0;
            while i + 1 < side.len() {
                let &(k, sign, end) = find
                    .get(&(side[i], side[i + 1]))
                    .ok_or("missing skin edge")?;
                let id = match edges[k] {
                    Some(id) => id,
                    None => {
                        let (line, poles) = &s.edges[k];
                        let n = line.len() - 1;
                        let [a, b] = [line[0], line[n]].map(|i| {
                            *vertices
                                .entry(i)
                                .or_insert_with(|| w.vertex(s.points[i as usize]))
                        });
                        let ids: Vec<_> = poles.iter().map(|&p| w.point(p)).collect();
                        let (m, k2) = knots(n);
                        let curve = w.entity(format!("B_SPLINE_CURVE_WITH_KNOTS('',3,({}),.UNSPECIFIED.,.F.,.F.,({m}),({k2}),.UNSPECIFIED.)",refs(&ids)));
                        let e = w.edge(a, b, curve);
                        edges[k] = Some(e);
                        e
                    }
                };
                ring.push(sign * id);
                i += side[i..]
                    .iter()
                    .position(|&v| v == end)
                    .ok_or("open skin edge")?;
            }
            Ok(ring)
        };
        let lid = |f: usize| s.caps.iter().any(|c| c.face.facet == f);
        let mut faces = vec![];
        let plain = s
            .patches
            .iter()
            .filter(|p| !lid(p.facet))
            .map(|p| (p, None));
        for (p, cap) in plain.chain(s.caps.iter().map(|c| (&c.face, Some(&c.loops)))) {
            let [n, m] = p.n;
            let ids: Vec<_> = p.poles.iter().map(|&p| self.point(p)).collect();
            let rows: Vec<_> = (0..n + 3)
                .map(|i| {
                    let row: Vec<_> = (0..m + 3).map(|j| ids[j * (n + 3) + i]).collect();
                    format!("({})", refs(&row))
                })
                .collect();
            let ((mu, ku), (mv, kv)) = (knots(n), knots(m));
            let surface = self.entity(format!("B_SPLINE_SURFACE_WITH_KNOTS('',3,3,({}),.UNSPECIFIED.,.F.,.F.,.F.,({mu}),({mv}),({ku}),({kv}),.UNSPECIFIED.)",rows.join(",")));
            let mut rings = vec![];
            match cap {
                None => {
                    let mut ring = vec![];
                    for side in p.sides() {
                        ring.extend(trace(self, &side)?);
                    }
                    rings.push(ring);
                }
                Some(loops) => {
                    for l in loops {
                        // Start where a curve starts.
                        let k = (0..l.len() - 1)
                            .find(|&k| find.contains_key(&(l[k], l[k + 1])))
                            .ok_or("missing skin loop")?;
                        let mut l = l[..l.len() - 1].to_vec();
                        l.rotate_left(k);
                        l.push(l[0]);
                        rings.push(trace(self, &l)?);
                    }
                }
            }
            faces.push(self.face(surface, &rings, true));
            self.check_size()?;
        }
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(&faces)));
        Ok(self.entity(format!("MANIFOLD_SOLID_BREP('{label}',#{shell})")))
    }
    fn body(&mut self, label: &str, at: Point, solid: &Solid, sign: f64) -> Id {
        let [x, y, z] = at;
        let (boundary, h, holes) = match solid {
            Solid::Cast(_)
            | Solid::Grooved(_)
            | Solid::Composite(_)
            | Solid::Shell(_)
            | Solid::Revolve(_)
            | Solid::Panel(_)
            | Solid::Dish(_)
            | Solid::Extrude(_)
            | Solid::Sweep(_)
            | Solid::Sheet(_)
            | Solid::Route(_)
            | Solid::Tube(_) => {
                unreachable!("checked by encode")
            }
            Solid::Plate {
                bevel,
                width,
                depth,
                height,
                holes,
            } => (
                Outline::Polygon(crate::outline::rectangle(
                    -width / 2.,
                    width / 2.,
                    *depth,
                    *bevel,
                    *bevel,
                )),
                *height,
                holes.as_slice(),
            ),
            Solid::Cylinder { radius, height } => (Outline::Round(*radius), *height, &[][..]),
        };
        let wall = self.walls(at, h, boundary, true);
        let mut low = vec![wall.low];
        let mut high = vec![wall.high];
        let mut faces = wall.sides;
        for hole in holes {
            let inner = self.walls(
                [x + sign * hole.x, y + hole.y, z],
                h,
                if hole.hex {
                    Outline::Polygon(crate::outline::polygon(0., 0., hole.radius, 6))
                } else {
                    Outline::Round(hole.radius)
                },
                false,
            );
            low.push(inner.low);
            high.push(inner.high);
            faces.extend(inner.sides);
        }
        let bottom = self.plane(at, Z, X);
        let top = self.plane([x, y, z + h], Z, X);
        faces.push(self.face(bottom, &low, false));
        faces.push(self.face(top, &high, true));
        let shell = self.entity(format!("CLOSED_SHELL('',({}))", refs(&faces)));
        self.entity(format!("MANIFOLD_SOLID_BREP('{label}',#{shell})"))
    }
    fn check_size(&self) -> crate::Result<()> {
        if self.text.len() > 128 * 1024 * 1024 {
            return Err(OVERSIZE.into());
        }
        Ok(())
    }
    // AP214 surface styles refer to existing solids. Keep their geometry
    // records stable and reuse one style per distinct sRGB triple.
    fn paint(&mut self, items: &[(crate::design::Color, Id)], ctx: Id) {
        let mut palette = std::collections::BTreeMap::new();
        let mut styled = Vec::with_capacity(items.len());
        for &(color, id) in items {
            let style = *palette.entry(color).or_insert_with(|| {
                let [r, g, b] = color.map(|c| real(f64::from(c) / 255.));
                let rgb = self.entity(format!("COLOUR_RGB('',{r},{g},{b})"));
                let fill = self.entity(format!("FILL_AREA_STYLE_COLOUR('',#{rgb})"));
                let area = self.entity(format!("FILL_AREA_STYLE('',(#{fill}))"));
                let face = self.entity(format!("SURFACE_STYLE_FILL_AREA(#{area})"));
                let side = self.entity(format!("SURFACE_SIDE_STYLE('',(#{face}))"));
                let both = self.entity(format!("SURFACE_STYLE_USAGE(.BOTH.,#{side})"));
                self.entity(format!("PRESENTATION_STYLE_ASSIGNMENT((#{both}))"))
            });
            styled.push(self.entity(format!("STYLED_ITEM('',(#{style}),#{id})")));
        }
        if !styled.is_empty() {
            self.entity(format!(
                "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',({}),#{ctx})",
                refs(&styled)
            ));
        }
    }
    fn definition(&mut self, name: &str, app: Id) -> (Id, Id) {
        let pc = self.entity(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
        let prod = self.entity(format!("PRODUCT('{name}','{name}','',(#{pc}))"));
        let form = self.entity(format!("PRODUCT_DEFINITION_FORMATION('','',#{prod})"));
        let dc = self.entity(format!(
            "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
        ));
        let pd = self.entity(format!("PRODUCT_DEFINITION('design','',#{form},#{dc})"));
        let shape = self.entity(format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
        (pd, shape)
    }
    fn product(&mut self, name: &str) -> (Id, Id, Id, Id) {
        let app = self.entity("APPLICATION_CONTEXT('automotive design')");
        self.entity(format!("APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"));
        let (pd, shape) = self.definition(name, app);
        let mm = self.entity("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))");
        let rad = self.entity("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))");
        let sr = self.entity("(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())");
        let tol=self.entity(format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),#{mm},'distance_accuracy_value','')"));
        let ctx=self.entity(format!("(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{tol})) GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm},#{rad},#{sr})) REPRESENTATION_CONTEXT('','3D'))"));
        (shape, ctx, pd, app)
    }
}
enum Outline {
    Polygon(Vec<[f64; 2]>),
    Round(f64),
}

/// A turned body has analytic supports. A trimmed bend also needs fitted
/// spline surfaces and seams. Report the same distinction in saved revisions.
pub(crate) enum Delivery {
    Analytic,
    Trimmed,
    Fitted,
    Faceted,
    Unsupported,
}

pub(crate) fn has_grooves(scene: &Scene) -> bool {
    scene
        .parts()
        .iter()
        .any(|p| matches!(p.solid.as_ref(), Solid::Grooved(b) if b.seam.is_none()))
}
pub(crate) fn delivery(scene: &Scene) -> Delivery {
    Encoding::Shared.delivery(scene)
}
impl Encoding {
    pub(crate) fn delivery(self, scene: &Scene) -> Delivery {
        let mut faceted = false;
        let mut result = Delivery::Analytic;
        for p in scene.parts() {
            match p.solid.as_ref() {
                Solid::Sheet(_) | Solid::Sweep(_) | Solid::Tube(_) | Solid::Route(_)
                    if !matches!(self, Self::Shared | Self::SharedV5 | Self::SharedV4) =>
                {
                    return Delivery::Unsupported
                }
                Solid::Cast(c) if c.skin.is_some() => result = Delivery::Fitted,
                Solid::Grooved(b) if b.seam.is_some() => result = Delivery::Fitted,
                Solid::Cast(_) | Solid::Grooved(_) => faceted = true,
                Solid::Panel(_) | Solid::Dish(_) => result = Delivery::Fitted,
                Solid::Revolve(body) if body.pull.is_some() => result = Delivery::Fitted,
                Solid::Sheet(_) | Solid::Sweep(_) | Solid::Tube(_) | Solid::Route(_) => {
                    result = Delivery::Fitted
                }
                Solid::Composite(c)
                    if matches!(result, Delivery::Analytic)
                        && c.bores.iter().any(|b| b.trunk.is_some()) =>
                {
                    result = Delivery::Trimmed
                }
                Solid::Shell(s)
                    if s.sides
                        .iter()
                        .any(|p| matches!(p,crate::turn::wall::Patch::Grip(t) if t.rx!=t.rz)) =>
                {
                    result = Delivery::Fitted
                }
                Solid::Shell(s)
                    if matches!(result, Delivery::Analytic)
                        && s.sides.iter().any(|p| {
                            use crate::turn::wall::Patch;
                            match p {
                                Patch::Grip(_) => true,
                                Patch::Pad(_, cuts) => !cuts.is_empty(),
                                Patch::Hole(_) => s.plan.depth.is_none(),
                            }
                        }) =>
                {
                    result = Delivery::Trimmed
                }
                Solid::Revolve(body)
                    if body
                        .joint()
                        .is_some_and(|(_, t)| !t.profile_arc() || t.rx != t.rz) =>
                {
                    result = Delivery::Fitted
                }
                Solid::Revolve(body)
                    if matches!(result, Delivery::Analytic)
                        && (body.joint().is_some()
                            || body.pad.as_ref().is_some_and(|m| m.trimmed())
                            || body.pattern().is_some_and(|p| {
                                !p.cuts.is_empty()
                                    || p.join.is_some()
                                    || body.radial.as_ref().is_some_and(|n| n.conical_slot())
                            })) =>
                {
                    result = Delivery::Trimmed
                }
                _ => {}
            }
        }
        if faceted {
            Delivery::Faceted
        } else {
            result
        }
    }
}

/// How the STEP writer divides spline surfaces into selectable faces.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepLayout {
    /// Join compatible runs, bounding the size of piecewise linear panels.
    #[default]
    Auto,
    /// Keep the original face boundaries and fitting strategy.
    Separate,
    /// Prefer large editable surfaces, including compact fitted wires.
    Grouped,
}

pub fn encode(scene: &Scene) -> crate::Result<Vec<u8>> {
    encode_with_layout(scene, StepLayout::Auto)
}
pub(crate) fn write(
    scene: &Scene,
    encoding: Encoding,
    producer: &Producer,
) -> crate::Result<Vec<u8>> {
    // Stored revision recipes predate automatic surface grouping.
    export(scene, encoding, producer, StepLayout::Separate)
}
pub fn encode_with_layout(scene: &Scene, layout: StepLayout) -> crate::Result<Vec<u8>> {
    export(scene, Encoding::Shared, &Producer::default(), layout)
}
fn export(
    scene: &Scene,
    encoding: Encoding,
    producer: &Producer,
    layout: StepLayout,
) -> crate::Result<Vec<u8>> {
    if !scene.drafted.is_empty() {
        return Err("STEP needs the authored sizes. Correct what the draft changed first".into());
    }
    // Keep existing deliveries byte-stable. Only a failed, over-budget
    // export may retry with a shared definition for repeated bodies.
    match write_scene(scene, encoding, producer, layout, false) {
        Err(e) if e == OVERSIZE && matches!(encoding, Encoding::Shared) => {
            write_scene(scene, encoding, producer, layout, true)
        }
        result => result,
    }
}
fn write_scene(
    scene: &Scene,
    encoding: Encoding,
    producer: &Producer,
    layout: StepLayout,
    instances: bool,
) -> crate::Result<Vec<u8>> {
    let description = match encoding.delivery(scene) {
        Delivery::Faceted if has_grooves(scene) => "Includes faceted grooved solids",
        Delivery::Faceted => "Includes faceted cast solids",
        Delivery::Analytic => "Analytic solids",
        Delivery::Trimmed => "Analytic surfaces with fitted spline boundaries",
        Delivery::Fitted => "Solids with fitted spline surfaces",
        Delivery::Unsupported => {
            return Err("unsupported STEP surface for twisted sweep; choose a mesh format".into())
        }
    };
    let values = (!matches!(encoding, Encoding::Independent)).then(Default::default);
    let (preprocessor, system) = if producer.legacy {
        (producer.name.clone(), producer.version.clone())
    } else {
        (
            producer.label(),
            format!("{} ({})", producer.title(), producer.url()),
        )
    };
    let mut w=Writer{grouped:false,values,frame:crate::frame::IDENTITY,n:0,text:format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('{description}'),'2;1');\nFILE_NAME('{}.step','1970-01-01T00:00:00',(''),(''),'{}','{}','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN'));\nENDSEC;\nDATA;\n",scene.name(), preprocessor, system)};
    let (shape, ctx, pd, app) = w.product(scene.name());
    let mut assembly = assembly::Parts::default();
    let mut styles = vec![];
    let mut bodies = vec![w.axis([0.; 3], Z, X)];
    for instance in scene.parts() {
        if let Some(values) = &mut w.values {
            values.clear();
        }
        let mut frame = instance.frame;
        let sign = if frame.reflected { -1. } else { 1. };
        frame.origin = frame.point(instance.at);
        frame.axes[0] = frame.axes[0].map(|v| sign * v);
        w.frame = frame;
        if matches!(
            instance.solid.as_ref(),
            Solid::Composite(_)
                | Solid::Revolve(_)
                | Solid::Shell(_)
                | Solid::Extrude(_)
                | Solid::Panel(_)
                | Solid::Dish(_)
        ) {
            // Keep STEP frames right-handed. Asymmetric local features
            // reflect their own Y coordinates inside the body writer.
            if sign < 0. {
                for axis in &mut w.frame.axes[..2] {
                    *axis = axis.map(|x| -x)
                }
            }
        }
        if instances {
            let placement = w.axis([0.; 3], Z, X);
            w.frame = crate::frame::IDENTITY;
            if !assembly.add(instance, placement) {
                continue;
            }
        }
        // Wire fitting can change pole positions. Leave the original fit
        // intact in automatic mode, even in assemblies with grouped skins.
        w.grouped = match layout {
            StepLayout::Auto => match instance.solid.as_ref() {
                Solid::Tube(_) => false,
                // Irregularly spaced height knots on a fair loft can
                // defeat mass integration in readers that skip knots.
                // Uniform spline sections and shallow ruled pairs are
                // still eligible for shared faces.
                Solid::Route(r) => r.is_spline() || !r.is_fair(),
                Solid::Sheet(s) => s.is_fair() || s.groupable(),
                _ => true,
            },
            StepLayout::Separate => false,
            StepLayout::Grouped => true,
        };
        let body = match instance.solid.as_ref() {
            Solid::Cast(c) => match &c.skin {
                Some(s) => w.skin(&instance.path, s)?,
                None => w.faceted(&instance.path, &c.points, &c.facets, sign)?,
            },
            Solid::Grooved(b) if b.seam.is_some() => w.grooved(&instance.path, b, sign)?,
            Solid::Grooved(b) => {
                w.faceted(&instance.path, &b.mesh.vertices, &b.mesh.faces, sign)?
            }
            Solid::Composite(c) => w.composite(&instance.path, c, sign < 0.)?,
            Solid::Shell(s) => w.enclosure(&instance.path, s)?,
            Solid::Sweep(s) => w.swept(&instance.path, s, sign)?,
            Solid::Sheet(s) if w.grouped || s.is_fair() => {
                w.group_sheet(&instance.path, s, sign, layout == StepLayout::Auto)
            }
            Solid::Sheet(s) => w.grid_sheet(&instance.path, s, sign),
            Solid::Route(t) => w.route(&instance.path, t, sign)?,
            Solid::Tube(t) => w.tube(
                &instance.path,
                t,
                sign,
                matches!(encoding, Encoding::Shared),
            )?,
            Solid::Panel(p) => w.panel(&instance.path, &p.stock.boundary, sign < 0., Some(p))?,
            Solid::Dish(d) => w.dish(&instance.path, d, sign < 0.)?,
            Solid::Extrude(e) => w.prisms(&instance.path, &e.boundary, sign < 0.)?,
            Solid::Revolve(body) => {
                if let Some(p) = &body.pull {
                    w.formed(&instance.path, body, p, sign)?
                } else if let Some(b) = &body.boundary {
                    w.prisms(&instance.path, b, sign < 0.)?
                } else if let Some(n) = &body.radial {
                    w.radial(&instance.path, n, sign < 0.)?
                } else {
                    w.turn(&instance.path, body)?
                }
            }
            _ => w.body(&instance.path, [0.; 3], &instance.solid, sign),
        };
        w.check_size()?;
        bodies.push(body);
        styles.push((instance.color, body));
    }
    let rep = if instances {
        assembly.connect(&mut w, &bodies, pd, app, ctx)?
    } else {
        let kind = if scene.parts().iter().all(|p| {
            matches!(&*p.solid, Solid::Cast(c) if c.skin.is_none())
                || matches!(&*p.solid, Solid::Grooved(b) if b.seam.is_none())
        }) {
            "FACETED_BREP_SHAPE_REPRESENTATION"
        } else if matches!(encoding.delivery(scene), Delivery::Faceted) {
            "SHAPE_REPRESENTATION"
        } else {
            "ADVANCED_BREP_SHAPE_REPRESENTATION"
        };
        w.entity(format!("{kind}('',({}),#{ctx})", refs(&bodies)))
    };
    w.entity(format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{rep})"));
    if matches!(encoding, Encoding::Shared | Encoding::SharedV5) {
        w.paint(&styles, ctx);
    }
    w.text.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    w.check_size()?;
    Ok(w.text.into_bytes())
}
