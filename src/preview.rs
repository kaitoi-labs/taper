//! Orthographic CPU preview from the same tessellation used for mesh export.
use crate::{
    design::{Effect, Finish, Pattern, Point},
    eval::Scene,
    mesh::{cross, dot, sub},
    output::{placed, Batch},
    Result,
};
pub(crate) const DEFAULT_SIZE: [usize; 2] = [900, 600];

fn project(p: Point, view: u32) -> Point {
    let [x, y, z] = p;
    match view {
        1 => return [x, -z, -y],
        2 => return [-x, -z, y],
        3 => return [-y, -z, -x],
        4 => return [y, -z, x],
        5 => return [x, -y, z],
        _ => (),
    }
    let (s, c) = 0.38_f64.sin_cos();
    let (t, u) = 0.78_f64.sin_cos();
    let y = -s * p[0] + c * p[1];
    [c * p[0] + s * p[1], -t * y - u * p[2], -u * y + t * p[2]]
}
fn edge(a: Point, b: Point, p: Point) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

// Restrict a wide triangle to the columns it can cover in a strip of
// scanlines. Include the full row heights, leaving half a pixel of margin
// around sample centers. Nearly degenerate projections use the full box.
fn columns(
    [a, b, c]: [Point; 3],
    area: f64,
    xs: &std::ops::Range<usize>,
    rows: &std::ops::Range<usize>,
) -> std::ops::Range<usize> {
    if xs.len() < 16 || area.abs() < 0.001 {
        return xs.clone();
    }
    let (bottom, top) = (rows.start as f64, rows.end as f64);
    let (mut lo, mut hi) = (xs.end, xs.start);
    for (p, q) in [(a, b), (b, c), (c, a)] {
        let (p, q) = if p[1] <= q[1] { (p, q) } else { (q, p) };
        if q[1] < bottom || p[1] > top {
            continue;
        }
        let x = |y| p[0] + (q[0] - p[0]) * ((y - p[1]) / (q[1] - p[1]));
        let l = if p[1] < bottom { x(bottom) } else { p[0] };
        let r = if q[1] > top { x(top) } else { q[0] };
        lo = lo.min(l.min(r).floor() as usize);
        hi = hi.max(l.max(r).ceil() as usize);
    }
    xs.start.max(lo)..xs.end.min(hi)
}

