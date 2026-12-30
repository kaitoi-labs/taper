//! Lightweight block boundaries and vocabulary for every geometry reader.
//! A mechanism-aware caller can consume the borrowed declarations in the same pass.
use super::{edit::Statement, valid_name, Result};
use std::slice::Iter;

pub(super) const GUIDE: &str = "
mechanism NAME { ... } optional, one declaration per line after the moving group
  hinge|slide GROUP by DRIVER to STOP
  axis PART AXIS
  bearing PART AXIS (hinge)
  site NAME PART (x,y,z) AXIS
  pose NAME FRACTION
  coverage all|selected
  base BODY boxes PART...
  moving BODY boxes PART...
  loose BODY boxes PART... (free body, first joint only)
  sequence NAME POSE TIMEms [grip BODY PAD PAD DRIFT [rotation ANGLE] | lift HEIGHT | release]
  release may add PART on SUPPORT at MARK within TOL clear GAP (fixed target XY and return gap)
  motor KP KV limit EFFORT SOURCE (slide N/m N*s/m N, hinge N*m/rad N*m*s/rad N*m)
  base|moving|loose BODY colliders cylinder(PART) box(PART)... (one or more, any order)
  mass BODY (PART,...) <value>kg SOURCE
  density BODY (PART,...) <value>kg/m3 SOURCE
  center BODY TARGET (x,y,z) SOURCE
  inertia BODY TARGET (xx,yy,zz,xy,xz,yz)kg*m2 SOURCE
  friction VALUE SOURCE
  damping <value>N*s/m SOURCE (slide) or damping <value>N*m*s/rad SOURCE (hinge)
  sweep FROM_POSE TO_POSE [clearance LENGTH [between PART_A PART_B]] (declared colliders, linear joint motion)
  sweep FROM_POSE TO_POSE touch PART_A PART_B [touch PART_C PART_D ...] (first touch at end of linear approach)
  allow_contact PART PART (exempt one collider pair from all sweeps)
  obstacle PART [touch PART]
  test_stop PART (x,y,z) AXIS size (x,y,z)
  grasp KIND offset (x,y,z) pads (x,y,z) approach LENGTH probe (x,y,z)
Repeat hinge or slide for each moving group. Nest the groups for a chain.
Use the same pose names throughout. Declare base, coverage and friction once in the first joint.
TARGET is (PART) or in FRAME. SOURCE is measured(\"note\"), calculated(\"note\") or estimated(\"note\").
Use the mechanism command in a supporting build for validation and MJCF. Geometry alone skips physics.
";

pub(super) type Visitor<'a> = dyn FnMut(&str, &str, &[Statement], &mut usize) -> Result<()> + 'a;

pub(super) fn block<'a, 'b>(
    rest: &'a str,
    it: &mut Iter<'b, Statement>,
    line: &mut usize,
) -> Result<(&'a str, &'b [Statement])> {
    let name = rest
        .strip_suffix('{')
        .ok_or("expected mechanism NAME {")?
        .trim();
    if !valid_name(name) {
        return Err("invalid mechanism name".into());
    }
    // Geometry readers check the block boundary without loading a physics backend.
    let tail = it.as_slice();
    let end = tail
        .iter()
        .position(|s| s.code == "}")
        .ok_or("unclosed mechanism")?;
    let fields = &tail[..end];
    *it = tail[end + 1..].iter();
    let mut joint = false;
    for field in fields {
        *line = field.first;
        let key = field.code.split_whitespace().next().unwrap_or_default();
        match key {
            "hinge" | "slide" => joint = true,
            "axis" | "bearing" | "site" | "pose" | "coverage" | "base" | "moving" | "mass"
            | "density" | "friction" | "damping" | "grasp" | "test_stop" | "obstacle"
            | "center" | "inertia" | "sweep" | "allow_contact" | "loose" | "motor" | "sequence" => {
            }
            _ => return Err(format!("unexpected mechanism declaration {key}")),
        }
        if field.opens() {
            return Err("mechanism declarations cannot contain blocks".into());
        }
    }
    if !joint {
        return Err("expected a hinge or slide".into());
    }
    Ok((name, fields))
}
