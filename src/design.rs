//! Typed inputs. Integers keep comparisons exact at the supported 1 nanometre grid.
use crate::Result;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Length(i64);
impl Length {
    pub(crate) const MAX: Self = Self(10_000_000_000);

    pub fn nanometres(n: i64) -> Result<Self> {
        if n.unsigned_abs() > Self::MAX.nm() as u64 {
            return Err("length outside ±10 m".into());
        }
        Ok(Self(n))
    }
    pub fn nm(self) -> i64 {
        self.0
    }
    pub fn mm(self) -> f64 {
        self.0 as f64 / 1_000_000.
    }
    pub fn positive(self, field: &str) -> Result<Self> {
        if self.0 < 1000 {
            Err(format!("{field} must be at least 1 um"))
        } else {
            Ok(self)
        }
    }
}
pub(crate) fn checked_degrees(value: i16) -> Result<i16> {
    if value.unsigned_abs() > 720 {
        return Err("angle outside ±720deg".into());
    }
    Ok(value)
}

pub type Color = [u8; 3];

/// One optional optical treatment per surface. Intensities are percentages.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Effect {
    Glass,
    Opacity,
    Glow,
    /// Scale linear emission above the ordinary 0–100% range (2–100×).
    BrightGlow(u8),
    Coat,
}

/// A repeating diffuse tile projected in the part's local coordinates.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Pattern {
    Weave,
    Brush,
    Grain,
    Procedural(Recipe),
}

/// Data only. Dimensions are part-local and intensity controls are percentages.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Recipe {
    pub motif: Motif,
    pub height: Length,
    pub seed: u16,
    pub dyes: Option<[Color; 2]>,
    pub wear: u8,
    pub relief: u8,
    pub scatter: u8,
}
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Motif {
    Wood,
    Stamp,
    Noise,
    /// Index in this design's immutable material table.
    Field(u8),
    Object(u8),
}
pub use crate::material::Program;
impl Recipe {
    pub(crate) fn shape(self, index: usize) -> Option<usize> {
        matches!(self.motif, Motif::Object(_)).then_some(index)
    }
}
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Texture {
    pub pattern: Pattern,
    /// Fixed local axes, or choose the least foreshortened plane per face.
    pub axes: Option<[usize; 2]>,
    pub repeat: Length,
}

/// Two sRGB stops at the extrema of a local axis, mixed in linear light.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Gradient {
    pub axis: usize,
    pub low: Color,
    pub high: Color,
    /// Interior percentage and color pairs, terminated by zero.
    pub stops: [(u8, Color); 6],
    /// Angular periods and amplitude in percent of the axial span.
    pub wave: [u8; 2],
}

/// Linear metalness and roughness in percent, smooth edge threshold in degrees.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Finish {
    /// Index of refraction in thousandths. The glTF default is 1500.
    pub ior_milli: u16,
    pub metallic: u8,
    pub roughness: u8,
    pub crease: u8,
    pub planes: bool,
    pub gradient: Option<Gradient>,
    pub texture: Option<Texture>,
    pub effect: Option<(Effect, u8)>,
}
pub type Point = [f64; 3];

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub keys: Vec<String>,
    pub span: Length,
    pub center: [Length; 2],
    pub margin: Length,
    pub diameter: Length,
    pub gap: Length,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Copy)]
