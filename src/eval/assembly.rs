//! Evaluate each local shape once, then attach independent identity, placement
//! and appearance. No generated source or per-occurrence geometry.
use super::*;
pub(super) fn build<'a>(
    scene: &mut Scene,
    name: &str,
    batch: &'a Instances,
    shapes: &mut BTreeMap<&'a Profile, Arc<Solid>>,
) -> Result<()> {
    let component = &batch.template;
    let parts = &component.members;
    if !valid_name(&component.name) || parts.is_empty() {
        return Err("invalid or empty component".into());
    }
    let (layout, count) = match &batch.placement {
        Placement::Sites(sites) => (None, sites.len()),
        Placement::Ring { axis, count } => {
            if *axis >= 3 || !batch.grouped {
                return Err("ring requires an axis and local frames".into());
            }
            (None, *count)
        }
        Placement::Row(id) => {
            let l = row(&scene.rows, id)?;
            (Some((id, l)), l.keys.len())
        }
    };
    if count == 0 || count > (MAX_INSTANCES - scene.instances.len()) / parts.len() {
        return Err(format!("require at least one site and at most {MAX_INSTANCES} solids per scene ({count} sites × {} members)",parts.len()));
    }
    let mut locals = Vec::with_capacity(parts.len());
    let mut members = BTreeSet::new();
    for (member, p) in parts {
        if !valid_name(member) || !members.insert(member) {
            return Err(format!("invalid or duplicate member {member}"));
        }
        if p.on.is_some()
            || p.tint.is_some()
            || matches!(
                p.profile,
                Profile::Plate { bore: Some(_), .. }
                    | Profile::Plate {
                        socket: Some(_),
                        ..
                    }
            )
        {
            return Err(format!(
                "{member}: external row references are not local geometry"
            ));
        }
        let shape = match shapes.entry(&p.profile) {
            std::collections::btree_map::Entry::Occupied(e) => e.get().clone(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let s = solid(p, &scene.rows).map_err(|e| format!("{member}: {e}"))?;
                e.insert(Arc::new(s)).clone()
            }
        };
        if let Some((_, l)) = layout {
            footprint(l, &shape, p.at[0].mm()).map_err(|e| format!("{member}: {e}"))?;
        }
        locals.push((member, shape, p));
    }
    let mut seen = BTreeSet::new();
    let mut colors = BTreeMap::new();
    for ((key, member), rgb) in &batch.colors {
        colors.insert(format!("{name}.{key}.{member}"), *rgb);
    }
    scene.instances.reserve(count * parts.len());
    for i in 0..count {
        use crate::frame::{Frame, Node, IDENTITY};
        let ring_key;
        let (key, local) = match &batch.placement {
            Placement::Ring { axis, .. } => {
                ring_key = format!("i{i}");
                let mut angles = [0.; 3];
                angles[*axis] = std::f64::consts::TAU * i as f64 / count as f64;
                (&ring_key, Frame::radians(angles, [0.; 3], false))
            }
            Placement::Sites(v) => {
                let key = &v[i].key;
                if !valid_name(key) || !seen.insert(key) {
                    return Err(format!("invalid or duplicate site {key}"));
                }
                (
                    key,
                    Frame {
                        origin: v[i].at.map(Length::mm),
                        ..IDENTITY
                    },
                )
            }
            Placement::Row(_) => {
                let (_, l) = layout.unwrap();
                let [x, y] = l.centers[i];
                (
                    &l.keys[i],
                    Frame {
                        origin: [x, y, 0.],
                        ..IDENTITY
                    },
                )
            }
        };
        let offset = local.origin;
        let parent = batch.grouped.then(|| {
            let index = scene.nodes.len();
            scene.nodes.push(Node {
                name: format!("{name}.{key}"),
                parent: None,
                local,
            });
            index
        });
        for (member, shape, p) in &locals {
            let at: Point = std::array::from_fn(|axis| offset[axis] + p.at[axis].mm());
            let path = format!("{name}.{key}.{member}");
            if at.iter().any(|x| x.abs() > 10_000.000_000_1) {
                return Err(format!("{path}: translation outside ±10 m"));
            }
            let color = colors.remove(&path).unwrap_or(p.color);
            scene.instances.push(Instance {
                frame: crate::frame::IDENTITY,
                parent,
                path,
                at: if batch.grouped {
                    p.at.map(Length::mm)
                } else {
                    at
                },
                color,
                finish: None,
                solid: shape.clone(),
            });
        }
    }
    if let Some((path, _)) = colors.first_key_value() {
        return Err(format!("unknown override target {path}"));
    }
    scene.collections.insert(
        name.to_string(),
        Collection {
            template: component.clone(),
            row: layout.map(|(id, _)| id.clone()),
            count,
        },
    );
    Ok(())
}
