//! Qualify a larger pattern for the ordinary prism sweep. Only the two end
//! faces may need trimming. Keep the authored cutter extents on the design.
use super::*;

pub(super) fn prepare(tools: &mut [Tool], bands: &[Band], stock: Option<&Blank>) -> Result<()> {
    let limit = || {
        format!(
            "above {MAX_TOOLS} prisms use only separate through-holes in a plain cylinder or box"
        )
    };
    let (z, half_size) = match (stock, bands) {
        (None, [bottom, wall, top])
            if bands.iter().all(|b| b.center.is_none())
                && bottom.a[0] == 0.
                && bottom.a[1] == bottom.b[1]
                && wall.a[0] == wall.b[0]
                && top.b[0] == 0.
                && top.a[1] == top.b[1] =>
        {
            ([wall.a[1], wall.b[1]], None)
        }
        (
            Some(Blank::Box {
                size,
                bevel,
                hollow: None,
            }),
            _,
        ) if *bevel == Length::default() => {
            let [w, d, h] = size.map(Length::mm);
            ([0., h], Some([w / 2., d / 2.]))
        }
        _ => return Err(limit()),
    };
    for i in 0..tools.len() {
        let (previous, rest) = tools.split_at_mut(i);
        let t = &mut rest[0];
        let c = t.circle.filter(|_| t.role == Role::Cut).ok_or_else(limit)?;
        if t.z[0] > z[0] || t.z[1] < z[1] {
            return Err(format!("{}: extend the hole through both faces", t.name));
        }
        let [x, y] = c.center;
        let gap = match half_size {
            Some([w, d]) => (w - x.abs()).min(d - y.abs()) - c.radius,
            None => bands[1].a[0] - t.bounds[1],
        };
        if gap <= EPS {
            return Err(format!("{}: leave a gap to the stock edge", t.name));
        }
        for other in previous {
            let b = other.circle.unwrap();
            if norm(sub(c.center, b.center)) <= c.radius + b.radius + EPS {
                return Err(format!(
                    "{} and {}: leave a gap between holes",
                    other.name, t.name
                ));
            }
        }
        // Different cutter overhangs must not introduce empty sweep layers.
        t.z = z;
    }
    Ok(())
}
