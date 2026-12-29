//! Choose resolution from geometry without generating triangles.
use super::*;

/// A fixed count or a sampling plan for one scene. Recompute a chord
/// plan after editing the design. The radial count also governs fit tests.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Resolution {
    pub(crate) radial: usize,
    pub(crate) adaptive: Option<f64>,
    pub(crate) chord: Option<f64>,
    pub(crate) floor: usize,
    pub(crate) display: bool,
}
impl From<usize> for Resolution {
    fn from(radial: usize) -> Self {
        Self {
            radial,
            adaptive: None,
            chord: None,
            display: false,
            floor: 12,
        }
    }
}
pub(super) fn check_segments(n: usize) -> Result<()> {
    if !(12..=512).contains(&n) || !n.is_multiple_of(4) {
        return Err("segments must be a multiple of 4 from 12 to 512".into());
    }
    Ok(())
}
impl Resolution {
    /// A display heuristic for a whole assembly. Use world origins plus
    /// the largest volume-equivalent cube, so translating a design does
    /// not change quality. Never use this to assert a dimensional fit.
    pub fn display_target(scene: &crate::eval::Scene) -> crate::design::Length {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut scale = 0_f64;
        for p in scene.parts() {
            let center = p.frame.point(p.at);
            for k in 0..3 {
                lo[k] = lo[k].min(center[k]);
                hi[k] = hi[k].max(center[k]);
            }
            scale = scale.max(p.solid.volume().cbrt());
        }
        let span = sub(hi, lo);
        let microns = (scale.max(dot(span, span).sqrt()) / 4.8)
            .round()
            .clamp(5., 100.);
        crate::design::Length::nanometres(microns as i64 * 1000).expect("bounded display chord")
    }

    /// Cap the envelope on each wire independently. A thin spring
    /// should not lower the tolerance of a whole assembly.
    pub fn automatic(scene: &crate::eval::Scene) -> Result<Self> {
        Self::plan(scene, Self::display_target(scene), true)
    }
    pub(crate) fn wire_target(self, t: &crate::sweep::rail::Tube, sag: f64) -> f64 {
        if self.display {
            sag.min(t.diameter() * 0.05)
        } else {
            sag
        }
    }

    /// Raise the shared circular grid without tightening independent
    /// targets on paths, rounded stock or small cutting tools.
    pub fn with_radial_floor(mut self, count: usize) -> Result<Self> {
        check_segments(count)?;
        self.radial = self.radial.max(count);
        self.floor = self.floor.max(count);
        Ok(self)
    }

    fn angular(radius: f64, sag: f64) -> usize {
        if radius <= sag {
            return 12;
        }
        let step = (1. - sag / radius).acos();
        (std::f64::consts::PI / step).ceil() as usize
    }
    pub(crate) fn for_radius(self, radius: f64) -> usize {
        self.for_grid(radius, 4)
    }
    pub(crate) fn for_grid(self, radius: f64, multiple: usize) -> usize {
        self.adaptive.map_or(self.radial, |sag| {
            Self::angular(radius, sag)
                .clamp(12, self.radial)
                .next_multiple_of(multiple)
        })
    }
    /// Coupled circles share an angle count. Independent tools and sweep
    /// bands can use fewer samples. Trimmed surfaces still need verification.
    pub fn by_chord(scene: &crate::eval::Scene, chord: crate::design::Length) -> Result<Self> {
        Self::plan(scene, chord, false)
    }
    fn plan(
        scene: &crate::eval::Scene,
        chord: crate::design::Length,
        display: bool,
    ) -> Result<Self> {
        let sag = chord.positive("chord target")?.mm();
        let mut radius = 0_f64;
        let mut adaptive = false;
        for part in scene.parts() {
            let scale = match &*part.solid {
                Solid::Plate { holes, .. } => holes
                    .iter()
                    .filter(|b| !b.hex)
                    .map(|b| b.radius)
                    .fold(0., f64::max),
                Solid::Cylinder { radius, .. } => *radius,
                Solid::Shell(s) => s.plan.width.mm() / 2.,
                Solid::Cast(_) | Solid::Grooved(_) => continue,
                Solid::Composite(c) => {
                    adaptive |= c.radius > 0.;
                    c.radius
                }
                Solid::Panel(p) => {
                    adaptive = true;
                    p.stock.arc_radius()
                }
                Solid::Extrude(e) => {
                    let r = e.arc_radius();
                    adaptive |= r > 0. || e.boundary.rounding.is_some();
                    r
                }
                Solid::Sweep(_)
                | Solid::Tube(_)
                | Solid::Sheet(_)
                | Solid::Route(_)
                | Solid::Dish(_) => {
                    adaptive = true;
                    continue;
                }
                Solid::Revolve(body) => {
                    if !display && body.path().is_some() {
                        return Err("use automatic display quality or fixed segments for a freeform handle path".into());
                    }
                    // The cylindrical handle spends half as many samples on
                    // its section. Add its sag to that of the bend.
                    let tool = body.prisms().map_or(0., crate::turn::prism::tool_radius);
                    adaptive |= tool > 0.
                        || body.pull.is_some()
                        || body.prisms().is_some() && body.profile().any(|(_, _, c)| c.is_some());
                    body.joint().filter(|(_, t)| !t.profile_arc()).map_or(
                        body.radius().max(tool),
                        |(_, t)| {
                            // The cubic uses a full grid along the path. Size the
                            // display preview for its reach and larger end section.
                            let scale = t.curve.map_or_else(
                                || t.bend_scale() + 4. * t.r,
                                |c| t.rx.max(t.rz) + 4. * t.r.max(c.start).max(c.end),
                            );
                            body.radius().max(scale)
                        },
                    )
                }
            };
            radius = radius.max(scale);
        }
        // Fit pairs share one angular grid. Reserve a tenth of their
        // tolerance for storage and placement. Export checks the real bound.
        let fit_grid = scene
            .fits()
            .iter()
            .map(|fit| Self::angular(fit.radius, fit.tolerance_mm * 0.9))
            .max()
            .unwrap_or_default();
        let n = Self::angular(radius, sag).max(fit_grid.min(512));
        if n > 512 {
            return Err("chord target requires more than 512 segments".into());
        }
        Ok(Self {
            radial: n.max(12).next_multiple_of(4),
            adaptive: adaptive.then_some(sag),
            chord: Some(sag),
            display,
            floor: 12,
        })
    }
    pub fn uniform_count(self) -> Option<usize> {
        self.adaptive.is_none().then_some(self.radial)
    }
}

/// Return the count only when one integer can carry the entire plan.
pub fn chord_segments(scene: &crate::eval::Scene, chord: crate::design::Length) -> Result<usize> {
    Resolution::by_chord(scene, chord)?
        .uniform_count()
        .ok_or_else(|| {
            "sweeps and round tools use independent sampling. Use Resolution::by_chord".into()
        })
}
