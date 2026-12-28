//! Resolve the site once. The two fingers ride on opposite supports, independently of the marker.
use super::{
    plan::Plan,
    pose::direction,
    probes::{self, BoxPose, Grip},
    query::P,
    travel::{Joint, State, Sweep},
    Meshes,
};
use crate::{frame::Frame, mesh::Mesh, Result};
use serde_json::{json, Value};

pub struct Contact<'a> {
    target: &'a str,
    input: &'a Grip,
    lo: f64,
    hi: f64,
    probe: BoxPose,
    pads: [BoxPose; 2],
    corridors: [BoxPose; 2],
    coverage: [(f64, f64); 2],
    contacts: [bool; 2],
    hits: Vec<Value>,
    hazards: Vec<Value>,
    reverse: Joint,
    limit: f64,
}

impl<'a> Contact<'a> {
    pub fn bind(
        plan: &'a Plan,
        g: &'a Grip,
        site: Frame,
        meshes: &mut Meshes,
        joint: Joint,
        limit: f64,
    ) -> Result<Self> {
        let target = plan.site.part.as_str();
        let m = meshes.get(target)?;
        let anchor = plan.site.offset_mm;
        let (lo, hi) = probes::extent(m, anchor[0])?;
        let probe = BoxPose::against(
            site,
            P(site.origin),
            direction(site, &plan.site.normal_axis)?,
            g.probe_mm,
        );
        let pads = g.jaws(site, lo, hi, 0.);
        let corridors = g.jaws(site, lo, hi, g.approach_mm);
        for b in pads.into_iter().chain(corridors).chain([probe]) {
            b.validate()?
        }
        let coverage = [lo, hi].map(|x| g.support(m, anchor, x));
        Ok(Self {
            target,
            input: g,
            lo,
            hi,
            probe,
            pads,
            corridors,
            coverage,
            contacts: [false; 2],
            hits: vec![],
            hazards: vec![],
            reverse: Joint {
                axis: joint.axis * -1.,
                ..joint
            },
            limit,
        })
    }
    pub fn at(&self, f: Frame) -> [BoxPose; 2] {
        self.input.jaws(f, self.lo, self.hi, 0.)
    }
    pub fn inspect(&mut self, key: &str, moving: bool, mesh: &Mesh, frame: Frame) -> Result<()> {
        let reverse = self.reverse;
        let test = |p: BoxPose| Sweep::new(mesh, frame, &p.fixed(), reverse);
        let a = test(self.probe);
        if let Some(d) = a.gap(0., 1e-7) {
            if !d.is_finite() {
                return Err(format!("ambiguous approach on {key}"));
            }
            if d <= 1e-7 {
                self.hits
                    .push(json!({"part":key,"touch_only":a.contact_at(0.)}))
            }
        }
        for (i, p) in self.corridors.iter().enumerate() {
            let s = test(*p);
            if key == self.target {
                let (area, full) = self.coverage[i];
                self.contacts[i] = s.contact_at(0.)
                    && test(self.pads[i]).contact_at(0.)
                    && full.is_finite()
                    && full > 0.
                    && (area - full).abs() <= 1e-7 * full;
                if !self.contacts[i] {
                    self.hazards
                        .push(json!({"part":key,"jaw":i,"reason":"incomplete contact"}))
                }
            } else if moving {
                if s.gap(0., 1e-7).is_some_and(|v| !v.is_finite() || v <= 1e-7) {
                    self.hazards
                        .push(json!({"part":key,"jaw":i,"reason":"obstructed approach"}))
                }
            } else {
                // Both fingers move with the joint. Hold them still and move each fixed solid inversely.
                let out = s.cover(self.limit, super::INTERVAL, super::BUDGET);
                if out.exhausted || out.spans.iter().any(|e| e.state != State::Clear) {
                    self.hazards.push(json!({"part":key,"jaw":i,"intervals":out.spans,"budget_exceeded":out.exhausted}));
                }
            }
        }
        Ok(())
    }
    pub fn finish(self) -> (bool, Value) {
        let clear = self.hazards.is_empty() && self.contacts == [true, true];
        let area = self
            .coverage
            .map(|(area, requested)| json!({"supported_mm2":area,"requested_mm2":requested}));
        (
            clear,
            json!({"target":self.target,"jaw_span_mm":self.hi-self.lo,"clear":clear,"contact":self.contacts,
            "corridors":self.corridors,"surface":area,"hazards":self.hazards,
            "marker_probe":{"box":self.probe,"touches":self.hits}}),
        )
    }
}
