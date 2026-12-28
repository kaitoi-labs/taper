//! A grip follows opposite local X supports. The other two coordinates stay relative
//! to the named site. Use one box for the complete final straight approach of each finger.
use super::{query::P, travel::Fixed};
use crate::{design::Point, frame::Frame, mesh::Mesh, Result};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grip {
    #[serde(rename = "type")]
    pub(super) kind: String,
    pub(super) offset_mm: Point,
    pub(super) pad_mm: Point,
    pub approach_mm: f64,
    pub probe_mm: Point,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stop {
    pub part: String,
    pub point_mm: Point,
    #[serde(default, deserialize_with = "super::schema::present")]
    pub held: Option<BoxPose>,
    pub axis: String,
    pub size_mm: Point,
}
#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct BoxPose {
    pub center_mm: Point,
    pub axes: [Point; 3],
    pub size_mm: Point,
}
fn valid(size: Point) -> bool {
    size.iter().all(|v| v.is_finite() && *v > 0.)
}
impl BoxPose {
    pub fn validate(self) -> Result<()> {
        let [a, b, c] = self.axes.map(P);
        if !valid(self.size_mm)
            || !self.center_mm.iter().all(|v| v.is_finite())
            || !self.axes.iter().flatten().all(|v| v.is_finite())
            || [a, b, c].iter().any(|v| (v.len() - 1.).abs() > 1e-8)
            || (a.cross(b) - c).len() > 1e-8
            || a.dot(b).abs() > 1e-8
        {
            return Err("invalid oriented box".into());
        }
        Ok(())
    }
    pub fn fixed(self) -> Fixed {
        Fixed {
            center: P(self.center_mm),
            half: P(self.size_mm) * 0.5,
            frame: Frame {
                origin: self.center_mm,
                axes: self.axes,
                reflected: false,
            },
        }
    }
    pub fn against(frame: Frame, point: P, out: Point, size: Point) -> Self {
        let half = frame
            .axes
            .iter()
            .zip(size)
            .map(|(&a, v)| P(a).dot(P(out)).abs() * v / 2.)
            .sum();
        Self {
            center_mm: (point + P(out) * half).0,
            axes: frame.axes,
            size_mm: size,
        }
    }
}
impl Grip {
    pub fn validate(&self) -> Result<()> {
        if self.kind != "opposing_x"
            || self.offset_mm[0] != 0.
            || !self.offset_mm.iter().all(|v| v.is_finite())
            || !valid(self.probe_mm)
            || !valid(self.pad_mm)
            || !(0.01..=100.).contains(&self.approach_mm)
        {
            return Err("invalid grip dimensions or type".into());
        }
        Ok(())
    }
    pub fn support(&self, mesh: &Mesh, anchor: Point, x: f64) -> (f64, f64) {
        let center = [
            anchor[0] + x,
            anchor[1] + self.offset_mm[1],
            anchor[2] + self.offset_mm[2],
        ];
        let requested = self.pad_mm[1] * self.pad_mm[2];
        (
            super::footprint::supported(mesh, center, self.pad_mm),
            requested,
        )
    }
    pub fn jaws(&self, frame: Frame, lo: f64, hi: f64, extra: f64) -> [BoxPose; 2] {
        let mut size = self.pad_mm;
        size[0] += extra;
        [(-1., lo), (1., hi)].map(|(sign, x)| {
            let mut p = self.offset_mm;
            p[0] = x;
            BoxPose::against(frame, P(frame.point(p)), (P(frame.axes[0]) * sign).0, size)
        })
    }
}
pub fn extent(mesh: &Mesh, anchor: f64) -> Result<(f64, f64)> {
    let lo = mesh
        .vertices
        .iter()
        .map(|v| v[0])
        .fold(f64::INFINITY, f64::min)
        - anchor;
    let hi = mesh
        .vertices
        .iter()
        .map(|v| v[0])
        .fold(f64::NEG_INFINITY, f64::max)
        - anchor;
    if !lo.is_finite() || !hi.is_finite() || lo >= hi {
        return Err("no grip width".into());
    }
    Ok((lo, hi))
}
