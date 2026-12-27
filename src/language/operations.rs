//! Field names, bounds, signatures and lowering shared by both syntaxes.
use super::*;

pub(super) const WINDOW: Field = field(
    "window", &[Count, Count, Count, Count, Count], true,
    "through opening on fair sheet. u0,v0,u1,v1 in whole percent of column and row spans (1..99), round 0..100 percent of each half extent. Use disjoint boxes, at most 64 openings including repeats. Closed sheets allow u0 > u1 across the wrap. Leave two clear control columns"
);
pub(super) const AT: Field = field(
    "at",
    &[Dim, Dim, Dim],
    true,
    "bottom center or offset from each row anchor, defaults to the local origin",
);
pub(super) const ON: Field = field("on", &[Id], true, "repeat this part at a named row");
pub(super) const COLOR: Field = field(
    "color",
    &[Rgb],
    true,
    "preview color, six sRGB hexadecimal digits",
);
pub(super) const TINT: Field = field("tint", &[Id, Rgb], true, "override one member by key");
pub(super) const RADIAL: Field = field(
    "radial",
    &[Count, Angle],
    true,
    "equally spaced outward axes, starting angle from +X",
);
pub(super) const RELIEF: Field = field(
    "relief",
    &[Named("start"), Named("end"), Named("depth"), Named("ramp"), NamedAngle("span")],
    true,
    "on one outer band, negative depth cuts inward, positive depth raises the radius. Start and end include both axial ramps. Span is the full angle in degrees",
);
pub(super) const CUT: Field = field(
    "cut",
    &[
        Named("diameter"), Named("z"),
        Optional("offset","0mm", KindUnit::Length),
        Optional("tilt","0deg", KindUnit::Rotation),
    ],
    true,
    "repeat at distinct heights. Straight holes may intersect each other and the rim slot. One centered tilt on a single axis opens a near wall. For two axes, offset along local Y and tilt about local Y through cylindrical or conical walls. Centered tilted drills can cross a step, or two of equal diameter can cross inside a straight annular wall",
);
pub(super) const SLOT: Field = field(
    "slot",
    &[Named("width"), Named("depth")],
    true,
    "flat-bottom slots down from an annular rim with cylindrical or conical walls",
);
pub(super) const ADD: Field = field(
    "join",
    &[Named("diameter"), Named("z"), Named("end"),Optional("tilt","0deg",KindUnit::Rotation),Optional("blend","0mm", KindUnit::Length)],
    true,
    "radial cylinder. z at axis, end at lip center in radial projection. Optional tilt about local Y, pair with a centered cut at matching z and tilt. Optional blend sets the tangent root setback. Horizontal branches can span contiguous cylindrical or conical faces. Overlapping straight drills must cover the axis and fit the lip. On a horizontal blend, shift a single parallel drill in z to open the lip inside the footprint. Across several faces the drill must cover the axis and leave part of the lip. Keep a clear inner bore",
);
pub(super) const FILLET: Field = field("fillet", &[EdgeName, Dim], true,
    "repeat for local Z edges of a box or a named rectangular tool. Use frontLeft, frontRight, backRight or backLeft (front is -Y, left is -X), then radius. Use vertical for all four. Example fillet(slot.frontLeft,2mm)");