// Match round-to-nearest followed by saturating conversion. Below 0.5,
// adding the half first can round the last representable value up to 1.
// This avoids a software round for each channel on WebAssembly.
fn channel(x: f64) -> u8 {
    if x < 0.5 {
        0
    } else {
        (x + 0.5) as u8
    }
}
// A neutral studio light for judging a finish. Hosts choose their own
// environment when displaying the exported metallic/roughness material.
fn studio(
    rgb: [u8; 3],
    emitter: [u8; 3],
    f: &Finish,
    [roughness, metallic]: [u8; 2],
    n: Point,
    back: [u8; 3],
) -> [u8; 3] {
    let inv = 1. / dot(n, n).sqrt().max(1e-12);
    let [x, y, z] = n.map(|v| v * inv);
    let m = metallic as f64 / 100.;
    let r = roughness as f64 / 100.;
    let fill = 0.54 + 0.51 * (-0.44 * x - 0.68 * y + 0.58 * z).max(0.);
    let shine = (1. - 0.76 * r)
        * (-0.25 * x - 0.38 * y + 0.89056 * z)
            .clamp(0., 1.)
            .powf(5. + 80. * (1. - r).powi(2));
    let band = (1. - r) * (-((2. * x * z - 0.62) / (0.12 + 0.48 * r)).powi(2)).exp();
    // Relative normal-incidence reflectance. At the default index
    // the dielectric reflects 4%. Preserve metal and coat highlights.
    let index = f64::from(f.ior_milli);
    let relative = (5. * (index - 1000.) / (index + 1000.)).powi(2);
    let gloss = (0.78 * shine + 0.55 * band) * (1. + (1. - m) * (relative - 1.));
    std::array::from_fn(|i| {
        let c = f64::from(rgb[i]);
        let b = f64::from(back[i]);
        let base = c * fill * (1. - 0.24 * m) + gloss * (56. + m * c);
        let Some((kind, v)) = f.effect else {
            return channel(base);
        };
        let s = f64::from(v) / 100.;
        let rim = (1. - z.abs().min(1.)).powi(5);
        let light = match kind {
            Effect::Glass => {
                base * (1. - s)
                    + s * ((0.85 + 0.15 * c / 255.) * b * (1. - rim) + 155. * rim + 65. * gloss)
            }
            Effect::Opacity => s * base + (1. - s) * b,
            Effect::Glow => base.hypot(s.sqrt() * f64::from(emitter[i])),
            Effect::BrightGlow(n) => base.hypot((s * f64::from(n)).sqrt() * f64::from(emitter[i])),
            Effect::Coat => base + s * (96. * (shine.powi(3) + band.powi(3)) + 90. * rim),
        };
        channel(light)
    })
}
fn translucent(f: Option<Finish>) -> bool {
    matches!(
        f.and_then(|f| f.effect),
        Some((Effect::Glass | Effect::Opacity, _))
    )
}
pub(crate) fn render(scene: &Scene, batch: &Batch) -> Result<Vec<u8>> {
    view(
        scene,
        batch,
        0,
        false,
        &crate::producer::Producer::default(),
    )
}
pub(crate) fn view(
    scene: &Scene,
    batch: &Batch,
    angle: u32,
    legacy: bool,
    producer: &crate::producer::Producer,
) -> Result<Vec<u8>> {
    Ok(raster(
        scene,
        batch,
        (angle, legacy),
        producer,
        DEFAULT_SIZE,
        None,
        &|| false,
    )?
    .0)
}

/// One corner of an interactive preview triangle in camera space.
/// Right, up, toward viewer. The visible frame has height 2, centred at zero.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DisplayVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub rgba: [u8; 4],
    pub metallic: u8,
    pub roughness: u8,
    pub reserved: [u8; 2],
}

/// Display data in draw order. When indices are absent, each consecutive
/// triple of vertices forms a triangle. Positions use the snapshot camera.
#[derive(Default, Debug)]
pub struct DisplayMesh {
    pub vertices: Vec<DisplayVertex>,
    pub indices: Option<Vec<u32>>,
    /// Parallel UV stream only for designs with procedural finishes.
    pub uv: Vec<[f32; 2]>,
    /// Consecutive RGBA tiles. Vertex reserved[0] holds the one-based tile id.
    pub tiles: Vec<[u8; 4]>,
}

impl DisplayMesh {
    // Keep the previous upper bound on bytes handed to the shell. For
    // ordinary models leave the fast, non-indexed path unchanged.
    fn reserve(&mut self, triangles: usize, tiles: usize) -> Option<usize> {
        use crate::mesh::finish::PREVIEW_SIDE;
        const LIMIT: usize = 1_500_000 * size_of::<DisplayVertex>();
        let count = triangles.checked_mul(3)?;
        let pixels = tiles.checked_mul(PREVIEW_SIDE * PREVIEW_SIDE)?;
        let bytes = LIMIT.checked_sub(pixels.checked_mul(size_of::<[u8; 4]>())?)?;
        let mut stride = size_of::<DisplayVertex>();
        if tiles > 0 {
            stride += size_of::<[f32; 2]>();
        }
        let max_vertices = if count <= bytes / stride {
            self.indices = None;
            count
        } else {
            let ids = self.indices.as_mut()?;
            let left = bytes.checked_sub(count.checked_mul(size_of::<u32>())?)?;
            ids.try_reserve_exact(count).ok()?;
            left / stride
        };
        self.vertices.try_reserve_exact(max_vertices).ok()?;
        if tiles > 0 {
            self.uv.try_reserve_exact(max_vertices).ok()?;
            self.tiles.try_reserve_exact(pixels).ok()?;
        }
        Some(max_vertices)
    }
}

