//! Binary glTF encoding, geometry buffers and material bindings.
use super::*;
use crate::mesh::paint::{linear, Ramp};
use crate::{design::Pattern, mesh::shading::display};
mod tile;
use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hasher};

fn material(
    p: &Instance,
    texture: Option<usize>,
    extensions: &mut BTreeSet<&'static str>,
) -> String {
    use crate::design::Effect;
    let [r, g, b] = p.color.map(linear);
    let f = display(p);
    let (metal, rough) = (f.metallic as f64 / 100., f.roughness as f64 / 100.);
    let map = texture.map_or_else(String::new, |i| {
        format!(r#","baseColorTexture":{{"index":{i}}}"#)
    });
    let mut alpha = 1.;
    let mut extra = String::new();
    let mut optics = String::new();
    if let Some((kind, v)) = f.effect {
        let s = f64::from(v) / 100.;
        extra = match kind {
            Effect::Opacity => {
                alpha = s;
                r#","alphaMode":"BLEND""#.into()
            }
            Effect::Glow => format!(r#","emissiveFactor":[{},{},{}]"#, s * r, s * g, s * b),
            Effect::Coat | Effect::Glass => {
                let (key, factor) = if kind == Effect::Glass {
                    ("KHR_materials_transmission", "transmissionFactor")
                } else {
                    ("KHR_materials_clearcoat", "clearcoatFactor")
                };
                extensions.insert(key);
                optics = format!(r#""{key}":{{"{factor}":{s}}}"#);
                String::new()
            }
        };
    }
    if f.ior_milli != 1500 {
        extensions.insert("KHR_materials_ior");
        if !optics.is_empty() {
            optics.push(',');
        }
        let index = f64::from(f.ior_milli) / 1000.;
        optics.push_str(&format!(r#""KHR_materials_ior":{{"ior":{index}}}"#));
    }
    if !optics.is_empty() {
        extra.push_str(&format!(r#","extensions":{{{optics}}}"#));
    }
    let [r, g, b] = if f.gradient.is_some() {
        [1.; 3]
    } else {
        [r, g, b]
    };
    format!(
        r#"{{"pbrMetallicRoughness":{{"baseColorFactor":[{r},{g},{b},{alpha}],"metallicFactor":{metal},"roughnessFactor":{rough}{map}}}{extra}}}"#
    )
}

// Split display vertices only where neighboring faces need different
// coordinates. Copy their smooth normals across the texture seam.
fn box_map(mesh: &Mesh, normals: &[Point]) -> (crate::mesh::shading::Shaded, Vec<[usize; 2]>) {
    let mut out = crate::mesh::shading::Shaded {
        mesh: Mesh::default(),
        normals: vec![],
    };
    let mut axes = vec![];
    let mut ids = vec![[u32::MAX; 3]; mesh.vertices.len()];
    for f in &mesh.faces {
        let [a, b, c] = f.map(|i| mesh.vertices[i as usize]);
        let n = cross(sub(b, a), sub(c, a)).map(f64::abs);
        // Tied projections must choose the same UV seam on native
        // and WebAssembly even if a trigonometric result differs by ulps.
        let eps = n[2].max(n[0]).max(n[1]) * 1e-10;
        let d = if n[2] + eps >= n[0].max(n[1]) {
            2
        } else {
            usize::from(n[1] > n[0] + eps)
        };
        let face = f.map(|index| {
            let i = index as usize;
            let id = &mut ids[i][d];
            if *id == u32::MAX {
                *id = axes.len() as u32;
                axes.push([[1, 2], [0, 2], [0, 1]][d]);
                out.mesh.vertices.push(mesh.vertices[i]);
                if !normals.is_empty() {
                    out.normals.push(normals[i])
                }
            }
            *id
        });
        out.mesh.faces.push(face)
    }
    (out, axes)
}

// Attribute indices in glTF are shared. Duplicate only the vertices at
// atlas seams, after computing the normals and any material projection.
struct Unwrapped {
    shaded: crate::mesh::shading::Shaded,
    planes: Vec<[usize; 2]>,
    uv: Vec<[f32; 2]>,
}
fn split_uv(
    mesh: &Mesh,
    normals: &[Point],
    planes: &[[usize; 2]],
    layout: &[atlas::Corners],
) -> Unwrapped {
    debug_assert_eq!(mesh.faces.len(), layout.len());
    let mut out = crate::mesh::shading::Shaded {
        mesh: Mesh::default(),
        normals: vec![],
    };
    let mut axes = vec![];
    let mut coords = vec![];
    let mut ids = std::collections::HashMap::new();
    for (f, uv) in mesh.faces.iter().zip(layout) {
        let face = std::array::from_fn(|j| {
            let i = f[j] as usize;
            *ids.entry((i, uv[j].map(f32::to_bits))).or_insert_with(|| {
                let id = coords.len() as u32;
                coords.push(uv[j]);
                out.mesh.vertices.push(mesh.vertices[i]);
                if !normals.is_empty() {
                    out.normals.push(normals[i])
                }
                if !planes.is_empty() {
                    axes.push(planes[i])
                }
                id
            })
        });
        out.mesh.faces.push(face)
    }
    Unwrapped {
        shaded: out,
        planes: axes,
        uv: coords,
    }
}

pub(super) fn glb(
    scene: &Scene,
    batch: &Batch,
    mode: Sampling,
    legacy: Option<&BTreeMap<Pattern, Vec<u8>>>,
    producer: &crate::producer::Producer,
    size: Option<usize>,
) -> Result<Vec<u8>> {
    let atlas = if let Some(side) = size {
        let mut charts = Vec::with_capacity(batch.shapes.len());
        for m in &batch.shapes {
            let cells = m
                .faces
                .iter()
                .map(|&[a, b, c]| [a, b, c, a])
                .collect::<Vec<_>>();
            charts.push(atlas::Charts::new(m, &cells)?);
        }
        Some(atlas::pack(&charts, &batch.indices, side, scene, true)?)
    } else {
        None
    };
    // If a material needs its own coordinates, keep the baking channel
    // at set 1 throughout the assembly, including untextured primitives.
    let second = atlas.is_some() && scene.parts().iter().any(|p| display(p).texture.is_some());
    let mut bin = Vec::new();
    let mut views = vec![];
    let mut accessors = vec![];
    let key = |id, index, p: &Instance| {
        let id = if atlas.is_some() { index } else { id };
        let f = crate::mesh::shading::mesh_finish(p, batch.adaptive_rounds);
        let crease = if legacy.is_some() && p.finish.is_none() {
            0
        } else {
            f.crease
        };
        (id, crease, f.planes, f.texture.map(|t| (t.axes, t.repeat)))
    };
    // Color streams can differ even when two instances share positions and normals.
    let mut ramps = BTreeMap::<_, BTreeSet<_>>::new();
    for (index, (p, &id)) in scene.parts().iter().zip(&batch.indices).enumerate() {
        if let Some(g) = p.finish.and_then(|f| f.gradient) {
            ramps.entry(key(id, index, p)).or_default().insert(g);
        }
    }
    let mut colors = BTreeMap::new();
    let mut geometry = BTreeMap::new();
    let mut buffers = BTreeMap::new();
    for (index, (p, &id)) in scene.parts().iter().zip(&batch.indices).enumerate() {
        let key = key(id, index, p);
        let (_, crease, planes, uv) = key;
        if geometry.contains_key(&key) {
            continue;
        }
        let start = bin.len();
        let source = &batch.shapes[id];
        let shaded = (crease > 0).then(|| {
            crate::mesh::shading::smooth(source, crease, planes, &p.solid, batch.adaptive_rounds)
        });
        let mesh = shaded.as_ref().map_or(source, |s| &s.mesh);
        let normals = shaded.as_ref().map_or(&[][..], |s| s.normals.as_slice());
        let mapped;
        let (mesh, normals, planes) = if matches!(uv, Some((None, _))) {
            mapped = box_map(mesh, normals);
            (
                &mapped.0.mesh,
                mapped.0.normals.as_slice(),
                mapped.1.as_slice(),
            )
        } else {
            (mesh, normals, &[][..])
        };
        let packed = atlas
            .as_ref()
            .map(|layout| split_uv(mesh, normals, planes, &layout[index]));
        let (mesh, normals, planes) = if let Some(split) = &packed {
            (
                &split.shaded.mesh,
                split.shaded.normals.as_slice(),
                split.planes.as_slice(),
            )
        } else {
            (mesh, normals, planes)
        };
        let offset = bin.len();
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for &v in &mesh.vertices {
            let point = rounded(metres(v));
            for a in 0..3 {
                lo[a] = lo[a].min(point[a]);
                hi[a] = hi[a].max(point[a]);
            }
            floats(&mut bin, point);
        }
        let view = views.len();
        views.push(format!(
            r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{},"target":34962}}"#,
            bin.len() - offset
        ));
        accessors.push(format!(r#"{{"bufferView":{view},"componentType":5126,"count":{},"type":"VEC3","min":{lo:?},"max":{hi:?}}}"#,mesh.vertices.len()));
        let offset = bin.len();
        // Reserve the primitive restart value. Preserve the original
        // binary layout for scripts with no presentation rules.
        let small = shaded.is_some() && mesh.vertices.len() <= u16::MAX as usize;
        for tri in &mesh.faces {
            let orig = tri.map(|j| metres(mesh.vertices[j as usize]));
            check_triangle(orig, orig.map(rounded))?;
            if small {
                for &i in tri {
                    bin.extend((i as u16).to_le_bytes())
                }
            } else {
                u32s(&mut bin, tri);
            }
        }
        views.push(format!(
            r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{},"target":34963}}"#,
            bin.len() - offset
        ));
        while !bin.len().is_multiple_of(4) {
            bin.push(0)
        }
        let component = if small { 5123 } else { 5125 };
        accessors.push(format!(
            r#"{{"bufferView":{},"componentType":{component},"count":{},"type":"SCALAR"}}"#,
            view + 1,
            mesh.faces.len() * 3
        ));
        if !normals.is_empty() {
            let offset = bin.len();
            for [x, y, z] in normals {
                floats(&mut bin, [*x, *z, -y]);
            }
            views.push(format!(
                r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{},"target":34962}}"#,
                bin.len() - offset
            ));
            accessors.push(format!(
                r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC3"}}"#,
                view + 2,
                normals.len()
            ));
        }
        let texcoords =
            |views: &mut Vec<String>, accessors: &mut Vec<String>, offset: usize, end: usize| {
                accessors.push(format!(
                    r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC2"}}"#,
                    views.len(),
                    mesh.vertices.len()
                ));
                views.push(format!(
                    r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{},"target":34962}}"#,
                    end - offset
                ));
            };
        if let Some((axes, scale)) = uv {
            let offset = bin.len();
            for (i, v) in mesh.vertices.iter().enumerate() {
                let [a, b] = axes.unwrap_or_else(|| planes[i]);
                for x in [v[a], -v[b]] {
                    bin.extend(((x / scale.mm()) as f32).to_le_bytes())
                }
            }
            texcoords(&mut views, &mut accessors, offset, bin.len());
        }
        // Separate parts can emit identical local attributes. Compare the
        // encoded data, including indices, normals and UVs, before sharing.
        // Transforms, names and material bindings stay on their own nodes.
        let mut binding = view;
        if matches!(
            mode,
            Sampling::Compact | Sampling::Assembly | Sampling::Lightweight
        ) {
            let bytes = &bin[start..];
            let mut hash = DefaultHasher::new();
            hash.write(bytes);
            let format = (
                mesh.vertices.len(),
                mesh.faces.len(),
                small,
                !normals.is_empty(),
                uv.is_some(),
                hash.finish(),
            );
            let (offset, previous) = *buffers.entry(format).or_insert((start, view));
            if offset != start && bin[offset..offset + bytes.len()] == *bytes {
                bin.truncate(start);
                views.truncate(view);
                accessors.truncate(view);
                binding = previous;
            }
        }
        // Positions, indices and normals often repeat. Only the atlas
        // coordinates must be unique for each placement.
        let chart = packed.as_ref().map(|unwrapped| {
            let id = views.len();
            let offset = bin.len();
            for pair in &unwrapped.uv {
                for x in pair {
                    bin.extend(x.to_le_bytes())
                }
            }
            texcoords(&mut views, &mut accessors, offset, bin.len());
            id
        });
        geometry.insert(key, (binding, chart));
        for &g in ramps.get(&key).into_iter().flatten() {
            colors.entry((binding, g)).or_insert_with(|| {
                let ramp = Ramp::new(g, &mesh.vertices);
                let offset = bin.len();
                // Normalized RGBA16 keeps dark stops precise and the stride 4-byte aligned.
                for &point in &mesh.vertices {
                    for c in ramp.at(point) {
                        bin.extend(((c * 65535.).round() as u16).to_le_bytes());
                    }
                    bin.extend(u16::MAX.to_le_bytes());
                }
                let id = views.len();
                views.push(format!(r#"{{"buffer":0,"byteOffset":{offset},"byteLength":{},"target":34962}}"#,bin.len()-offset));
                accessors.push(format!(r#"{{"bufferView":{id},"componentType":5123,"normalized":true,"count":{},"type":"VEC4"}}"#,mesh.vertices.len()));
                id
            });
        }
    }
    let mut tiles = BTreeMap::new();
    let mut nodes = vec![];
    let mut materials = vec![];
    let mut meshes = vec![];
    let mut bindings = BTreeMap::new();
    let mut palette = BTreeMap::new();
    let mut extensions = BTreeSet::new();
    for (index, (p, &i)) in scene.parts().iter().zip(&batch.indices).enumerate() {
        // A crease changes the vertex normals, not the material.
        let f = display(p);
        let appearance = (
            p.color,
            legacy.is_some() && p.finish.is_none(),
            f.metallic,
            f.roughness,
            f.gradient.is_some(),
            f.effect,
            f.texture.map(|t| t.pattern),
        );
        let mat = *palette.entry(appearance).or_insert_with(|| {
            let texture = f.texture.map(|t| {
                let next = tiles.len();
                *tiles.entry(t.pattern).or_insert(next)
            });
            materials.push(material(p, texture, &mut extensions));
            materials.len() - 1
        });
        let binding = key(i, index, p);
        let (_, crease, _, uv) = binding;
        let (pos, chart) = geometry[&binding];
        let stream = f.gradient.map(|g| colors[&(pos, g)]);
        let mesh = *bindings.entry((pos, mat, stream,chart)).or_insert_with(|| {
            let normal=if crease>0 {format!(r#","NORMAL":{}"#,pos+2)}else{String::new()};
            let material_uv=uv.map(|_|pos+2+usize::from(crease>0));
            let mut coord=material_uv.or(chart).map_or_else(String::new,|channel|format!(r#","TEXCOORD_0":{channel}"#));
            if let Some(channel)=chart.filter(|_|second){coord.push_str(&format!(r#","TEXCOORD_1":{channel}"#))}
            let tint = stream.map_or_else(String::new, |c| format!(r#","COLOR_0":{c}"#));
            meshes.push(format!(r#"{{"primitives":[{{"attributes":{{"POSITION":{pos}{normal}{coord}{tint}}},"indices":{},"material":{mat}}}]}}"#,pos+1));
            meshes.len()-1
        });
        // Only validated ASCII identifiers and dots are allowed in scene paths.
        nodes.push(format!(
            r#"{{"name":"{}","mesh":{mesh},"translation":{:?}}}"#,
            p.path,
            metres(p.at)
        ));
    }
    let mut roots = vec![];
    let count = scene.parts().len();
    let mut children = vec![vec![]; scene.groups().len()];
    for (i, parent) in scene
        .parts()
        .iter()
        .map(|p| p.parent)
        .chain(scene.groups().iter().map(|g| g.parent))
        .enumerate()
    {
        match parent {
            Some(j) => children[j].push(i),
            None => roots.push(i),
        }
    }
    for (g, kids) in scene.groups().iter().zip(children) {
        nodes.push(
            serde_json::json!({"name":g.name,"children":kids,"matrix":g.local.gltf()}).to_string(),
        );
    }
    debug_assert_eq!(nodes.len(), count + scene.groups().len());
    let used = if extensions.is_empty() {
        String::new()
    } else {
        format!(
            r#","extensionsUsed":{:?}"#,
            extensions.into_iter().collect::<Vec<_>>()
        )
    };
    let maps = if tiles.is_empty() {
        String::new()
    } else {
        let mut images = vec![String::new(); tiles.len()];
        let mut textures = images.clone();
        for (tile, i) in tiles {
            let png = legacy
                .and_then(|m| m.get(&tile))
                .cloned()
                .unwrap_or_else(|| tile::png(tile));
            images[i] = format!(r#"{{"bufferView":{},"mimeType":"image/png"}}"#, views.len());
            textures[i] = format!(r#"{{"source":{i}}}"#);
            views.push(format!(
                r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#,
                bin.len(),
                png.len()
            ));
            bin.extend_from_slice(&png);
            while !bin.len().is_multiple_of(4) {
                bin.push(0)
            }
        }
        format!(
            r#","images":[{}],"textures":[{}]"#,
            images.join(","),
            textures.join(",")
        )
    };
    let credit = if producer.legacy {
        String::new()
    } else {
        format!(
            r#","generator":"{}","extras":{{"website":"{}"}}"#,
            producer.label(),
            producer.url()
        )
    };
    let mut json=format!(r#"{{"asset":{{"version":"2.0"{credit}}}{used}{maps},"scene":0,"scenes":[{{"name":"{}","nodes":{roots:?}}}],"nodes":[{}],"materials":[{}],"meshes":[{}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]}}"#,scene.name(),nodes.join(","),materials.join(","),meshes.join(","),accessors.join(","),views.join(","),bin.len()).into_bytes();
    while json.len() % 4 != 0 {
        json.push(b' ')
    }
    let mut bytes = vec![];
    u32s(
        &mut bytes,
        &[
            0x46546c67,
            2,
            (28 + json.len() + bin.len()) as u32,
            json.len() as u32,
            0x4e4f534a,
        ],
    );
    bytes.extend(json);
    u32s(&mut bytes, &[bin.len() as u32, 0x004e4942]);
    bytes.extend(bin);
    Ok(bytes)
}