pub(super) const ROUND: Field = field(
    "round",
    &[Dim],
    true,
    "round the off-axis corners of a right-angled section",
);
pub(super) const PATH: Field = field(
    "joinPath",
    &[Points],
    true,
    "four cubic Bezier control points (x,z) from the lower to upper wall anchor, used with tube",
);
pub(super) const TUBE: Field = field(
    "tube",
    &[Named("width"), Named("start"), Named("end")],
    true,
    "transverse width and in-plane diameters at the start and end of joinPath",
);
pub(super) const PAD: Field = field(
    "joinPad",
    &[
        Named("x"),
        Named("z"),
        Named("width"),
        Named("thickness"),
        Optional("bore", "0mm", KindUnit::Length),
    ],
    true,
    "round-ended plate along +X on an exterior wall, including slopes and rounds. Optional vertical bore at (x,0,z). For independent cuts through the nose into a cavity, omit bore and use radial(1,0deg) with centered cuts",
);
pub(super) const JOIN: Field = field(
    "joinArc",
    &[
        Named("x"),
        Named("z"),
        Named("rx"),
        Named("rz"),
        Named("diameter"),
    ],
    true,
    "attach a round tube on a half ellipse in XZ. Endpoint centers are at (x,0,z ± rz). rx sets horizontal reach from x. Diameter sets grip thickness. Embed each end in one cylindrical or conical outer band, clear of profile corners and the cavity",
);
pub(super) fn turned(a: &Args, section: crate::turn::Section) -> Operation {
    use crate::turn::Join;
    part(
        a,
        Profile::Revolve(crate::turn::Revolve {
            section,
            prisms: BTreeMap::new(),
            round: a.get(ROUND.name).map_or(Length::default(), |v| v.dims[0]),
            join: a
                .get(JOIN.name)
                .map(|v| Join::Arc(v.array()))
                .or_else(|| a.get(PAD.name).map(|v| Join::Pad(v.array())))
                .or_else(|| {
                    a.get(PATH.name)
                        .map(|v| Join::Path(Box::new(v.array()), a[TUBE.name].array()))
                }),
            radial: a.get(RADIAL.name).map(|p| {
                Box::new(crate::turn::Pattern {
                    count: p.counts[0],
                    degrees: p.angles[0],
                    relief: a.get(RELIEF.name).map(|v| {
                        let [start, end, depth, ramp] = v.array();
                        crate::turn::Relief {
                            start,
                            end,
                            depth,
                            ramp,
                            span: v.angles[0],
                        }
                    }),
                    slot: a.get(SLOT.name).map(Value::array),
                    cuts: a
                        .get(CUT.name)
                        .map(|v| {
                            v.dims
                                .as_chunks::<3>()
                                .0
                                .iter()
                                .zip(&v.angles)
                                .map(|(&[diameter, z, offset], &tilt)| crate::turn::Cut {
                                    diameter,
                                    z,
                                    offset,
                                    tilt,
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    join: a.get(ADD.name).map(|v| {
                        let [diameter, z, end, blend] = v.array();
                        crate::turn::Boss {
                            diameter,
                            z,
                            end,
                            blend,
                            tilt: v.angles[0],
                        }
                    }),
                })
            }),
        }),
    )
}
pub(super) const FUSE: Field = field("joinPrism", &[Extrusion], true, "add");
const TRIM: Field = field("cutPrism", &[Extrusion], true, "subtract");
const DISK_ARGS: &[Kind] = &[
    Named("low"),
    Named("high"),
    Named("x"),
    Named("y"),
    Named("diameter"),
];
pub(super) const BOSS: Field = field("joinCylinder", DISK_ARGS, true, "add");
pub(super) const DRILL: Field = field("cutCylinder", DISK_ARGS, true, "subtract");
pub(super) const WEB: Field = field("joinWeb", &[
    Named("low"), Named("high"), Named("x"), Named("y"), Named("width"), Named("radius"),
], true, "Add a radial tab on one outside cylindrical wall. (x,y) is the end midpoint. Width is across the tab. Radius blends both sides into the wall.");
pub(super) const PRISM_STAGES: [Field; 5] = [FUSE, TRIM, BOSS, DRILL, WEB];
pub(super) const STEPS: &str = "steps";
pub(super) const SOLID: &str = "solid";
pub(super) const MILLIMETRES: &str = "mm";
pub(super) fn profile_guide() -> String {
    format!("For revolve, use 3 to {} counterclockwise (radius,height) pairs. Optional first argument {SOLID} adds horizontal axis caps to 2 to {} outside points, bottom to top. Optional {MILLIMETRES} before the pairs gives bare numeric coordinates millimeter units. Example revolve({SOLID},{MILLIMETRES},(8,0),(6,12),(9,18)). Expressions still need units. Put {STEPS} after the options to accumulate height changes, e.g. revolve({SOLID},{MILLIMETRES},{STEPS},(7,0),(7,h),(9,3)) ends at h+3mm. Each radius stays absolute.", crate::turn::MAX_POINTS, crate::turn::MAX_POINTS - 2)
}
pub(super) const PROFILE: Field = field(
    "profile",
    &[Points],
    false,
    "counterclockwise radius-height loop, bottom at 0 mm. Keep axis caps flat",
);
pub(super) const HOLLOW: Field = field(
    "hollow",
    &[Named("wall"), Named("base")],
    true,
    "open top with wall and base thickness",
);
pub(super) const EXTRUDE: Field = field(
    "blank",
    &[Extrusion],
    false,
    "low and high Z, then two opposite XY corners or one simple XY outline, including concave corners",
);
pub(super) fn prism_input(v: &Value, rolled: bool) -> ([Length; 2], Vec<[Length; 2]>) {
    let pairs = v.dims.as_chunks::<2>().0;
    let ring = match &pairs[1..] {
        &[[x, y], [u, v]] => vec![[x, y], [u, y], [u, v], [x, v]],
        points if !rolled => points.to_vec(),
        // A symmetric S-curve can sample its exact inflection on a straight
        // chord. Keep reversals and repeats for validation. Never change a
        // loft's point correspondence by filtering the shared input rows.
        points => {
            let n = points.len();
            (0..n)
                .filter_map(|i| {
                    let [a, b, c] = [points[(i + n - 1) % n], points[i], points[(i + 1) % n]];
                    let before = |j: usize| i128::from(b[j].nm() - a[j].nm());
                    let after = |j: usize| i128::from(c[j].nm() - b[j].nm());
                    let between = (a < b && b < c) || (a > b && b > c);
                    (!between || before(0) * after(1) != before(1) * after(0)).then_some(b)
                })
                .collect()
        }
    };
    (pairs[0], ring)
}
pub(super) const SKIN: Field = field("skin", &[Space], true, "height offsets from a shared Bezier grid. Give 2 to 4 (y,@row) pairs, each row containing 2 to 4 (x,z) poles. Both axes must be evenly spaced and cover the outline");
const DATUM: Field = field(
    "datum",
    &[Dim],
    true,
    "levels at or below this Z stay flat. The remaining levels follow skin together",
);
fn form(a: &Args) -> crate::turn::Form {
    let rows = a.get("skin").map(|v| {
        v.dims
            .iter()
            .copied()
            .zip(v.rings.iter().cloned())
            .collect()
    });
    crate::turn::Form {
        rows: rows.unwrap_or_default(),
        datum: a.get("datum").map(|v| v.dims[0]),
        bowl: a.get("bowl").map(|v| v.ids[0].clone()),
        print: false,
    }
}
pub(super) const OPS: &[Spec] = &[
    Spec {
        name: "extrude",
        constructor: Some(("extrude", &[EXTRUDE.name])),
        fields: &[
            EXTRUDE,
            SKIN, DATUM,
            field("bowl", &[Id], true, "replace a named blind cutCylinder floor by a hemisphere below it. The equator stays flat. With skin it sets the default datum"),
            field("fitRoll", &[Dim, Dim, Dim], true, "fit a constant rim radius between a minimum and a maximum, then chord tolerance. Use roll for a fixed size"),
            field("roll", &[Dim, Dim], true, "roll both end rims of a single outline. Supply radius and chord tolerance. Keeps planar sides and mitered corners. No added tools"),
            Field {
                help: "tangent arcs on all vertical polygon corners, including reentrant corners. End rims stay sharp",
                ..ROUND
            },
            AT, ON, COLOR, TINT,
        ],
        lower: |a| {
            let (heights, outline) = prism_input(&a[EXTRUDE.name], a.contains_key("roll"));
            if let Some(v) = a.get("roll") {
                return part(a, Profile::Rolled { heights, outline, radius: v.dims[0], chord: v.dims[1] });
            }
            let stock = match a.get(ROUND.name) {
                Some(v) => crate::turn::Blank::RoundedPolygon { heights, outline, radius: v.dims[0] },
                None => crate::turn::Blank::Polygon { heights, outline },
            };
            let prisms = BTreeMap::new();
            if a.contains_key("skin") || a.contains_key("bowl") {
                return part(a, Profile::Panel { stock, prisms, form: form(a) });
            }
            part(a, Profile::Extrude { stock, prisms })
        },
    },
    Spec {
        name: "revolve",
        constructor: Some(("revolve", &["profile"])),
        fields: &[
            PROFILE, field("pull",&[Angle,Angle,Dim,Dim,Dim,Dim],true,"form a rim on a plain profile. Direction from +X, angular half-width, start and end heights, outward reach, drop smaller than the height span"), ROUND, JOIN, PAD, PATH, TUBE, RADIAL, RELIEF, CUT, ADD, SLOT, AT, ON, COLOR,
            TINT,
        ],
        lower: |a| {
            let points = a[PROFILE.name].dims.as_chunks::<2>().0.to_vec();
            use crate::turn::Section;
            let section=if let Some(p)=a.get("pull"){
                Section::Pulled(points,[p.angles[0],p.angles[1]],std::array::from_fn(|i|p.dims[i]))
            }else{Section::Path(points)};
            turned(a,section)
        },
    },
    Spec {
        name: "cast",
        constructor: None,
        fields: &[
            field("members", &[Members], false, "placed parts in order. After the first, path:width overrides blend for one part as it joins the accumulated body (0 to 12 pitches). Replaces inputs and inherits the first color"),
            field("intersect", &[Paths], true, "retain only the common volume of the joined members and each placed operand, before subtraction. Keep one connected solid"),
            field("fillet", &[Dim], true, "round cast junctions with a nominal radius of 2 to 12 pitches. Use without bevel, blend or smooth"),
            field("bevel", &[Dim], true, "straight setback at cast junctions, 2 to 12 pitches. Use without fillet, blend or smooth"),
            field("shell", &[Dim], true, "offset the assembled surface inward by 4 to 24 pitches. Leave one connected cavity with clearance through bends. Open it with a cutter. Omit smooth"),
            field("edgeOn", &[Paths], true, "limit fillet or bevel to these incoming cast operands. Each key must also appear in members (after the first), intersect or cutters"),
            field("cutters", &[Paths], true, "subtract these placed parts after blending. Keep an opening to the exterior"),
            field("pitch", &[Dim], false, "sampling step of the new faceted solid. Resolve the thinnest wall with at least four steps. Independent of export chord"),
            field("blend", &[Dim], true, "width of the smooth union in distance space. Zero for a hard union. May bridge gaps or swell fine features"),
            field("adapt", &[Dim], true, "reduce the final subdivision on flat regions. Local flatness threshold up to a quarter pitch. Zero keeps every facet"),
            field("subdivide", &[Count], true, "one or two Catmull-Clark refinements of the whole shell. Rounds edges and may shrink features. Omit for no subdivision"),
            field("smooth", &[Dim], true, "store the result as a few curved faces within this distance of the joined shape, 10um or more. Replaces the facets in every format. Zero keeps them"),
            COLOR,
        ],
        lower: |a| Operation::Cast(Casting {
            members:a["members"].ids.clone(),
            member_blends:a["members"].member_blends.clone(),
            intersect:a.get("intersect").map(|v|v.ids.clone()).unwrap_or_default(),
            fillet:a.get("fillet").map_or(Length::default(),|v|v.dims[0]),
            bevel:a.get("bevel").map_or(Length::default(),|v|v.dims[0]),
            shell:a.get("shell").map_or(Length::default(),|v|v.dims[0]),
            edge_on:a.get("edgeOn").map(|v|v.ids.clone()).unwrap_or_default(),
            cutters:a.get("cutters").map(|v|v.ids.clone()).unwrap_or_default(),
            pitch:a["pitch"].dims[0],
            blend:a.get("blend").map_or(Length::default(),|v|v.dims[0]),
            adapt:a.get("adapt").map_or(Length::default(),|v|v.dims[0]),
            smooth:a.get("smooth").map_or(Length::default(),|v|v.dims[0]),
            subdivide:a.get("subdivide").map_or(0,|v|v.counts[0]),
            color:a.get("color").map(|v|v.color),
        }),
    },
    Spec {
        name: "group",
        constructor: None,
        fields: &[
            field("members", &[Keys], false, "names of parts or child groups"),
            field("wall", &[Id,Angle,Dim], true, "host, angle and local height on a cylinder or fair numeric loft. X follows increasing angle and Z points out"),
            field("seat", &[Id,Dim], true, "centered box member and clearance. Radial on a cylinder, along local Z for a fitted underside on an oval or crowned loft or a fair patch. Top stays flat"),
            field("patch", &[Id,Count,Count], true, "host and two percentages (1 to 99) along columns and rows on the front of an untrimmed fair sheet. X follows columns and Z points out"),
            Field {
                help: "group translation in the parent frame, defaults to the origin",
                optional: true,
                ..AT
            },
            field(
                "rotate",
                &[Angle, Angle, Angle],
                true,
                "local X, Y then Z in degrees (0.001deg grid or angle parameter)",
            ),
            field(
                "pivot",
                &[Dim, Dim, Dim],
                true,
                "fixed local point of mirror and rotation, defaults to 0 0 0. Use the pin center in the rest pose. at adds translation last",
            ),
            field("mirror", &[Flag], true, "reflect local X before rotation"),
        ],
        lower: |a| {
            let angles=a.get("rotate").map_or([0;3],|v|v.rotation);
            use crate::design::Anchor;
            Operation::Group(Group {
                anchor:a.get("wall").map(|v| {
                    let host = v.ids[0].clone();
                    match a.get("seat") {
                        Some(p) => Anchor::Seat(host,v.turns[0],v.dims[0],p.ids[0].clone(),p.dims[0]),
                        None => Anchor::Wall(host,v.turns[0],v.dims[0]),
                    }
                })
                    .or_else(||a.get("patch").map(|v| {
                        let host = v.ids[0].clone();
                        match a.get("seat") {
                            Some(p) => Anchor::PatchSeat(host,v.counts[0],v.counts[1],p.ids[0].clone(),p.dims[0]),
                            None => Anchor::Patch(host,v.counts[0],v.counts[1]),
                        }
                    })).map(Box::new),
                pivot: a.get("pivot").map_or([Length::default();3],|v|v.array()),
                members: a["members"].ids.clone(),
                at: a.get("at").map_or([Length::default();3],|v|v.array()),
                degrees: angles.map(|v| (v/1000) as i16),
                millidegrees: angles.map(|v| (v%1000) as i16),
                mirror: a.get("mirror").is_some_and(|v| v.flag),
            })
        },
    },
    Spec {
        name:"helix",
        constructor:Some(("helix",&["diameter","radius","rise","turns"])),
        fields:&[
            field("diameter",&[Dim],false,"wire diameter"),
            field("radius",&[Dim],false,"centerline radius, start on +X"),
            field("rise",&[Dim],false,"total rise between end centers"),
            field("turns",&[Count],false,"1 to 96 complete turns"),
            field("left",&[Flag],true,"reverse winding about Z"),
            AT, ON, COLOR, TINT,
        ],
        lower: |a| part(a,Profile::Tube{diameter:a["diameter"].dims[0],path:crate::sweep::rail::Path::Helix{radius:a["radius"].dims[0],rise:a["rise"].dims[0],turns:a["turns"].counts[0],left:a.get("left").is_some_and(|v|v.flag)}}),
    },
    Spec {
        name:"groove",
        constructor:Some(("groove",&["host","depth","trace"])),
        fields:&[
            field("host",&[Id],false,"standalone cylinder or fair numeric ellipse/crown loft. Keeps the host name, color and placement"),
            field("depth",&[Dim],false,"positive distance inward along the host normal"),
            field("trace",&[Trace],false,"recess in the host. Give a simple loop of (angle,z) points without closing it, or an increasing lower edge with width. From +X toward +Y, use local Z. Fitted STEP when there is room for a seam between cuts"),
            field("width",&[Dim],true,"extend an increasing trace up local Z"),
            field("round",&[Dim],true,"nominal lip radius. Keep below depth and small enough to leave a floor inside the opening"),
            field("repeat",&[Count,Dim],true,"repeat the cut at this local Z pitch. Keep loops separate and clear of both ends"),
        ],
        lower:|a|part(a,Profile::Groove(Box::new(crate::design::Groove{
            host:a["host"].ids[0].clone(),
            depth:a["depth"].dims[0],
            round:a.get("round").map(|v|v.dims[0]),
            trace:a["trace"].turns.iter().copied().zip(a["trace"].dims.iter().copied()).collect(),
            width:a.get("width").map(|v|v.dims[0]),
            repeat:a.get("repeat").map(|v|(v.counts[0],v.dims[0])),
        }))),
    },
    Spec {
        name:"rib",
        constructor:Some(("rib",&["host","rise","trace"])),
        fields:&[
            field("host",&[Id],false,"a single cylinder or numeric ellipse/crown loft, with optional centers and fair. Inherits its placement"),
            field("rise",&[Dim],false,"height above the host along its outward normal"),
            field("trace",&[Trace],false,"raised strip. Give 2 to 32 (angle,z) points. Each 90deg advances one section quadrant from +X toward +Y. Choose width or opposite"),
            field("width",&[Dim],true,"extend an increasing trace up local Z. Span 360deg at matching end heights for a closed band"),
            field("opposite",&[Trace],true,"a matching second edge for a shaped strip. Keep the second edge left of the first in (angle,z) space"),
            field("embed",&[Dim],true,"depth inside the host along its normal, default 0.15mm"),
            field("repeat",&[Count,Dim],true,"1 to 64 copies refitted at a Z pitch greater than width or shaped strip height"),
            COLOR,
        ],
        lower:|a|{
            use crate::design::{Rib, RibEdge};
            let points = |v:&Value| v.turns.iter().copied().zip(v.dims.iter().copied()).collect();
            part(a,Profile::Rib(Box::new(Rib{
                host:a["host"].ids[0].clone(),
                rise:a["rise"].dims[0],
                trace:points(&a["trace"]),
                edge:a.get("opposite").map_or_else(||RibEdge::Width(a["width"].dims[0]),|v|RibEdge::Opposite(points(v))),
                embed:a.get("embed").map_or(Length::nanometres(150_000).unwrap(),|v|v.dims[0]),
                repeat:a.get("repeat").map(|v|(v.counts[0],v.dims[0])),
            })))
        },
    },
    Spec {
        name:"sheet",
        constructor:Some(("sheet",&["thickness","rows"])),
        fields:&[
            field("thickness",&[Dim],false,"total thickness centered on the XYZ samples"),
            field("rows",&[Space],false,"2 to 64 named XYZ profiles in order. Match 2 to 128 points per row by index. Use 3 or more for a loop"),
            field("symmetry",&[Id],true,"x, y or z. Reflect from the first row or column on coordinate zero. For closed rows supply a half loop with both ends on zero. Window coordinates span the full sheet"),
            field("guides",&[Space],true,"2 to 64 longitudinal XYZ profiles from first section to last. Interpolate at matching equally spaced indices. Open rows include both ends. On closed rows start at point 1 and evenly divide the loop without repeating it"),
            field("fair",&[SheetFair],true,"yes for smooth bicubic skins. fit follows measured rows more closely with a limited correction. Check rims and clearances on both sides"),
            WINDOW,
            field("span",&[Count,Count],true,"keep the fair wall between two row knots, numbered from 1 after guides and symmetry. Adjacent pieces share a knot. Use the same full net and thickness. Omit windows"),
            field("tiles",&[Count],true,"repeat the window layout across equal column spans on one fair sheet. U percentages within each tile, V over the full height. Use 2 to 64 repeats and at most 64 openings total"),
            field("outlines",&[Keys],true,"one @profile or slot per window in declaration order. Use fair(yes). For one profile shared across every window use outline instead"),
            field("outline",&[Points],true,"fit one counterclockwise profile to each sheet window. Use 3 to 32 vertices with every edge visible from a common interior point. Round softens each corner"),
            field("closed",&[Flag],true,"join last column to first, leaving both rims open. Omit repeated seam points"),
            AT, ON, COLOR, TINT,
        ],
        lower: |a| {
            let thickness = a["thickness"].dims[0];
            let rows = a["rows"].rows.clone();
            let closed = a.get("closed").is_some_and(|v|v.flag);
            let windows = a.get(WINDOW.name).map(|v|v.windows.clone()).unwrap_or_default();
            let outline = || a.get("outline").map(|v|v.dims.as_chunks::<2>().0.to_vec()).unwrap_or_default();
            part(a, if let Some(v) = a.get("span") {
                Profile::SheetSpan { span:[v.counts[0],v.counts[1]], thickness, rows, closed }
            } else if let Some(t) = a.get("tiles") {
                let outlines = a.get("outlines").map(|v|v.rings.clone()).unwrap_or_else(||vec![outline()]);
                Profile::TiledSheet { tiles: t.counts[0], windows, outlines, thickness, rows, closed }
            } else if let Some(v) = a.get("outlines") {
                Profile::PatternedSheet { windows, outlines: v.rings.clone(), thickness, rows, closed }
            } else {
                let fair = control_sheet(a) || a.get("fair").is_some_and(|v|v.flag);
                let outline = outline();
                Profile::Sheet { windows, outline, fair, thickness, rows, closed }
            })
        },
    },
    Spec {
        name:"loft",
        constructor:Some(("loft",&["levels"])),
        fields:&[
            field("levels",&[Space],false,"2 to 64 (width,depth,z) levels or (z,@profile) pairs. Named loops start at matching seams and rise strictly. Span levels may step inward once and descend inside"),
            field("crown",&[Count,Count],true,"two percentages 20 to 100 for +Y and -Y shoulders. 55 near oval, 90 squarer. Use equal percentages around a hollow return. Numeric levels only, replaces outline. Combine with fair(yes) for a compound curve"),
            field("slice",&[Named("low"),Named("high")],true,"keep the interval between two local Z planes on a named loft. Preserves the original coordinates and rail tangents"),
            field("pocket",&[NamedAngle("turn"),Named("floor"),Id,Optional("fillet","0mm",KindUnit::Length)],true,"turn about Z, absolute local Y floor, @opening in local X,Z. List up to 16 disjoint @profiles before any fillet for a shared floor. Cut inward from -Y on contiguous visible faces across named levels. Keep flat top and bottom edges and two rising sides. Optional floor fillet needs a convex opening and depth clearance. Use alone without slice, band or recess"),
            field("pierce",&[NamedAngle("turn"),Id],true,"cut through a named loft from local -Y. Use 1 to 16 disjoint @profiles in X,Z with flat ends and rising sides. Both lips must lie inside opposite visible chains. Use without slice, pocket, inlay, band or recess"),
            field("inlay",&[NamedAngle("turn"),Named("floor"),Id,Optional("lift","0mm",KindUnit::Length)],true,"keep the plug from a sharp pocket. Same angle, floor and @opening. Lift moves only the exposed surface outward along local -Y. For clearance use a smaller opening and shallower floor"),
            field("recess",&[Count,Count,Count],true,"start rail, end rail, floor percent (1 to 99). Follow matching named profiles counterclockwise from the first point (rail 1), wrapping if needed. Applies over the retained height"),
            field("band",&[Count,Count,Count,Count,Count],true,"start and end rails as for recess, inner and outer percent (1 to 150 from the moving center), side clearance (0 to 49 percent of each adjacent profile edge). Keeps just this strip"),
            field("spline",&[Id],true,"yes for periodic cubic perimeters through rising levels, net to soften height rails too, fit for measured perimeters, no to disable. Use matched named profiles. No cuts, cage, slice or returns"),
            field("cage",&[Count],true,"1 or 2 refinements of matching named profiles with fair(yes). Treats points as controls. Rounds across the sections and relaxes interior stations, moving the surface inward on convex areas"),
            field("blendTo",&[Space],true,"second independent spline loft as (z,@profile) pairs. Match point counts within each side. Across the join, align seams and winding. Use 2 or more levels per side, up to 64 total. Keep a positive gap in Z for a tangent join"),
            field("bridge",&[Dim,Dim],true,"join neighboring internal levels by local Z. Preserve the independent slopes below and above on a rising numeric fair loft without a rim"),
            field("rim",&[Dim],true,"top setback for fair numeric levels. Rolls into a flat end, or both sides of an open rim. Use an ellipse or a symmetric crown and leave a flat land"),
            field("fair",&[Flag],true,"yes for smooth rails through numeric levels (including concentric returning walls) or rising named loops with matching corner counts. Defaults to no, preserving creases"),
            field("centers",&[Points],true,"one local (x,y) area centroid per level. Strictly rising solids only"),
            field("outline",&[Points],true,"centroid-relative outline scaled to each level. Defaults to an ellipse"),
            Field { help: "dish or tilt the top of rising named profiles with a flat base. Height offsets from a shared Bezier grid as on extrude. Match the point counts and narrow toward the top. Use for keycaps and buttons", ..SKIN },
            Field { help: "loft levels at or below this Z stay flat, default the first. The levels above follow skin together", ..DATUM },
            AT,ON,COLOR,TINT,
        ],
        lower: |a| {
            let levels=&a["levels"];
            let points=|key| a.get(key).map(|v| v.dims.as_chunks::<2>().0.to_vec()).unwrap_or_default();
            let fair=a.get("fair").is_some_and(|v|v.flag);
            part(a,if a.contains_key("skin"){
                Profile::Dish{form:form(a),levels:levels.dims.iter().copied().zip(levels.rings.clone()).collect()}
            }else if a.get("spline").is_some_and(|v|v.ids[0]!="no"){
                let net = a["spline"].ids[0]=="net";
                let stations = |v: &Value| v.dims.iter().copied().zip(v.rings.clone()).collect();
                if let Some(upper) = a.get("blendTo") {
                    Profile::SplineBlend { net, lower:stations(levels), upper:stations(upper) }
                } else {
                    Profile::Spline { net, levels:stations(levels) }
                }
            }else if levels.rings.is_empty(){
                Profile::Loft{fair,bridge:a.get("bridge").map(|v| [v.dims[0],v.dims[1]]),rim:a.get("rim").map(|v|v.dims[0]),crown:a.get("crown").map(|v|[v.counts[0],v.counts[1]]),centers:points("centers"),levels:levels.dims.as_chunks::<3>().0.to_vec(),outline:points("outline")}
            } else {
                let cut=a.get("pierce").map(|v|RailCut::Pierce{angle:v.angles[0],outlines:v.rings.clone()}).or_else(||a.get("pocket").map(|v|if v.rings.len()>1 { RailCut::Pockets {angle:v.angles[0],floor:v.dims[0],fillet:v.dims[1],outlines:v.rings.clone()} }else{RailCut::Pocket{angle:v.angles[0],floor:v.dims[0],fillet:v.dims[1],outline:v.rings[0].clone()}})).or_else(||a.get("inlay").map(|v|RailCut::Inlay{angle:v.angles[0],floor:v.dims[0],lift:v.dims[1],outline:v.rings[0].clone()})).or_else(||a.get("recess").map(|v|{
                    let [i,j,floor,..]=v.counts;
                    RailCut::Recess{rails:[i,j],floor}
                })).or_else(||a.get("band").map(|v|{
                    let [i,j,inner,outer,margin]=v.counts;
                    RailCut::Band{rails:[i,j],radii:[inner,outer],margin}
                }));
                Profile::Sections{slice:a.get("slice").map(Value::array),cut,fair,cage:a.get("cage").map(|v|v.counts[0]),levels:levels.dims.iter().copied().zip(levels.rings.clone()).collect()}
            })
        },
    },
    Spec {
        name:"route",
        constructor:Some(("route",&["poles"])),
        fields:&[
            field("poles",&[Space],false,"3D cubic path like rail. Choose exactly one of oval, rectangle or outline"),
            field("oval",&[Named("width"),Named("height")],true,"full ellipse dimensions"),
            field("rectangle",&[Named("width"),Named("height")],true,"full rectangle dimensions"),
            field("outline",&[Points],true,"3 to 128 XY vertices, counterclockwise, visible from their area centroid"),
            field("tip",&[Named("width"),Named("height")],true,"final full spans. Dimensions vary linearly over the cubic parameters"),
            field("guide",&[Id],true,"project x (default), y or z onto normal planes for the width direction"),
            field("roll",&[Angle],true,"initial rotation around the tangent"),
            field("twist",&[Angle],true,"additional rotation from start to finish"),
            field("core",&[Count],true,"through opening, 1 to 99 percent of section size"),
            AT, ON, COLOR, TINT,
        ],
        lower: |a| {
            use crate::sweep::route::{Plan,Section};
            let section=if let Some(v)=a.get("oval"){Section::Oval(v.array())}
                else if let Some(v)=a.get("rectangle"){Section::Rectangle(v.array())}
                else {Section::Outline(a["outline"].dims.as_chunks::<2>().0.to_vec())};
            part(a, Profile::Route(Box::new(Plan {
                poles:a["poles"].dims.as_chunks::<3>().0.to_vec(),section,
                tip:a.get("tip").map(Value::array),
                guide:a.get("guide").map_or_else(||"x".into(),|v|v.ids[0].clone()),
                roll:a.get("roll").map_or(0,|v|v.angles[0]),
                twist:a.get("twist").map_or(0,|v|v.angles[0]),
                core:a.get("core").map(|v|v.counts[0]),
            })))
        },
    },
    Spec {
        name:"coil",
        constructor:Some(("coil",&["diameter","radius","turns","knots"])),
        fields:&[
            field("diameter",&[Dim],false,"wire diameter"),
            field("radius",&[Dim],false,"centerline radius around the guide"),
            field("turns",&[Count],false,"1 to 96 turns along a smooth open guide"),
            field("knots",&[Space],false,"2 to 9 through points, like spline. Keep bends broad and allow extra pitch on the inside"),
            field("left",&[Flag],true,"reverse winding"),
            field("phase",&[Angle],true,"initial angle of the winding, defaults to 0deg"),
            field("leads",&[Space],true,"two terminal points, or start, start control, end control, end to steer both uncoiled leads"),
            AT, ON, COLOR, TINT,
        ],
        lower: |a| part(a,Profile::Tube{diameter:a["diameter"].dims[0],path:crate::sweep::rail::Path::Coil{guide:a["knots"].dims.as_chunks::<3>().0.to_vec(),radius:a["radius"].dims[0],turns:a["turns"].counts[0],left:a.get("left").is_some_and(|v|v.flag),leads:a.get("leads").map(|v|v.dims.as_chunks::<3>().0.into()),phase:a.get("phase").map_or(0,|v|v.angles[0])}}),
    },
    Spec {
        name:"spline",
        constructor:Some(("spline",&["diameter","knots"])),
        fields:&[
            field("diameter",&[Dim],false,"wire diameter"),
            field("knots",&[Space],false,"2 to 9 through points, open uniform Catmull-Rom curve. Use gradual bends and evenly spaced points"),
            AT, ON, COLOR, TINT,
        ],
        lower: |a| part(a,Profile::Tube{diameter:a["diameter"].dims[0],path:crate::sweep::rail::Path::Cubic(a["knots"].dims.as_chunks::<3>().0.to_vec())}),
    },
    Spec {
        name:"rail",
        constructor:Some(("rail",&["diameter","poles"])),
        fields:&[
            field("diameter",&[Dim],false,"wire diameter"),
            field("poles",&[Space],false,"cubic Bezier path, 4 points then 3 per smooth continuation"),
            AT, ON, COLOR, TINT,
        ],
        lower: |a| part(a,Profile::Tube{diameter:a["diameter"].dims[0],path:crate::sweep::rail::Path::Cubic(a["poles"].dims.as_chunks::<3>().0.to_vec())}),
    },
    Spec {
        name: "sweep",
        constructor: Some(("sweep", &["radii", "height"])),
        fields: &[
            field("radii", &[Named("x"),Named("y")], false,"bottom ellipse radii on X and Y"),
            field("height", &[Dim], false, "vertical span"),
            field("tip", &[Named("x"),Named("y")], true, "top radii before rotation, interpolated linearly from the bottom. Defaults to the bottom radii"),
            field("bow", &[Dim], true, "midpoint X offset on a parabolic centerline"),
            field("twist", &[Angle], true, "net twist about local Z"),
            field("lip", &[Named("z"),Named("half"),Named("rise")], true, "add the same triangular rise to both radii, centered at z with the given axial half width"),
            AT, ON, COLOR, TINT,
        ],
        lower: |a| {
            let radii=a["radii"].array();
            part(
                a,
                Profile::Sweep(crate::sweep::Sweep {
                    radii,
                    tip: a.get("tip").map_or(radii,Value::array),
                    height: a["height"].dims[0],
                    bow: a.get("bow").map_or(Length::default(),|v|v.dims[0]),
                    twist: a.get("twist").map_or(0,|v|v.angles[0]),
                    lip: a.get("lip").map(Value::array),
                }),
            )
        },
    },
    Spec {
        name: "fit",
        constructor: None,
        fields: &[
            field("plate", &[Id], false, "perforated plate"),
            field(
                "pins",
                &[Pin],
                false,
                "part or instances.member on the same row",
            ),
            field(
                "clearance",
                &[Dim],
                false,
                "required nominal radial clearance",
            ),
            field(
                "tolerance",
                &[Dim],
                false,
                "allowed radial approximation in the mesh",
            ),
        ],
        lower: |a| {
            Operation::Fit(Fit {
                plate: a["plate"].ids[0].clone(),
                pins: a["pins"].ids[0].clone(),
                clearance: a["clearance"].dims[0],
                tolerance: a["tolerance"].dims[0],
            })
        },
    },
    Spec {
        name: "row",
        constructor: None,
        fields: &[
            field("keys", &[Keys], false, "ordered stable names, 2 to 256"),
            field("span", &[Dim], false, "available width"),
            field("center", &[Dim, Dim], false, "center in XY"),
            field("margin", &[Dim], false, "clearance at either end"),
            field("diameter", &[Dim], false, "occupied width per member"),
            field("gap", &[Dim], false, "minimum clear space between members"),
        ],
        lower: |a| {
            Operation::Row(Row {
                keys: a["keys"].ids.clone(),
                span: a["span"].dims[0],
                center: a["center"].array(),
                margin: a["margin"].dims[0],
                diameter: a["diameter"].dims[0],
                gap: a["gap"].dims[0],
            })
        },
    },
    Spec {
        name: "plate",
        constructor: Some(("box", &["size"])),
        fields: &[
            field(
                "size",
                &[Dim, Dim, Dim],
                false,
                "width, depth and thickness",
            ),
            field(
                "bore",
                &[Id, Dim],
                true,
                "through holes from a row in the parent XY plane, diameter",
            ),
            HOLLOW,
            FILLET,
            Field {
                help: "radius on all twelve outside edges. Keep named cuts and joins inside the flat face",
                ..ROUND
            },
            field("bevel", &[Dim], true, "45 degree corner chamfer in plan"),
            field(
                "socket",
                &[Id, Dim],
                true,
                "row of regular hexagons, size across flats",
            ),
            AT,
            ON,
            COLOR,
            TINT,
        ],
        lower: |a| {
            if let Some(v) = a.get(FILLET.name) {
                let radii = v.ids.iter().cloned().zip(v.dims.iter().copied()).collect();
                return part(a, Profile::Extrude {
                    stock: crate::turn::Blank::Filleted { size:a["size"].array(), radii },
                    prisms:BTreeMap::new(),
                });
            }
            if let Some(v) = a.get(ROUND.name) {
                return part(
                    a,
                    Profile::Extrude {
                        stock: crate::turn::Blank::Rounded {
                            size: a["size"].array(),
                            radius: v.dims[0],
                        },
                        prisms: BTreeMap::new(),
                    },
                );
            }
            if let Some(v) = a.get(HOLLOW.name) {
                let [width, depth, height] = a["size"].array();
                return part(
                    a,
                    Profile::Shell(crate::turn::wall::Plan {
                        width,
                        depth: Some(depth),
                        height,
                        hollow: v.array(),
                        features: BTreeMap::new(),
                    }),
                );
            }
            part(
                a,
                Profile::Plate {
                    size: a["size"].array(),
                    bevel: a.get("bevel").map_or(Length::default(), |v| v.dims[0]),
                    socket: a.get("socket").map(|v| (v.ids[0].clone(), v.dims[0])),
                    bore: a.get("bore").map(|v| (v.ids[0].clone(), v.dims[0])),
                },
            )
        },
    },
    Spec {
        name: "cylinder",
        constructor: Some(("cylinder", &["diameter", "height"])),
        fields: &[
            field("diameter", &[Dim], false, "outside diameter"),
            field("height", &[Dim], false, "axial length along Z"),
            HOLLOW,
            RADIAL,
            RELIEF,
            CUT,
            ADD,
            SLOT,
            ROUND,
            JOIN,
            PAD,
            PATH,
            TUBE,
            AT,
            ON,
            COLOR,
            TINT,
        ],
        lower: |a| {
            let diameter = a["diameter"].dims[0];
            let height = a["height"].dims[0];
            if [
                ROUND.name,
                JOIN.name,
                PAD.name,
                PATH.name,
                HOLLOW.name,
                RADIAL.name,
            ]
            .iter()
            .any(|k| a.contains_key(*k))
            {
                turned(
                    a,
                    crate::turn::Section::Cylinder {
                        diameter,
                        height,
                        hollow: a.get(HOLLOW.name).map(Value::array),
                    },
                )
            } else {
                part(a, Profile::Cylinder { diameter, height })
            }
        },
    },
];
