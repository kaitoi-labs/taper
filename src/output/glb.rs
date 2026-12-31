//! Binary glTF encoding, geometry buffers and material bindings.
use super::*;
use crate::mesh::paint::{linear, Ramp};
use crate::{design::Pattern, mesh::shading::display};
pub(super) mod tile;
use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hasher};

fn material(
    p: &Instance,
    texture: Option<usize>,
    program: Option<&crate::design::Program>,
    extensions: &mut BTreeSet<&'static str>,
) -> String {
    use crate::design::Effect;
    let [r, g, b] = p.color.map(linear);
    let f = display(p);
    let (metal, rough) = (f.metallic as f64 / 100., f.roughness as f64 / 100.);
    let recipe = f.texture.and_then(|t| {
        if let Pattern::Procedural(r) = t.pattern {
            Some(r)
        } else {
            None
        }
    });
    let mut map = String::new();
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
            Effect::Glow | Effect::BrightGlow(_) => {
                if let Effect::BrightGlow(n) = kind {
                    let key = "KHR_materials_emissive_strength";
                    extensions.insert(key);
                    optics = format!(r#""{key}":{{"emissiveStrength":{n}}}"#);
                }
                format!(r#","emissiveFactor":[{},{},{}]"#, s * r, s * g, s * b)
            }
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
    if let Some(i) = texture {
        use tile::Channel::*;
        let base = |i| format!(r#","baseColorTexture":{{"index":{i}}}"#);
        if recipe.is_some() {
            for (channel, id) in tile::channels(program).zip(i..) {
                match channel {
                    Color => map.push_str(&base(id)),
                    Normal => extra.push_str(&format!(r#","normalTexture":{{"index":{id}}}"#)),
                    Surface => {
                        map.push_str(&format!(r#","metallicRoughnessTexture":{{"index":{id}}}"#))
                    }
                    Emission => extra.push_str(&format!(
                        r#","emissiveFactor":[1,1,1],"emissiveTexture":{{"index":{id}}}"#
                    )),
                }
            }
        } else {
            map = base(i)
        }
    }
    let rough = match program {
        Some(p) if p.roughness.is_some() => 1.,
        None if recipe.is_some() && texture.is_some() => (2. * rough).min(1.),
        _ => rough,
    };
    let metal = if program.is_some_and(|p| p.metallic.is_some()) {
        1.
    } else {
        metal
    };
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
    let [r, g, b] = if f.gradient.is_some()
        || program.is_some_and(|p| p.color.is_some())
        || recipe.is_some_and(|r| r.dyes.is_some())
    {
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
fn project(v: Point, [a, b]: [usize; 2], scale: [crate::design::Length; 2]) -> [f32; 2] {
    [
        (v[a] / scale[0].mm()) as f32,
        (-v[b] / scale[1].mm()) as f32,
    ]
}
fn box_map(
    mesh: &Mesh,
    normals: &[Point],
    scale: [crate::design::Length; 2],
) -> (crate::mesh::shading::Shaded, Vec<[f32; 2]>) {
    let mut out = crate::mesh::shading::Shaded {
        mesh: Mesh::default(),
        normals: vec![],
    };
    let mut axes = vec![];
    let mut ids = vec![[u32::MAX; 3]; mesh.vertices.len()];
    for f in &mesh.faces {
        let d = crate::mesh::finish::box_plane(f.map(|i| mesh.vertices[i as usize]));
        let face = f.map(|index| {
            let i = index as usize;
            let id = &mut ids[i][d];
            if *id == u32::MAX {
                *id = axes.len() as u32;
                axes.push(project(
                    mesh.vertices[i],
                    crate::mesh::finish::PLANES[d],
                    scale,
                ));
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
    projected: Vec<[f32; 2]>,
    uv: Vec<[f32; 2]>,
}
fn split_uv(
    mesh: &Mesh,
    normals: &[Point],
    projected: &[[f32; 2]],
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
                if !projected.is_empty() {
                    axes.push(projected[i])
                }
                id
            })
        });
        out.mesh.faces.push(face)
    }
    Unwrapped {
        shaded: out,
        projected: axes,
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
    cache: Option<&mut MeshCache>,
) -> Result<Vec<u8>> {
    let (json, bin) = streams(scene, batch, mode, legacy, producer, size, cache)?;
    Ok(container(json, bin))
}

// Keep the ordinary glTF descriptor and the aligned, indexed buffers separate
// until a caller actually asks for a binary container.
pub(super) fn streams(
    scene: &Scene,
    batch: &Batch,
    mode: Sampling,
    legacy: Option<&BTreeMap<Pattern, Vec<u8>>>,
    producer: &crate::producer::Producer,
    size: Option<usize>,
    mut cache: Option<&mut MeshCache>,
) -> Result<(Vec<u8>, Vec<u8>)> {
    let atlas = if let Some(side) = size {
        Some(atlas::coordinates(
            batch,
            side,
            scene,
            true,
            cache.as_deref_mut(),
            |id, _, emit| {
                for &[a, b, c] in &batch.shapes[id].faces {
                    emit([a, b, c, a]);
                }
            },
        )?)
    } else {
        None
    };
    // If a material needs its own coordinates, keep the baking channel
    // at set 1 throughout the assembly, including untextured primitives.
    let second = atlas.is_some() && scene.parts().iter().any(|p| display(p).texture.is_some());
    let mut bin = Vec::new();
    let mut views = vec![];
    let mut accessors = vec![];
    let (objects, sizes) = material_maps(scene, batch, false, || false)?;
    let key = |id, index, p: &Instance| {
        let shape = id;
        let id = if atlas.is_some() { index } else { id };
        let f = crate::mesh::shading::mesh_finish(p, batch.adaptive_rounds);
        let crease = if legacy.is_some() && p.finish.is_none() {
            0
        } else {
            f.crease
        };
        (
            id,
            crease,
            f.planes,
            f.texture.map(|t| {
                (
                    t.axes,
                    // A different map side changes the chart coordinates even
                    // when two instances share exactly the same solid.
                    match t.pattern {
                        Pattern::Procedural(r) if r.shape(shape).is_some() => {
                            objects[&(r, Some(shape))].1.tile.width
                        }
                        _ => 0,
                    },
                    [
                        t.repeat,
                        match t.pattern {
                            Pattern::Procedural(r) => r.height,
                            _ => t.repeat,
                        },
                    ],
                )
            }),
        )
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
        let (mesh, normals, projected) = if let Some((None, _, scale)) = uv {
            let object = p
                .finish
                .and_then(|f| f.texture)
                .and_then(|t| match t.pattern {
                    Pattern::Procedural(r) => objects.get(&(r, Some(id))),
                    _ => None,
                });
            mapped = if let Some((_, object)) = object {
                let s = split_uv(mesh, normals, &[], &object.uv);
                (s.shaded, s.uv)
            } else {
                box_map(mesh, normals, scale)
            };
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
            .map(|layout| split_uv(mesh, normals, projected, &layout[index]));
        let (mesh, normals, projected) = if let Some(split) = &packed {
            (
                &split.shaded.mesh,
                split.shaded.normals.as_slice(),
                split.projected.as_slice(),
            )
        } else {
            (mesh, normals, projected)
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
        if let Some((axes, _, scale)) = uv {
            let offset = bin.len();
            for (i, v) in mesh.vertices.iter().enumerate() {
                for x in axes.map_or_else(|| projected[i], |axes| project(*v, axes, scale)) {
                    bin.extend(x.to_le_bytes());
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
                let paint = batch.paint.get(&id).filter(|p| p.gradient == Some(g));
                for &point in &mesh.vertices {
                    let rgb = paint
                        .and_then(|data| data.get(point))
                        .unwrap_or_else(|| ramp.at(point));
                    for c in rgb {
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
    let mut tile_count = 0;
    let mut nodes = vec![];
    let mut materials = vec![];
    let mut meshes = vec![];
    let mut bindings = BTreeMap::new();
    let mut palette = BTreeMap::new();
    let mut extensions = BTreeSet::new();
    for (index, (p, &i)) in scene.parts().iter().zip(&batch.indices).enumerate() {
        // A crease changes the vertex normals, not the material.
        let f = display(p);
        let shape = f.texture.and_then(|t| match t.pattern {
            Pattern::Procedural(r) => r.shape(i),
            _ => None,
        });
        let appearance = (
            shape,
            p.color,
            legacy.is_some() && p.finish.is_none(),
            f.metallic,
            f.roughness,
            f.ior_milli,
            f.gradient.is_some(),
            f.effect,
            f.texture.map(|t| t.pattern),
        );
        let mat = *palette.entry(appearance).or_insert_with(|| {
            let program = f.texture.and_then(|t| match t.pattern {
                Pattern::Procedural(r) => scene.material(r).map(AsRef::as_ref),
                _ => None,
            });
            let texture = f.texture.map(|t| {
                *tiles.entry((t.pattern, shape)).or_insert_with(|| {
                    let start = tile_count;
                    tile_count += if matches!(t.pattern, Pattern::Procedural(_)) {
                        tile::channels(program).count()
                    } else {
                        1
                    };
                    start
                })
            });
            materials.push(material(p, texture, program, &mut extensions));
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
    if let Some(c) = &mut cache {
        c.tiles.retain(|(r, p, size), _| {
            sizes.get(r) == Some(size) && p.as_ref() == scene.material(*r)
        });
    }
    let maps = if tiles.is_empty() {
        String::new()
    } else {
        let mut images = vec![String::new(); tile_count];
        let mut textures = images.clone();
        let mut push = |i: usize, png: &[u8]| {
            images[i] = format!(r#"{{"bufferView":{},"mimeType":"image/png"}}"#, views.len());
            textures[i] = format!(r#"{{"source":{i}}}"#);
            views.push(format!(
                r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#,
                bin.len(),
                png.len()
            ));
            bin.extend_from_slice(png);
            while !bin.len().is_multiple_of(4) {
                bin.push(0)
            }
        };
        for ((tile, shape), i) in tiles {
            if let Pattern::Procedural(r) = tile {
                let fresh;
                let program = scene.material(r);
                let body = program.map(AsRef::as_ref);
                let bake = || tile::maps(&r.bake(sizes[&r], body), body);
                let maps = if let Some(id) = shape {
                    fresh = tile::maps(&objects[&(r, Some(id))].1.tile, body);
                    &fresh
                } else if let Some(c) = &mut cache {
                    &*c.tiles
                        .entry((r, program.cloned(), sizes[&r]))
                        .or_insert_with(bake)
                } else {
                    fresh = bake();
                    &fresh
                };
                for (offset, png) in maps.iter().enumerate() {
                    push(i + offset, png);
                }
            } else {
                let png = legacy
                    .and_then(|m| m.get(&tile))
                    .cloned()
                    .unwrap_or_else(|| tile::png(tile));
                push(i, &png)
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
        let draft = if scene.drafted.is_empty() {
            String::new()
        } else {
            format!(r#","draft":{}"#, serde_json::json!(scene.drafted))
        };
        format!(
            r#","generator":"{}","extras":{{"website":"{}"{draft}}}"#,
            producer.label(),
            producer.url()
        )
    };
    let json=format!(r#"{{"asset":{{"version":"2.0"{credit}}}{used}{maps},"scene":0,"scenes":[{{"name":"{}","nodes":{roots:?}}}],"nodes":[{}],"materials":[{}],"meshes":[{}],"accessors":[{}],"bufferViews":[{}],"buffers":[{{"byteLength":{}}}]}}"#,scene.name(),nodes.join(","),materials.join(","),meshes.join(","),accessors.join(","),views.join(","),bin.len()).into_bytes();
    Ok((json, bin))
}

fn container(mut json: Vec<u8>, bin: Vec<u8>) -> Vec<u8> {
    while !json.len().is_multiple_of(4) {
        json.push(b' ')
    }
    let mut bytes = Vec::with_capacity(28 + json.len() + bin.len());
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
    bytes
}
