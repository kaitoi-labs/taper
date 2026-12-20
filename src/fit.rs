//! A nominal concentric fit and its permitted approximation in exported XY.
use crate::{
    design::Fit,
    eval::{Scene, Solid},
    Result,
};

#[derive(Clone, Debug)]
pub struct CheckedFit {
    pub name: String,
    pub plate: String,
    pub pins: String,
    pub count: usize,
    pub clearance_mm: f64,
    pub tolerance_mm: f64,
    pub(crate) radius: f64,
}

pub(crate) fn verify(scene: &Scene, name: &str, rule: &Fit) -> Result<CheckedFit> {
    let clearance = rule.clearance.positive("clearance")?.mm();
    let tolerance = rule.tolerance.positive("tolerance")?.mm();
    if tolerance >= clearance {
        return Err("fit tolerance must be smaller than the requested clearance".into());
    }
    let plate = scene
        .parts()
        .iter()
        .find(|p| p.path == rule.plate)
        .ok_or("no such plate")?;
    let Solid::Plate { height, holes, .. } = plate.solid.as_ref() else {
        return Err("expected plate".into());
    };
    if holes.is_empty() {
        return Err("fit needs through bores".into());
    }
    let mut radius: f64 = 0.;
    for bore in holes {
        if bore.hex {
            return Err("circular fit requires a round bore".into());
        }
        let path = if let Some((collection, member)) = rule.pins.split_once('.') {
            let (row, key) = bore.key.split_once('.').ok_or("missing bore key")?;
            if scene
                .collections()
                .get(collection)
                .and_then(|c| c.row.as_deref())
                != Some(row)
            {
                return Err(format!("{collection} must use bore row {row}"));
            }
            format!("{collection}.{key}.{member}")
        } else {
            format!("{}.{}", bore.key, rule.pins)
        };
        let pin = scene
            .parts()
            .iter()
            .find(|p| p.path == path)
            .ok_or_else(|| format!("missing pin {path}"))?;
        let (owner, at) = match pin.parent.map(|i| &scene.groups()[i]) {
            Some(site) if site.collection().is_some() => (site.parent, site.local.point(pin.at)),
            _ => (pin.parent, pin.at),
        };
        if owner != plate.parent {
            return Err(format!("{path} and plate must have the same parent frame"));
        }
        let Solid::Cylinder {
            radius: r,
            height: h,
        } = pin.solid.as_ref()
        else {
            return Err(format!("expected cylindrical pin {path}"));
        };
        if (at[0] - plate.at[0] - bore.x).hypot(at[1] - plate.at[1] - bore.y) > 1e-9 {
            return Err(format!("{path} is off the bore axis"));
        }
        if at[2] > plate.at[2] + 1e-9 || at[2] + h < plate.at[2] + height - 1e-9 {
            return Err(format!("{path} does not span the plate thickness"));
        }
        let actual = bore.radius - r;
        if (actual - clearance).abs() > 1e-9 {
            return Err(format!(
                "{path} radial clearance {actual:.6} mm disagrees with {clearance:.6} mm"
            ));
        }
        radius = radius.max(bore.radius);
    }
    Ok(CheckedFit {
        name: name.into(),
        plate: rule.plate.clone(),
        pins: rule.pins.clone(),
        count: holes.len(),
        clearance_mm: clearance,
        tolerance_mm: tolerance,
        radius,
    })
}

impl CheckedFit {
    /// For inscribed regular polygons, every point of each boundary is
    /// between the apothem and circumradius. The errors in the clearance
    /// have opposite signs. The larger radial sag bounds either direction,
    /// including arbitrary relative angular phase. Add both rounding budgets.
    pub(crate) fn check_mesh(&self, n: usize, rounding: f64) -> Result<()> {
        let bound = self.radius * (1. - (std::f64::consts::PI / n as f64).cos()) + rounding;
        if bound > self.tolerance_mm {
            return Err(format!("{}: {n} segments yield a radial error bound of {bound:.7} mm, over {:.7} mm. Increase --segments or export STEP.",self.name,self.tolerance_mm));
        }
        Ok(())
    }
}
