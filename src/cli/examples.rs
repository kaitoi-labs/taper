//! Keep the bundled sources independent of the binary and file extension.
use super::{Result, NAME};
use std::{fs::File, io::Write, path::Path};

macro_rules! recipes {
    ($($slug:literal => $note:literal),+ $(,)?) => {
        &[$(($slug, $note, include_str!(concat!("../../examples/", $slug, ".", env!("CARGO_PKG_NAME"))))),+]
    };
}

const RECIPES: &[(&str, &str, &str)] = recipes![
    "hinge" => "Open a cover about an offset pin and keep the inset and latch attached",
    "bands" => "Paint a wavy multi-stop ramp on one curved solid without additional shells",
    "saddle" => "Raise two shoulders out of one continuous cubic housing",
    "throat" => "Guide a closed sleeve from a round opening into a raised asymmetric lip",
    "canopy" => "Interpolate a shell through crossing sections and guides",
    "crest" => "Raise ribs in one continuous shell with openings between them",
    "tracery" => "Wrap a repeated curved opening around a flared sleeve",
    "chasing" => "Keep thin inlay on a changing radius with a wrap tolerance",
    "scroll" => "Fit curved metalwork to a changing radius",
    "cuff" => "Trim a rounded slot and an oval through a double-curved sleeve",
    "band" => "Vary the rim height around a hollow wall with matching XYZ samples",
    "impeller" => "Shape six pitched vanes by joining two sampled edges of one section",
    "inlay" => "Cut across curved faces and derive a raised button with a clearance gap",
    "grip" => "A rounded side pocket through the waist of a curved shell",
    "yoke" => "Trace two grips as one contour, split the case and seat a level button",
    "paddle" => "Split a freeform housing and retain a curved switch from its own rails",
    "marker" => "Elapsed-time dial with radial graduations, a pointer and turned studs",
    "arch" => "A curved plate, a pierced arch and a continuous enamel finish",
    "blend" => "Hollow casting with tangent shoulders and a centered bore",
    "breakout" => "An offset bore opening one side of a blended outlet",
    "driver" => "Curved hand grip with a forty-flute collar seated on a turned arbor",
    "panel" => "Curved console with a spherical seat, intersecting pockets and a fitted key",
    "transport" => "Three keys seated inside a housing with a rolled inner and outer lip",
    "casting" => "A fair loft through displaced oval levels",
    "junction" => "Two cast branches spanning three faces, each with three overlapping drills",
    "outlet" => "Through branch across a hollow reducer with offset changes of slope",
    "pour" => "A glass vessel with a formed pouring lip on a woven mat",
    "patch" => "One flexible cable wound along a curved guide with a coated jacket",
    "indicator" => "Display lettering and a custom glyph with an open counter",
    "diffuser" => "Transition between two different profiles with a satin finish",
    "instrument" => "Offset shell, scalloped dial, curved handle and raised lettering",
    "hub" => "Offset through bore in a solid round hub",
    "synth" => "Two octaves, repeated controls and a movable slider",
    "camera" => "Rangefinder with a fluted focus ring and indexed dial",
    "radial" => "Seven finned cylinders around a shared crankshaft",
    "sideboard" => "Reeded doors, laminated top and a sliding drawer",
    "flutes" => "Two intersecting channels open onto one face",
    "service" => "Three outlets crossing a step and an internal gallery",
    "mount" => "Boss, recess and bore driven by a common dimension",
    "gusset" => "Angled casting with inward rounds and drilled mounting holes",
    "edge-tray" => "Selected rounds interrupted by cuts",
    "stand" => "Tilt a panel with local features before joining it",
    "relief" => "Drill across the lip of a step",
    "gallery" => "Three offset branch drills opening into one gallery",
    "jig" => "Intersect stock, cut a V seat and drill across it",
    "profiles" => "Hollow loft and swept spout",
    "mug" => "Turned vessel with joined handle",
    "drilled_lug" => "Named openings on a curved wall",
    "beacons" => "Keyed copies with groups and a color override",
];

pub(super) fn run(mut args: impl Iterator<Item = String>) -> Result<()> {
    let Some(key) = args.next() else {
        for (slug, note, _) in RECIPES {
            println!("{slug}\t{note}");
        }
        return Ok(());
    };
    let (_, _, source) = RECIPES
        .iter()
        .find(|(slug, _, _)| *slug == key)
        .ok_or_else(|| format!("unknown example {key}. List choices with {NAME} example"))?;
    if let Some(dir) = args.next() {
        if args.next().is_some() {
            return Err("use example NAME [DIRECTORY]".into());
        }
        let path = Path::new(&dir).join(format!("{key}.{NAME}"));
        super::check_destination(&path)?;
        File::create_new(&path)
            .and_then(|mut f| f.write_all(source.as_bytes()))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        println!("{}", path.display());
    } else {
        print!("{source}");
    }
    Ok(())
}