pub enum Boolean {
    Start,
    Union,
    Subtract,
    Intersect,
}
/// End of a through hole in the cutting cylinder's local direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BoreEnd {
    Entry,
    Exit,
}
pub const MAX_NODES: usize = 64;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Operand {
    pub name: String,
    pub profile: Profile,
    pub at: [Length; 3],
    pub degrees: [i16; 3],
    /// Signed sub-degree remainder per axis, in thousandths of a degree.
    pub millidegrees: [i16; 3],
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum RailCut {
    /// Mill a bounded opening from local -Y, after rotation about Z.
    Pocket {
        angle: i16,
        floor: Length,
        fillet: Length,
        outline: Vec<[Length; 2]>,
    },
    /// Several disjoint outlines share one tool axis, depth and fillet.
    Pockets {
        angle: i16,
        floor: Length,
        fillet: Length,
        outlines: Vec<Vec<[Length; 2]>>,
    },
    /// A shared through projection on opposite visible loft walls.
    Pierce {
        angle: i16,
        outlines: Vec<Vec<[Length; 2]>>,
    },
    /// A piece of the parent surface, backed by the pocket floor. Lift
    /// translates the outer face along the tool axis, leaving the back fixed.
    Inlay {
        angle: i16,
        floor: Length,
        lift: Length,
        outline: Vec<[Length; 2]>,
    },
    /// Follow the inner radius between two section landmarks.
    Recess { rails: [u8; 2], floor: u8 },
    /// Keep only the strip between two radii, optionally retreating along both end edges.
    Band {
        rails: [u8; 2],
        radii: [u8; 2],
        margin: u8,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum RibEdge {
    Width(Length),
    Opposite(Vec<(i32, Length)>),
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rib {
    pub host: String,
    pub rise: Length,
    pub edge: RibEdge,
    /// Millidegrees around the section, then host-local Z.
    pub trace: Vec<(i32, Length)>,
    pub embed: Length,
    pub repeat: Option<(u8, Length)>,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Groove {
    pub host: String,
    pub round: Option<Length>,
    pub depth: Length,
    /// Local angle in millidegrees and Z. A loop, or a lower edge with width.
    pub trace: Vec<(i32, Length)>,
    pub width: Option<Length>,
    pub repeat: Option<(u8, Length)>,
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Profile {
    Groove(Box<Groove>),
    Rib(Box<Rib>),
    Panel {
        stock: crate::turn::Blank,
        prisms: std::collections::BTreeMap<String, crate::turn::Prism>,
        form: crate::turn::Form,
    },
    /// Matching outlines from a flat base to a top on a height field.
    Dish {
        levels: Vec<(Length, Vec<[Length; 2]>)>,
        form: crate::turn::Form,
    },
    Compose(Vec<(Boolean, Operand)>),
    /// Select a rim by its cutter, independently of the generated topology.
    Chamfered {
        steps: Vec<(Boolean, Operand)>,
        cutter: String,
        end: BoreEnd,
        width: Length,
    },
    /// A constant-radius round at one end of a named through drill.
    Filleted {
        steps: Vec<(Boolean, Operand)>,
        cutter: String,
        end: BoreEnd,
        radius: Length,
    },
    Shell(crate::turn::wall::Plan),
    Revolve(crate::turn::Revolve),
    Extrude {
        stock: crate::turn::Blank,
        prisms: std::collections::BTreeMap<String, crate::turn::Prism>,
    },
    Plate {
        size: [Length; 3],
        bore: Option<(String, Length)>,
        socket: Option<(String, Length)>,
        bevel: Length,
    },
    Sweep(crate::sweep::Sweep),
    Rolled {
        heights: [Length; 2],
        outline: Vec<[Length; 2]>,
        radius: Length,
        chord: Length,
    },
    Spline {
        net: bool,
        levels: Vec<(Length, Vec<[Length; 2]>)>,
    },
    /// Two independently clamped walls with a tangent span between them.
    SplineBlend {
        net: bool,
        lower: Vec<(Length, Vec<[Length; 2]>)>,
        upper: Vec<(Length, Vec<[Length; 2]>)>,
    },
    Sections {
        slice: Option<[Length; 2]>,
        cut: Option<RailCut>,
        cage: Option<u8>,
        levels: Vec<(Length, Vec<[Length; 2]>)>,
        fair: bool,
    },
    Loft {
        bridge: Option<[Length; 2]>,
        rim: Option<Length>,
        crown: Option<[u8; 2]>,
        fair: bool,
        levels: Vec<[Length; 3]>,
        centers: Vec<[Length; 2]>,
        outline: Vec<[Length; 2]>,
    },
    /// A fair sheet with one profile per window, in author order.
    /// An empty profile selects the built-in slot.
    PatternedSheet {
        windows: Vec<[u8; 5]>,
        outlines: Vec<Vec<[Length; 2]>>,
        thickness: Length,
        rows: Vec<Vec<[Length; 3]>>,
        closed: bool,
    },
    /// Repeat a window layout in equal column spans of one fair sheet.
    TiledSheet {
        tiles: u8,
        windows: Vec<[u8; 5]>,
        outlines: Vec<Vec<[Length; 2]>>,
        thickness: Length,
        rows: Vec<Vec<[Length; 3]>>,
        closed: bool,
    },
    /// A complete fair net with a retained interval of one-based row knots.
    SheetSpan {
        span: [u8; 2],
        thickness: Length,
        rows: Vec<Vec<[Length; 3]>>,
        closed: bool,
    },
    Sheet {
        windows: Vec<[u8; 5]>,
        outline: Vec<[Length; 2]>,
        fair: bool,
        thickness: Length,
        rows: Vec<Vec<[Length; 3]>>,
        closed: bool,
    },
    Route(Box<crate::sweep::route::Plan>),
    Tube {
        diameter: Length,
        path: crate::sweep::rail::Path,
    },
    Cylinder {
        diameter: Length,
        height: Length,
    },
}
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub profile: Profile,
    pub at: [Length; 3],
    pub on: Option<String>,
    pub color: Color,
    pub tint: Option<(String, Color)>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    pub plate: String,
    pub pins: String,
    pub clearance: Length,
    pub tolerance: Length,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Anchor {
    Wall(String, i32, Length),
    /// Wall placement with a matching underside on one member and clearance (radial on cylinders).
    Seat(String, i32, Length, String, Length),
    Patch(String, u8, u8),
    /// Seat clearance on a sheet or loft follows the mounting frame's Z axis.
    PatchSeat(String, u8, u8, String, Length),
}
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub anchor: Option<Box<Anchor>>,
    /// Fixed point of the local mirror and rotation, before translation.
    pub pivot: [Length; 3],
    pub members: Vec<String>,
    pub at: [Length; 3],
    pub degrees: [i16; 3],
    /// Signed sub-degree remainder per axis, in thousandths of a degree.
    pub millidegrees: [i16; 3],
    pub mirror: bool,
}
/// A value bound to a component parameter, in declaration order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Argument {
    Length(Length),
    Color(Color),
}

/// A specialized, reusable definition. Coordinates in each member are local.
#[derive(Debug, Clone, PartialEq)]
pub struct Component {
    pub name: String,
    pub arguments: Vec<Argument>,
    pub members: Vec<(String, Part)>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Site {
    pub key: String,
    pub at: [Length; 3],
}
#[derive(Debug, Clone, PartialEq)]
pub enum Placement {
    Sites(Vec<Site>),
    /// Rotate the whole component around a local coordinate axis.
    Ring {
        axis: usize,
        count: usize,
    },
    Row(String),
}
#[derive(Debug, Clone, PartialEq)]
pub struct Instances {
    pub template: std::sync::Arc<Component>,
    pub placement: Placement,
    /// Give each placement its own local frame, shared by all its members.
    pub grouped: bool,
    /// Only the named occurrence changes material, never the shared solid.
    pub colors: std::collections::BTreeMap<(String, String), Color>,
}
pub const MAX_INSTANCES: usize = 2048;

/// Sections use local Z. Heights and gaps use world Z unless the last
/// operand names the part whose positive local Z sets the direction.
#[derive(Debug, Clone, PartialEq)]
pub enum Measure {
    X(String),
    Y(String),
    Z(String),
    Height(String),
    Gap(String, String),
    Clearance(String, String, Length),
    Diameter(String, Length),
    Bore(String, Length),
    HeightAlong(String, String),
    GapAlong(String, String, String),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Equal,
    Minimum,
    Stack,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Dimension {
    pub measure: Measure,
    pub relation: Relation,
    pub value: Length,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Casting {
    pub members: Vec<String>,
    pub intersect: Vec<String>,
    pub edge_on: Vec<String>,
    /// Nominal distance-field treatments at operand junctions.
    pub fillet: Length,
    pub bevel: Length,
    /// Inward wall thickness, before cutting exterior openings.
    pub shell: Length,
    pub cutters: Vec<String>,
    pub pitch: Length,
    pub blend: Length,
    /// Width on entry to the accumulated solid, keyed by a single incoming member.
    pub member_blends: std::collections::BTreeMap<String, Length>,
    pub subdivide: u8,
    pub adapt: Length,
    /// Accuracy of curved faces. Zero keeps facets.
    pub smooth: Length,
    pub color: Option<Color>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Operation {
    Cast(Casting),
    Material(std::sync::Arc<Program>),
    /// Match final instance colors after overrides. An empty palette is the scene default.
    Finish {
        surface: Finish,
        colors: Vec<Color>,
    },
    /// Apply after placement and casting, preserving the CAD color.
    PartFinish {
        surface: Finish,
        paths: Vec<String>,
    },
    Dimension(Dimension),
    Instances(Instances),
    Group(Group),
    Fit(Fit),
    Row(Row),
    Part(Part),
}
#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    pub name: String,
    pub line: usize,
    pub op: Operation,
}
impl Feature {
    /// Expanded assertions are diagnostics, never selectable part names.
    /// Qualify the rule separately from the collection and its stable site key.
    pub(crate) fn has_valid_name(&self) -> bool {
        if let Operation::Dimension(d) = &self.op {
            if let Some((site, rule)) = self.name.split_once(':') {
                return d.relation != Relation::Stack
                    && valid_name(rule)
                    && site
                        .split_once('.')
                        .is_some_and(|(owner, key)| valid_name(owner) && valid_name(key));
            }
        }
        valid_name(&self.name)
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Design {
    pub name: String,
    pub features: Vec<Feature>,
}
pub fn valid_name(s: &str) -> bool {
    s.len() <= 48
        && s.starts_with(|c: char| c.is_ascii_alphabetic())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
