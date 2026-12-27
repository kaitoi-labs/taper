use super::*;

impl Tool {
    pub(super) fn web(
        name: &str,
        heights: [Length; 2],
        end: [Length; 2],
        width: Length,
        radius: Length,
        bands: &[Band],
    ) -> Result<Self> {
        let z = heights.map(Length::mm);
        let end = end.map(Length::mm);
        let length = norm(end);
        let h = width.mm() / 2.;
        let t = radius.mm();
        let r = bands
            .iter()
            .filter(|b| {
                b.a[1] <= z[0]
                    && b.b[1] >= z[1]
                    && b.b[1] > b.a[1]
                    && b.a[0] == b.b[0]
                    && b.center.is_none()
            })
            .map(|b| b.a[0])
            .max_by(f64::total_cmp)
            .ok_or_else(|| {
                format!("{name}: fit the full web height on one cylindrical outside wall")
            })?;
        if h <= 0. || h >= r || t <= 0. {
            return Err(format!("{name}: use a positive root radius and a positive width below the {} mm wall diameter",2.*r));
        }
        // In the radial frame each root center is r+t from the axis,
        // and t from the tab side. The wall contact lies on that radius.
        let x = ((r - h) * (r + h + 2. * t)).sqrt();
        if length < r.max(x) + 0.001 - EPS {
            return Err(format!(
                "{name}: place the web end beyond {} mm from the axis or reduce the root radius",
                r.max(x)
            ));
        }
        let [u, v] = unit(end);
        let point = |a, b| [u * a - v * b, v * a + u * b];
        let contact = |side: f64| point(r * x / (r + t), side * r * (h + t) / (r + t));
        let root = |side: f64| Circle {
            center: point(x, side * (h + t)),
            radius: t,
        };
        let outline = vec![
            point(x, h),
            contact(1.),
            contact(-1.),
            point(x, -h),
            point(length, -h),
            point(length, h),
        ];
        let mut tool = Self::new(name, Role::Join, z, outline)?;
        tool.corners = vec![
            (0, root(1.)),
            (
                1,
                Circle {
                    center: [0.; 2],
                    radius: r,
                },
            ),
            (2, root(-1.)),
        ];
        tool.bounds = [r, length.hypot(h)];
        Ok(tool)
    }
}