#[derive(Clone, Copy)]
struct Projection<'a> {
    id: u8,
    tile: &'a crate::mesh::finish::Tile,
    uv: [[f64; 2]; 3],
    basis: [Point; 2],
    dyed: bool,
    program: Option<&'a crate::design::Program>,
}

impl Projection<'_> {
    fn shade(
        &self,
        [u, v, w]: Point,
        color: [u8; 3],
        finish: &Finish,
        n: Point,
    ) -> ([u8; 3], [u8; 2], Point, [u8; 3]) {
        let [a, b, c] = self.uv;
        let st = std::array::from_fn(|k| u * a[k] + v * b[k] + w * c[k]);
        let texel = if self.program.is_some() {
            self.tile.smooth_sample(st)
        } else {
            self.tile.sample(st)
        };
        let rgb = if self.dyed {
            texel.color
        } else {
            std::array::from_fn(|k| {
                ((u16::from(color[k]) * u16::from(texel.color[k]) + 127) / 255) as u8
            })
        };
        let scaled = |scale: u8, x: u8| ((u16::from(scale) * u16::from(x) + 127) / 255) as u8;
        let roughness = match self.program {
            Some(p) if p.roughness.is_some() => scaled(100, texel.rough),
            Some(_) => finish.roughness,
            None => scaled(finish.roughness.min(50) * 2, texel.rough),
        };
        let metal = if self.program.is_some_and(|p| p.metallic.is_some()) {
            scaled(100, texel.metal)
        } else {
            finish.metallic
        };
        let [x, y, z] = texel.normal.map(|v| f64::from(v) / 127.5 - 1.);
        let length = dot(n, n).sqrt().max(1e-12);
        let [du, dv] = self.basis;
        let normal = std::array::from_fn(|k| n[k] * z / length + du[k] * x + dv[k] * y);
        (rgb, [roughness, metal], normal, texel.emission)
    }
}
pub(crate) fn raster(
    scene: &Scene,
    batch: &Batch,
    (angle, legacy): (u32, bool),
    producer: &crate::producer::Producer,
    [width, height]: [usize; 2],
    mut corners: Option<&mut DisplayMesh>,
    cancelled: &dyn Fn() -> bool,
) -> Result<(Vec<u8>, Point)> {
    let (cols, rows) = (width * 2, height * 2);
    let project = |p| project(p, angle);
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for (obj, &index) in scene.parts().iter().zip(&batch.indices) {
        if cancelled() {
            return Err("preview cancelled".into());
        }
        for &v in &batch.shapes[index].vertices {
            let point = placed(obj, v);
            for k in 0..3 {
                min[k] = min[k].min(point[k]);
                max[k] = max[k].max(point[k]);
            }
            let p = project(point);
            for k in 0..2 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
    }
    let scale = 0.90 * (cols as f64 / (high[0] - low[0])).min(rows as f64 / (high[1] - low[1]));
    let center_z = project(std::array::from_fn(|i| (min[i] + max[i]) * 0.5))[2];
    let (tiles, _) = crate::output::material_maps(scene, batch, true, cancelled)?;
    let mut max_vertices = 0;
    if let Some(buf) = &mut corners {
        let count: usize = batch
            .indices
            .iter()
            .map(|&i| batch.shapes[i].faces.len())
            .sum();
        // Never hand the host a partial mesh. Large scenes retain the still.
        if let Some(limit) = buf.reserve(count, tiles.len()) {
            max_vertices = limit;
            if !tiles.is_empty() {
                let side = crate::mesh::finish::PREVIEW_SIDE;
                buf.tiles.resize(tiles.len() * side * side, [0; 4]);
                for (id, mapped) in tiles.values() {
                    let start = (*id as usize - 1) * side * side;
                    for (dest, p) in buf.tiles[start..].iter_mut().zip(&mapped.tile.pixels) {
                        let [r, g, b] = p.color;
                        *dest = [r, g, b, p.rough];
                    }
                }
            }
        } else {
            **buf = DisplayMesh::default();
            corners = None;
        }
    }
    let mut depth = vec![f64::NEG_INFINITY; cols * rows];
    let mut pixels = vec![[234u8, 237, 238]; cols * rows];
    let mut remaining = 400_000_000usize;
    let mut cache = std::collections::BTreeMap::new();
    // Composite the nearest visible optical surface over the opaque
    // pass. Keep an immutable background so part order cannot tint twice.
    let parts = scene.parts().iter().zip(&batch.indices);
    // Shading has already split creases. Reuse an index only within
    // one placement and only when normals are defined per vertex.
    let mut remap = Vec::new();
    let mut background = None;
    for (obj, &index) in parts
        .clone()
        .filter(|(p, _)| !translucent(p.finish))
        .chain(parts.filter(|(p, _)| translucent(p.finish)))
    {
        if translucent(obj.finish) && background.is_none() {
            background = Some(pixels.clone());
        }
        let source = &batch.shapes[index];
        let f = crate::mesh::shading::mesh_finish(obj, batch.adaptive_rounds);
        let material = f.texture.and_then(|t| match t.pattern {
            Pattern::Procedural(r) => Some((t, r)),
            _ => None,
        });
        let program = material
            .and_then(|(_, r)| scene.material(r))
            .map(AsRef::as_ref);
        let sheet = material.map(|(_, r)| &tiles[&(r, r.shape(index))]);
        let object = sheet.is_some_and(|(_, map)| !map.uv.is_empty());
        let box_uv = !object && material.is_some_and(|(t, _)| t.axes.is_none());
        let implicit_flat = legacy && obj.finish.is_none();
        let shading = (!implicit_flat && f.crease > 0).then(|| {
            cache.entry((index, f.crease, f.planes)).or_insert_with(|| {
                crate::mesh::shading::smooth(
                    source,
                    f.crease,
                    f.planes,
                    &obj.solid,
                    batch.adaptive_rounds,
                )
            })
        });
        let mesh = shading.as_ref().map_or(source, |s| &s.mesh);
        if let Some(buf) = &mut corners {
            if buf.indices.is_some() {
                remap.clear();
                let count = if shading.is_some() && !object {
                    mesh.vertices.len() * if box_uv { 3 } else { 1 }
                } else {
                    0
                };
                if remap.try_reserve(count).is_err() {
                    **buf = DisplayMesh::default();
                    corners = None;
                } else {
                    remap.resize(count, u32::MAX);
                }
            }
        }
        let ramp = f
            .gradient
            .map(|g| crate::mesh::paint::Ramp::new(g, &mesh.vertices));
        for (i, face) in mesh.faces.iter().enumerate() {
            if i % 1024 == 0 && cancelled() {
                return Err("preview cancelled".into());
            }
            let colors = ramp
                .as_ref()
                .map(|r| face.map(|i| r.at(mesh.vertices[i as usize])));
            let plane = if box_uv {
                crate::mesh::finish::box_plane(face.map(|i| mesh.vertices[i as usize]))
            } else {
                0
            };
            let map = material.map(|(t, r)| {
                let (id, mapped) = sheet.unwrap();
                let tile = &mapped.tile;
                let [a, b] = t.axes.unwrap_or(crate::mesh::finish::PLANES[plane]);
                let axis = |i: usize, sign| {
                    let mut v = [0.; 3];
                    v[i] = sign;
                    project(obj.frame.vector(v))
                };
                let (uv, basis) = if object {
                    let uv: [[f64; 2]; 3] = std::array::from_fn(|j| mapped.uv[i][j].map(f64::from));
                    let [o, q, s] = face.map(|v| mesh.vertices[v as usize]);
                    let (e, h) = (sub(q, o), sub(s, o));
                    let [[u, v], [x, y], [w, z]] = uv;
                    let sign = ((x - u) * (z - v) - (w - u) * (y - v)).signum();
                    let dir = |m: f64, n: f64| {
                        let d = std::array::from_fn(|k| sign * (m * e[k] - n * h[k]));
                        let l = dot(d, d).sqrt().max(1e-12);
                        project(obj.frame.vector(d.map(|t| t / l)))
                    };
                    (uv, [dir(z - v, y - v), dir(u - w, u - x)])
                } else {
                    (
                        face.map(|i| {
                            let p = mesh.vertices[i as usize];
                            [p[a] / t.repeat.mm(), -p[b] / r.height.mm()]
                        }),
                        [axis(a, 1.), axis(b, -1.)],
                    )
                };
                Projection {
                    id: *id,
                    tile,
                    uv,
                    basis,
                    dyed: r.dyes.is_some() || program.is_some_and(|p| p.color.is_some()),
                    program,
                }
            });
            let world = face.map(|i| placed(obj, mesh.vertices[i as usize]));
            let normal = cross(sub(world[1], world[0]), sub(world[2], world[0]));
            let normals = shading
                .as_ref()
                .map(|s| face.map(|i| project(obj.frame.vector(s.normals[i as usize]))));
            let flat = project(if obj.frame.reflected {
                normal.map(|v| -v)
            } else {
                normal
            });
            let constant =
                (map.is_none() && normals.is_none() && f.effect.is_none() && colors.is_none())
                    .then(|| {
                        if implicit_flat {
                            let d = dot(normal, [-0.42, -0.44, 0.79]) / dot(normal, normal).sqrt();
                            let light =
                                0.62 + 0.49 * (if obj.frame.reflected { -d } else { d }).max(0.);
                            obj.color.map(|v| channel(light * v as f64))
                        } else {
                            studio(
                                obj.color,
                                obj.color,
                                &f,
                                [f.roughness, f.metallic],
                                flat,
                                [0; 3],
                            )
                        }
                    });
            let [a, b, c] = world.map(|p| {
                let [x, y, z] = project(p);
                [
                    (x - (low[0] + high[0]) * 0.5) * scale + cols as f64 / 2.,
                    (y - (low[1] + high[1]) * 0.5) * scale + rows as f64 / 2.,
                    z,
                ]
            });
            if let Some(buf) = &mut corners {
                let opacity = match f.effect {
                    Some((Effect::Glass, v)) => 100 - v,
                    Some((Effect::Opacity, v)) => v,
                    _ => 100,
                };
                let unit = 2. / rows as f64;
                for (j, [x, y, z]) in [a, b, c].into_iter().enumerate() {
                    if let Some(ids) = &mut buf.indices {
                        let next = buf.vertices.len() as u32;
                        if let Some(id) =
                            remap.get_mut(face[j] as usize + plane * mesh.vertices.len())
                        {
                            if *id != u32::MAX {
                                ids.push(*id);
                                continue;
                            }
                            *id = next;
                        }
                        if buf.vertices.len() >= max_vertices {
                            **buf = DisplayMesh::default();
                            corners = None;
                            break;
                        }
                        ids.push(next);
                    }
                    if !tiles.is_empty() {
                        buf.uv
                            .push(map.map_or([0.; 2], |m| m.uv[j].map(|x| x as f32)));
                    }
                    let tint = if map.is_some_and(|m| m.dyed) {
                        [255; 3]
                    } else {
                        obj.color
                    };
                    let [r, g, b] = colors.map_or(tint, |cs| crate::mesh::paint::srgb(cs[j]));
                    let n = normals.map_or(flat, |ns| ns[j]);
                    let norm = dot(n, n).sqrt().max(1e-12);
                    buf.vertices.push(DisplayVertex {
                        position: [
                            (x - cols as f64 * 0.5) * unit,
                            1. - y * unit,
                            (z - center_z) * scale * unit,
                        ]
                        .map(|v| v as f32),
                        normal: [n[0], -n[1], n[2]].map(|v| (v / norm) as f32),
                        rgba: [r, g, b, (u16::from(opacity) * 255 / 100) as u8],
                        metallic: f.metallic,
                        roughness: match program {
                            Some(p) if p.roughness.is_some() => 50,
                            Some(_) => f.roughness / 2,
                            None => f.roughness,
                        },
                        reserved: [map.map_or(0, |m| m.id), 0],
                    });
                }
            }
            let area = edge(a, b, c);
            if area.abs() < 1e-12 {
                continue;
            }
            let span = |i: usize, max: usize| {
                (a[i].min(b[i]).min(c[i]).floor() as usize)
                    ..(a[i].max(b[i]).max(c[i]).ceil() as usize).min(max)
            };
            let xs = span(0, cols);
            let ys = span(1, rows);
            const ROWS: usize = 8;
            for start in (ys.start..ys.end).step_by(ROWS) {
                let rows = start..(start + ROWS).min(ys.end);
                let span = columns([a, b, c], area, &xs, &rows);
                // Charge the clipped strip, including a small floor for
                // edge setup. Long diagonal slivers can leave nearly
                // their entire bounding box empty.
                let work = span.len().max(xs.len().min(8)) * rows.len();
                remaining = remaining
                    .checked_sub(work)
                    .ok_or("preview pixel budget exceeded")?;
                for y in rows {
                    for x in span.clone() {
                        let pt = [x as f64 + 0.5, y as f64 + 0.5, 0.];
                        let u = edge(b, c, pt) / area;
                        let v = edge(c, a, pt) / area;
                        let w = 1. - u - v;
                        let z = u * a[2] + v * b[2] + w * c[2];
                        let i = y * cols + x;
                        if u.min(v).min(w) >= -1e-9 && z > depth[i] {
                            depth[i] = z;
                            pixels[i] = constant.unwrap_or_else(|| {
                                let n = normals.map_or(flat, |[a, b, c]| {
                                    std::array::from_fn(|k| u * a[k] + v * b[k] + w * c[k])
                                });
                                let color = colors.map_or(obj.color, |[a, b, c]| {
                                    crate::mesh::paint::srgb(std::array::from_fn(|k| {
                                        u * a[k] + v * b[k] + w * c[k]
                                    }))
                                });
                                let (rgb, properties, normal, emission) = map
                                    .as_ref()
                                    .map_or((color, [f.roughness, f.metallic], n, [0; 3]), |m| {
                                        m.shade([u, v, w], color, &f, n)
                                    });
                                let lit = studio(
                                    rgb,
                                    obj.color,
                                    &f,
                                    properties,
                                    normal,
                                    background.as_ref().map_or([0; 3], |b| b[i]),
                                );
                                if emission == [0; 3] {
                                    lit
                                } else {
                                    std::array::from_fn(|i| {
                                        f64::from(lit[i]).hypot(f64::from(emission[i])).round()
                                            as u8
                                    })
                                }
                            })
                        }
                    }
                }
            }
        }
    }
    let credit = if producer.legacy {
        String::new()
    } else {
        format!("# {}\n", producer.credit())
    };
    let mut bytes = format!("P6\n{credit}{width} {height}\n255\n").into_bytes();
    bytes.reserve(width * height * 3);
    for y in (0..rows).step_by(2) {
        for x in (0..cols).step_by(2) {
            let i = y * cols + x;
            for (channel, _) in pixels[i].iter().enumerate() {
                let sum: u16 = [i, i + 1, i + cols, i + cols + 1]
                    .map(|j| u16::from(pixels[j][channel]))
                    .iter()
                    .sum();
                bytes.push(((sum + 2) / 4) as u8);
            }
        }
    }
    if cancelled() {
        return Err("preview cancelled".into());
    }
    Ok((bytes, sub(max, min)))
}
