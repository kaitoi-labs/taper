//! Rigid attachments sample the uncut host before its display mesh exists.
use super::*;
use crate::{
    design::{Anchor, Dimension, Length, Measure, Profile, Relation},
    eval::Solid,
    mesh::{cross, dot},
    sweep::{route::rib, sheet::Sheet},
};

fn unit(v: Point) -> Result<Point> {
    let n = dot(v, v).sqrt();
    if n < 1e-10 || !n.is_finite() {
        return Err("singular frame at surface attachment".into());
    }
    Ok(v.map(|x| x / n))
}

impl Anchor {
    fn host(&self) -> &str {
        match self {
            Self::Wall(name, ..)
            | Self::Seat(name, ..)
            | Self::Patch(name, ..)
            | Self::PatchSeat(name, ..) => name,
        }
    }
    pub(super) fn member(&self) -> Option<(&String, Length)> {
        match self {
            Self::Seat(_, _, _, base, gap) | Self::PatchSeat(_, _, _, base, gap) => {
                Some((base, *gap))
            }
            _ => None,
        }
    }
}

pub(super) fn locate<'a>(anchor: &'a Anchor, d: &Design, s: &Scene) -> Result<(&'a str, Frame)> {
    let name = anchor.host();
    let host = s
        .instances
        .iter()
        .find(|p| p.path == name)
        .ok_or_else(|| format!("unknown surface host {name}"))?;
    // Stack drivers run after the transform hierarchy. Refuse a stale origin.
    for f in &d.features {
        if let Operation::Dimension(Dimension {
            relation: Relation::Stack,
            measure: Measure::Gap(_, upper),
            ..
        }) = &f.op
        {
            if upper == name || anchor.member().is_some_and(|(base, _)| upper == base) {
                return Err(format!(
                    "use an explicit height for {upper} instead of a stack driver"
                ));
            }
        }
    }
    let [p, du, dv] = match anchor {
        Anchor::Wall(_, angle, height) | Anchor::Seat(_, angle, height, ..) => {
            let (wall, lo, hi, _) = rib::wall(&host.solid)?;
            let h = height.mm();
            if !(lo..=hi).contains(&h) {
                return Err(format!("wall height outside {name} ({lo} to {hi} mm)"));
            }
            let [p, _, du, dv] = wall.differential(f64::from(*angle) / 1000., h);
            [p, du, dv]
        }
        Anchor::Patch(_, u, v) | Anchor::PatchSeat(_, u, v, ..) => {
            let Solid::Sheet(sheet) = host.solid.as_ref() else {
                return Err("patch requires a fair sheet".into());
            };
            sheet.attachment(*u, *v)?
        }
    };
    let x = unit(du)?;
    let z = unit(cross(x, dv))?;
    Ok((
        name,
        Frame {
            axes: [x, cross(z, x), z],
            origin: std::array::from_fn(|i| p[i] + host.at[i]),
            reflected: false,
        },
    ))
}

/// Fit only the base. The switch and its flat mounting plane stay rigid.
pub(super) fn seat(
    d: &Design,
    s: &mut Scene,
    parent: usize,
    (anchor, mut frame): (&Anchor, Frame),
    (base, gap): (&str, Length),
) -> Result<()> {
    use crate::turn::{Blank, Extruded, Footprint, Prism};
    let host = anchor.host();
    let part = |name: &str| {
        d.features.iter().find_map(|f| match &f.op {
            Operation::Part(p) if f.name == name && p.on.is_none() => Some(&p.profile),
            _ => None,
        })
    };
    if d.features.iter().any(|f| matches!(&f.op,
        Operation::Part(crate::design::Part { profile: Profile::Groove(c), .. }) if c.host == host
    )) {
        return Err("seat needs an uncut wall, remove grooves from the host".into());
    }
    let zero = Length::default();
    let Some(Profile::Plate {
        size: [width, span, rise],
        bore: None,
        socket: None,
        bevel,
    }) = part(base)
    else {
        return Err("seat needs a plain box member".into());
    };
    let idx = s
        .instances
        .iter()
        .position(|p| p.path == base)
        .ok_or("unknown seat member")?;
    if *bevel != zero || s.instances[idx].at != [0.; 3] {
        return Err("center the seat box at the group origin and leave its edges plain".into());
    }
    if gap < zero || rise.nm() - gap.nm() < 1000 {
        return Err(
            "seat clearance must be nonnegative and leave at least 1 um at the center".into(),
        );
    }
    let size = [width.mm(), span.mm(), rise.mm()];
    s.seats.push(crate::eval::Seat {
        host: host.into(),
        base: base.into(),
        group: parent,
        size,
        gap: gap.mm(),
    });
    let (Some(Profile::Cylinder { diameter, height }), Anchor::Seat(_, _, level, ..)) =
        (part(host), anchor)
    else {
        let source = s
            .instances
            .iter()
            .find(|p| p.path == host)
            .ok_or("missing seat host")?;
        frame.origin = crate::mesh::sub(frame.origin, source.at);
        let fit = match (anchor, part(host), source.solid.as_ref()) {
            (Anchor::Seat(_, angle, z, ..), Some(Profile::Loft { .. }), wall) => {
                Sheet::seat_on_wall(
                    host,
                    frame,
                    size,
                    gap,
                    [f64::from(*angle) / 1000., z.mm()],
                    wall,
                )?
            }
            (Anchor::PatchSeat(_, u, v, ..), Some(Profile::Sheet { .. }), Solid::Sheet(sheet)) => {
                sheet.seat_on_front(host, frame, size, gap, *u, *v)?
            }
            _ => return Err("seat needs an uncut cylinder, numeric loft or fair sheet".into()),
        };
        s.instances[idx].solid = Solid::Sheet(Box::new(fit)).into();
        return Ok(());
    };
    let p = &mut s.instances[idx];
    if width >= diameter || span.nm() > 2 * level.nm().min(height.nm() - level.nm()) {
        return Err(
            "seat must be narrower than the diameter and stay within the wall height".into(),
        );
    }
    // Span the stock from the cylinder axis to the top. Round only the
    // temporary stock center, so even odd nanometre diameters fit exactly.
    let top = diameter.nm() + 2 * rise.nm(); // twice the top radius
    let offset = top / 4;
    let center = Length::nanometres(-offset)?;
    let stock = Blank::Box {
        size: [*width, Length::nanometres(top - 2 * offset)?, *span],
        bevel: zero,
        hollow: None,
    };
    let cut = Prism {
        add: false,
        heights: [zero, *span],
        outline: Footprint::Disk {
            center: [zero, center],
            diameter: Length::nanometres(diameter.nm() + 2 * gap.nm())?,
        },
    };
    let shape = Extruded::resolve(&stock, &BTreeMap::from([("seat".into(), cut)]))?;
    p.solid = Solid::Extrude(Box::new(shape)).into();
    // The prism grows along -Y. Keep the rotation in the same hierarchy
    // used by the CAD and display writers, including mirrored ancestors.
    p.parent = Some(s.nodes.len());
    s.nodes.push(Node {
        name: format!("{base}.seat"),
        parent: Some(parent),
        local: Frame {
            axes: [[1., 0., 0.], [0., 0., 1.], [0., -1., 0.]],
            origin: [0., span.mm() / 2., -center.mm() - diameter.mm() / 2.],
            reflected: false,
        },
    });
    Ok(())
}
