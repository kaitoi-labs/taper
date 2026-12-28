//! A first script and the call syntax for each part constructor.
//! Read names, argument order and available stages from the parser.
use super::*;

pub(super) fn arguments(f: &Field) -> String {
    f.kinds
        .iter()
        .enumerate()
        .map(|(i, k)| {
            match k {
                Optional(n, ..) => return format!("{n}?"),
                Points if f.name == PROFILE.name => "(r,z),...",
                Space if matches!(f.name, "rows" | "guides") => "@row,@row,...",
                Space if f.name == "blendTo" => "(z,@profile),...",
                Space if f.name == "levels" => "(width,depth,z),...",
                Points if matches!(f.name, "outline" | "centers") => "(x,y),...",
                Points => "(x,z),...",
                Extrusion => "low,high,(x,y),...",
                Dim if f.name == AT.name => ["x", "y", "z"][i],
                Dim if f.kinds.len() == 3 => ["width", "depth", "height"][i],
                Dim if !f.optional && f.kinds.len() == 1 => f.name,
                Count if f.name == WINDOW.name => ["u0", "v0", "u1", "v1", "round"][i],
                Count if f.name == "turns" => f.name,
                Keys if f.name == "outlines" => "@profile,slot,...",
                Id if f.name == "host" => "host",
                Count if f.name == "repeat" => "count",
                Dim if f.name == "repeat" => "pitch",
                Id => "key",
                Rgb => "#RRGGBB",
                _ => k.description(),
            }
            .to_string()
        })
        .collect::<Vec<_>>()
        .join(",")
}
fn call(f: &Field) -> String {
    format!("{}({})", f.name, arguments(f))
}

/// Concise part syntax. See the full specification for blocks and limits.
pub fn brief() -> String {
    let mut s = String::from("design Example
param height = 12mm
part body = box(32mm,24mm,height)
  |> hole = cutCylinder(-1mm,height+1mm,2mm,0mm,4mm)
  |> color(#408B78)

Start with design. One param or part per line. Continue stages on lines starting with |>. Use mm or um on lengths including 0mm unless a profile supplies the units. For rotate, use degrees on a 0.001deg grid or declare param swing = 17.5deg and write rotate 0deg 0deg swing. Rib, groove and group wall also accept fractional angles and angle parameters. Other angle fields take whole degrees. Lengths accept + - and integer * /. Division must be exact. For rounded proportions use scale(length,i,n) with positive n. For thirds use scale(w,1,3) and scale(w,2,3) so each rounds once to the nearest nanometre. When a height changes, derive every point above it from that height to preserve the shape. Z up. Boxes and cylinders start at z=0, centered in XY. Use positional arguments. ? means optional.
Constructors followed by available stages. Append each stage with |> and omit unused stages.\n");
    s.push_str(&language_guide());
    s.push_str(&assembly::layout_guide());
    for guide in [profiles::GUIDE, lettering::GUIDE, finish::GUIDE] {
        s.push_str(guide.trim().lines().next().unwrap());
        s.push('\n');
    }
    s.push_str("Use loft((0mm,@rim),(24mm,@neck)) for different CCW profiles. Keep first points aligned. On a molded wall, use |> spline(yes) to pass through each rounded loop as in example saddle, or |> spline(net) for continuous curvature along height. Net can move interior profiles. For measured loops, spline(fit) compensates for inward rounding at each station. Use fair(yes) for exact section corners or cuts. In a profile after a point use cubic((x1,y1),(x2,y2),(x,y),100um) for two controls and an end. This samples a polyline for all outputs. For digital labels start with |> style(matrix), for narrow analog figures use |> style(dial). Use |> arc(radius) for a curved baseline or |> glyph(\"e\",@body,@eye). Finish takes integer percentages then 0..90 degrees (0 flat). Add one optional effect, glass(90) on zero metalness, coat(60), glow(80), glow(80,4) for 4x emission or opacity(30).\n");
    for op in OPS {
        let Some((name, keys)) = op.constructor else {
            continue;
        };
        let args = keys
            .iter()
            .map(|k| arguments(op.field(k).unwrap()))
            .collect::<Vec<_>>()
            .join(",");
        s.push_str(&format!("{name}({args})"));
        for f in op.fields {
            if !keys.contains(&f.name)
                && ![AT.name, COLOR.name, ON.name, TINT.name].contains(&f.name)
            {
                s.push(' ');
                s.push_str(&call(f));
            }
        }
        s.push('\n');
    }
    s.push_str(&format!(
        "All parts except rib and groove accept {}. All except groove accept {}. Groove cuts into the host along its normal, keeping one part. Use round for a molded lip. STEP fits the wall when a seam fits between cuts, otherwise uses facets. Use a simple loop or a rising-angle edge with width. Rib adds a separate raised strip. Both inherit placement. Start at +X toward +Y and use local Z. Choose width for an increasing trace extended up Z, or opposite for a matching edge to its left. Rise follows the surface normal.\n",
        call(&AT),
        call(&COLOR)
    ));
    s.push_str(&composition::guide());
    s.push_str(math::GUIDE);
    s.push_str("Use fair(yes) |> bridge(z1,z2) to connect adjacent interior levels of a rising numeric loft. A group can follow a wall with wall body 45deg 12mm or a fair sheet with patch deck 50 50. Local Z follows the normal. Add seat base 0mm to fit a centered box under a wall or patch group. Clearance is radial on a cylinder. On a loft or fair sheet the underside is fitted along local Z. Check the sampled gap in inspect.\n");
    s.push_str("A faceted cast may retain the common volume with intersect, then shell inward before cutters. Use fillet or bevel at operand junctions, optionally limited by edgeOn. See spec for pitch limits.\n");
    s.push_str("For one sculpted shell from overlapping parts use a cast block after placement. Use separate lines for members body leg, pitch 1mm, optional blend 4mm, cutters bore and subdivide 1. To vary joins use members body leg:5mm ear:1mm. Each width applies to one incoming part against the entire body so far. After subdivision, optional adapt 50um saves facets on flatter regions. This approximates the contributing shapes. STEP carries one faceted solid. For rounded parts without cutters try a separate line smooth 50um. It stores a few curved faces within that distance in every format, or stops with a message. Keep precision fits separate.\n");
    s.push_str(&format!("Sweep and tip take ellipse radii. Hollow needs a positive floor. For vertical bores use a named cutCylinder as above. Plain cut is a side drill with radial. Profiles close automatically. {} Omit collinear points. For a solid, meet the axis with horizontal edges at both ends. Keep r>0 throughout for a through opening. For a side grip, joinArc x anchors in the wall and rx sets reach. Positive relief raises material, negative cuts. Its span is an angle.\n", profile_guide()));
    s.push_str("Vertical tools on box, extrude, cylinder or revolve. Use |> uniqueName = operation(...) for each. Joins precede cuts. Keep tools clear of slopes. Group each XY pair in parentheses. Rectangle example cutPrism(-1mm,5mm,(-1mm,-4mm),(1mm,4mm)). Triangle example extrude(0mm,5mm,(0mm,0mm),(12mm,0mm),(0mm,8mm)).\n");
    for f in PRISM_STAGES {
        s.push_str(&call(&f));
        if f.name == WEB.name {
            s.push(' ');
            s.push_str(f.help);
        }
        s.push('\n');
    }
    s.push_str(&dimension::guide());
    s.push_str("Use spec for constraints, blocks, rows, components, groups, keyed overrides and optional mechanism declarations.\n");
    s
}
