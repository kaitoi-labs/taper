//! Export self-contained MJCF. Authored world frames coincide at the reset pose.
mod visual;
use super::{assembly, pose::Axis, Plan};
use super::{moments::Properties, physical::Proxy, plan::Kind, pose::direction, Resolved};
use crate::{design::Point, frame::Frame, Result};
type Basis = [Point; 3];
use std::fmt::Write;

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
fn vec([x, y, z]: Point) -> String {
    format!("{x} {y} {z}")
}
fn metres(p: Point) -> String {
    vec(p.map(|x| x * 0.001))
}
fn axes([x, y, _]: Basis) -> String {
    format!("{} {}", vec(x), vec(y))
}
fn inertial(v: &Properties) -> String {
    let [[xx, xy, xz], [_, yy, yz], [_, _, zz]] = v.inertia_kg_m2;
    format!(
        r#"<inertial pos="{}" mass="{}" fullinertia="{xx} {yy} {zz} {xy} {xz} {yz}"/>"#,
        metres(v.center_mm),
        v.mass_kg
    )
}
fn colliders(out: &mut String, parts: &[Proxy<'_>]) {
    for p in parts {
        let q = &p.pose;
        if p.shape == super::physical::Collider::Cylinder {
            writeln!(out, r#"      <geom class="collision" name="collision:{}" type="cylinder" pos="{}" xyaxes="{}" size="{} {}"/>"#,
                xml(p.part), metres(q.center_mm), axes(q.axes), q.size_mm[0]*0.0005, q.size_mm[2]*0.0005).unwrap();
            continue;
        }
        writeln!(
            out,
            r#"      <geom class="collision" name="collision:{}" pos="{}" xyaxes="{}" size="{}"/>"#,
            xml(p.part),
            metres(q.center_mm),
            axes(q.axes),
            metres(q.size_mm.map(|x| x * 0.5))
        )
        .unwrap();
    }
}
fn site(out: &mut String, p: &Plan, s: Frame) -> Result<()> {
    let name = xml(&p.site.name);
    writeln!(
        out,
        r#"      <site name="{name}" pos="{}" xyaxes="{}" size="0.001"/>"#,
        metres(s.origin),
        axes(s.axes)
    )
    .unwrap();
    writeln!(out,r#"      <site name="normal:{name}" pos="{}" zaxis="{}" type="cylinder" size="0.00025 0.001"/>"#,metres(s.origin),vec(direction(s, &p.site.normal_axis)?)).unwrap();
    Ok(())
}
fn sites(out: &mut String, d: &Resolved) -> Result<()> {
    let p = &d.spec.joint;
    let (s, _, _) = d.binding.check(d.authored.scene(), p, d.start)?;
    site(out, p, s)?;
    for (i, pad) in d.pads.iter().flatten().enumerate() {
        let half = pad.size_mm.map(|x| 0.5 * x);
        let sign = if i == 0 { 1. } else { -1. };
        let touch = std::array::from_fn(|j| pad.center_mm[j] + sign * half[0] * pad.axes[0][j]);
        writeln!(
            out,
            r#"      <site name="pad:{i}" type="box" pos="{}" xyaxes="{}" size="{}"/>"#,
            metres(pad.center_mm),
            axes(pad.axes),
            metres(half)
        )
        .unwrap();
        writeln!(
            out,
            r#"      <site name="touch:{i}" pos="{}" xyaxes="{}" size="0.0005"/>"#,
            metres(touch),
            axes(pad.axes)
        )
        .unwrap();
    }
    Ok(())
}

fn units(k: Kind) -> (&'static str, f64) {
    match k {
        Kind::Hinge => ("hinge", std::f64::consts::PI / 180.),
        Kind::Slide => ("slide", 0.001),
    }
}
fn header(
    name: &str,
    friction: f64,
    metadata: &str,
    art: &visual::Art,
    base: &super::physical::BodyData,
    scene: &crate::eval::Scene,
) -> Result<String> {
    Ok(format!(
        r#"<mujoco model="{}">
  <compiler angle="radian" inertiafromgeom="false" fusestatic="false"/>
  <option gravity="{}" timestep="0.00025" integrator="implicitfast" cone="elliptic" impratio="50" tolerance="1e-11"/>
  <default>
    <geom density="0"/>
    <site group="4" rgba="1 0.28 0.06 0"/>
    <default class="visual"><geom type="mesh" group="2" contype="0" conaffinity="0"/></default>
    <default class="collision"><geom type="box" group="3" contype="1" conaffinity="1" rgba="0.04 0.55 0.6 0" friction="{} 0 0" condim="3" solref="0.002 1" solimp="0.98 0.999 0.0005"/></default>
  </default>
  <custom>
{}  </custom>
  <asset>
{}  </asset>
  <worldbody>
    <body name="{}">
      {}
"#,
        xml(name),
        vec(super::GRAVITY),
        friction,
        metadata,
        art.assets,
        xml(&base.label),
        inertial(&base.sample(scene)?)
    ))
}
struct Joint<'a> {
    name: &'a str,
    props: Properties,
    plan: &'a Plan,
    start: f64,
    limit: f64,
    axis: &'a Axis,
    damping: f64,
}
impl Joint<'_> {
    fn open(&self, out: &mut String) {
        let (kind, factor) = units(self.plan.kind);
        writeln!(out,r#"      <body name="{}">
      {}
      <joint name="{}" type="{kind}" ref="{}" limited="true" range="0 {}" pos="{}" axis="{}" damping="{}" solreflimit="0.002 1"/>"#,xml(self.name),inertial(&self.props),xml(&self.plan.name),factor*self.start,factor*self.limit,metres(self.axis.o),vec(self.axis.u),self.damping).unwrap();
    }
}
pub(super) fn write(d: &Resolved) -> Result<String> {
    let p = &d.spec.joint;
    let f = d
        .spec
        .physics
        .as_ref()
        .ok_or("physical properties are required for MJCF")?;
    let (base, moving) = d.bodies.as_ref().ok_or("missing mass properties")?;
    let (_, factor) = units(p.kind);
    let scene = d.authored.scene();
    let art = visual::encode(scene, 2, |id| usize::from(d.binding.members.contains(id)))?;
    let metadata = format!(
        r#"    <text name="driver" data="{}"/><text name="upper_stop" data="{}"/>
    <text name="moving_group" data="{}"/><text name="site_part" data="{}"/>
    <text name="mass_scope" data="{}"/><text name="friction_origin" data="{}"/><text name="damping_origin" data="{}"/>
"#,
        xml(&p.driver),
        xml(&p.stop),
        xml(&p.group),
        xml(&p.site.part),
        xml(&f.coverage),
        xml(&f.friction.origin),
        xml(&f.damping.origin),
    );
    let mut out = header(
        &d.spec.design,
        f.friction.value,
        &metadata,
        &art,
        base,
        scene,
    )?;
    colliders(&mut out, &base.proxies(scene)?);
    out.push_str(&art.bodies[0]);
    // All frames are evaluated in the authored configuration. ref makes this the reset pose.
    Joint {
        name: &moving.label,
        props: moving.sample(scene)?,
        plan: p,
        start: d.start,
        limit: d.limit,
        axis: &d.binding.axis,
        damping: f.damping.value,
    }
    .open(&mut out);
    colliders(&mut out, &moving.proxies(scene)?);
    sites(&mut out, d)?;
    out.push_str(&art.bodies[1]);
    out.push_str("      </body>\n    </body>\n  </worldbody>\n  <keyframe>\n");
    let mut poses: Vec<_> = p.poses.iter().collect();
    poses.sort_by_key(|v| &v.name);
    for pose in poses {
        writeln!(
            out,
            r#"    <key name="{}" qpos="{}"/>"#,
            xml(&pose.name),
            super::sample_position(d.limit, pose.fraction) * factor
        )
        .unwrap();
    }
    out.push_str("  </keyframe>\n</mujoco>\n");
    Ok(out)
}

pub(super) fn assembly(d: &assembly::Resolved) -> Result<String> {
    let f = d
        .script
        .first
        .physics
        .as_ref()
        .ok_or("physical properties are required for MJCF")?;
    let scene = d.authored.scene();
    let n = d.tree.parent.len();
    let art = visual::encode(scene, n + 1, |id| d.tree.owner[id])?;
    let mut meta = String::new();
    for (p, _) in d.script.links() {
        writeln!(
            meta,
            r#"    <text name="driver:{}" data="{}"/><text name="upper_stop:{}" data="{}"/>"#,
            xml(&p.name),
            xml(&p.driver),
            xml(&p.name),
            xml(&p.stop)
        )
        .unwrap();
    }
    let base = &d.bodies[n];
    let mut out = header(scene.name(), f.friction.value, &meta, &art, base, scene)?;
    colliders(&mut out, &base.proxies(scene)?);
    out.push_str(&art.bodies[n]);

    // MJCF indexes coordinates in body traversal order, independent of declaration order.
    let mut order = Vec::with_capacity(n);
    children(d, n, &art, &mut out, &mut order)?;
    out.push_str("    </body>\n  </worldbody>\n  <keyframe>\n");
    for (name, q) in &d.named {
        let positions = order
            .iter()
            .map(|&(i, factor)| (q[i] * factor).to_string())
            .collect::<Vec<_>>()
            .join(" ");
        writeln!(
            out,
            r#"    <key name="{}" qpos="{}"/>"#,
            xml(name),
            positions
        )
        .unwrap();
    }
    out.push_str("  </keyframe>\n</mujoco>\n");
    Ok(out)
}

fn children(
    d: &assembly::Resolved,
    parent: usize,
    art: &visual::Art,
    out: &mut String,
    order: &mut Vec<(usize, f64)>,
) -> Result<()> {
    let scene = d.authored.scene();
    for (i, (p, physics)) in d.script.links().enumerate() {
        if d.tree.parent[i] != parent {
            continue;
        }
        let body = &d.bodies[i];
        // A child axis moves with its parent. Resolve both direction and pivot at reset.
        let axis = Axis::from(scene, &p.fixed)?;
        let (_, damping) = physics.ok_or("missing joint damping")?;
        Joint {
            name: &body.label,
            props: body.sample(scene)?,
            plan: p,
            start: d.start[i],
            limit: d.limit[i],
            axis: &axis,
            damping: damping.value,
        }
        .open(out);
        order.push((i, units(p.kind).1));
        colliders(out, &body.proxies(scene)?);
        site(out, p, axis.site(scene, p)?.0)?;
        out.push_str(&art.bodies[i]);
        children(d, i, art, out, order)?;
        out.push_str("      </body>\n");
    }
    Ok(())
}
