//! Machine-readable scene and change reports.
use crate::{
    eval::{Scene, Solid},
    revision::Changes,
    Result,
};
use std::collections::BTreeSet;

/// List editable declarations in source order without building solids.
pub fn params(source: &str) -> Result<serde_json::Value> {
    let mut values = Vec::new();
    crate::language::parse_recording(source, &mut |d| {
        values.push(serde_json::json!({
            "name":d.name, "kind":d.kind, "line":d.line, "expression":d.expression,
            "value":d.value, "unit":d.unit
        }));
    })?;
    Ok(serde_json::Value::Array(values))
}

// A real point is valid. Flag strong compression for review in inspect
// without changing validation or introducing a mesh pass.
fn concentrated_ends(
    mut sizes: impl Iterator<Item = f64>,
    measure: &str,
) -> Option<serde_json::Value> {
    let first = sizes.next()?;
    let (mut peak, mut last) = (first, first);
    for size in sizes {
        peak = peak.max(size);
        last = size;
    }
    (8. * first.min(last) < peak).then(|| {
        serde_json::json!({
            "measure": measure, "first_mm": first, "last_mm": last, "max_mm": peak
        })
    })
}

fn perimeter(ring: &[[f64; 3]]) -> f64 {
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]))
        .sum()
}

pub fn inspect(s: &Scene, c: &Changes) -> serde_json::Value {
    use serde_json::json;
    let parent = |i: Option<usize>| i.map(|n| &s.groups()[n].name);
    let groups = s
        .groups()
        .iter()
        .map(|g| {
            json!({
                "name": g.name, "parent": parent(g.parent), "axes": g.local.axes,
                "offset_mm": g.local.origin, "reflected": g.local.reflected
            })
        })
        .collect::<Vec<_>>();
    let collections = s
        .collections()
        .iter()
        .map(|(name, c)| {
            use crate::design::Argument;
            let mut record = json!({
                "name":name,"component":c.template.name,"count":c.count,"row":c.row,
                "arguments_mm":c.template.arguments.iter().map(|a| match a {
                    Argument::Length(l) => Some(l.mm()), _ => None
                }).collect::<Vec<_>>(),
                "members":c.template.members.iter().map(|(k,_)|k).collect::<Vec<_>>()
            });
            let colors = c
                .template
                .arguments
                .iter()
                .map(|a| match a {
                    Argument::Color(c) => Some(*c),
                    _ => None,
                })
                .collect::<Vec<_>>();
            if colors.iter().any(Option::is_some) {
                record["arguments_srgb"] = json!(colors);
            }
            record
        })
        .collect::<Vec<_>>();
    let fits = s
        .fits()
        .iter()
        .map(|f| {
            json!({
                "name": f.name, "plate": f.plate, "pins": f.pins, "count": f.count,
                "clearance_mm": f.clearance_mm, "tolerance_mm": f.tolerance_mm
            })
        })
        .collect::<Vec<_>>();
    let rows = s
        .rows()
        .iter()
        .map(|(name, l)| {
            json!({
                "name": name, "minimum_mm": l.minimum.mm(), "pitch_mm": l.pitch,
                "keys": l.keys, "centers_mm": l.centers
            })
        })
        .collect::<Vec<_>>();
    let parts = s.parts().iter().map(|p| {
        let mut info = match &*p.solid {
            Solid::Grooved(b)=>json!({"kind":"grooved","step":if b.seam.is_some(){"fitted"}else{"faceted"},"facets":b.mesh.faces.len(),
                "grooves":b.cuts.iter().map(|(name,g)| json!({"name":name,"depth_mm":g.depth.mm(),"round_mm":g.round.map(|d|d.mm()),"count":g.repeat.map_or(1,|v|v.0)})).collect::<Vec<_>>()}),
            Solid::Cast(c)=>{
                let mut cast=json!({"kind":"cast","pitch_mm":c.plan.pitch.mm(),"blend_mm":c.plan.blend.mm(),"subdivide":c.plan.subdivide,"adapt_mm":c.plan.adapt.mm(),"members":c.plan.members,"cutters":c.plan.cutters,"resolved_cells":c.decisions,"facets":c.facets.len(),"step":"faceted"});
                if let Some(s)=&c.skin{
                    cast["step"]=json!("curved");
                    cast["curved_faces"]=json!(s.count());
                    cast["rms_error_mm"]=json!(s.error[0]);
                    cast["max_error_mm"]=json!(s.error[1]);
                }
                for (k,v) in [("fillet_mm",c.plan.fillet),("bevel_mm",c.plan.bevel),("shell_mm",c.plan.shell)]{
                    if v.nm()!=0 {cast[k]=json!(v.mm());}
                }
                if !c.plan.edge_on.is_empty(){cast["edge_on"]=json!(c.plan.edge_on);}
                if !c.plan.intersect.is_empty(){
                    cast["intersect"]=json!(c.plan.intersect);
                }
                if !c.plan.member_blends.is_empty(){
                    cast["member_blends_mm"]=c.plan.member_blends.iter().map(|(key,w)|(key.clone(),json!(w.mm()))).collect::<serde_json::Map<_,_>>().into();
                }
                cast
            },
            Solid::Composite(c)=>json!({"kind":"compose","operations":c.operations(),"height_range_mm":c.height}),
            Solid::Revolve(b) => json!({"kind":"revolve","radius_mm":b.radius(),
                "bands_rz_mm": b.profile().map(|(a,z,c)|json!({"start":a,"end":z,"arc_center":c})).collect::<Vec<_>>(),
                "joined_arc_mm": b.attachment().map(|[x,z,rx,rz,d]|json!({"x":x,"z":z,"rx":rx,"rz":rz,"diameter":d}))}),
            Solid::Panel(p) => json!({
                "kind":"panel", "poles_mm":p.poles(), "datum_mm":p.datum(),
                "bowl":p.bowl().map(|(c,r)| json!({"center_mm":c, "radius_mm":r}))
            }),
            Solid::Dish(d) => json!({
                "kind":"dish", "levels_mm":d.heights().collect::<Vec<_>>(), "poles_mm":d.poles(), "datum_mm":d.datum()
            }),
            Solid::Extrude(e) => match e.stock() {
                crate::turn::Blank::Filleted{size,radii}=>json!({
                    "kind":"box", "size_mm":size.map(|x|x.mm()),"fillets_mm":radii.iter().map(|(k,v)|(k,v.mm())).collect::<std::collections::BTreeMap<_,_>>()
                }),
                crate::turn::Blank::Rounded{size,radius}=>json!({
                    "kind":"box", "size_mm":size.map(|x|x.mm()),"round_mm":radius.mm()
                }),
                stock @ (crate::turn::Blank::Polygon { heights, outline } |
                crate::turn::Blank::RoundedPolygon { heights, outline, .. }) => {
                    let mut meta=json!({
                        "kind":"extrude", "heights_mm":heights.map(|x|x.mm()),
                        "outline_mm":outline.iter().map(|p|p.map(|x|x.mm())).collect::<Vec<_>>()
                    });
                    if let crate::turn::Blank::RoundedPolygon { radius,.. }=stock {
                        meta["round_mm"]=json!(radius.mm());
                    }
                    meta
                },
                crate::turn::Blank::Box { size, bevel, hollow } => json!({
                    "kind":"extrude", "size_mm":size.map(|x|x.mm()),
                    "bevel_mm":bevel.mm(), "hollow_mm":hollow.map(|h|h.map(|x|x.mm()))
                }),
            },
            Solid::Shell(s) => {
                use crate::turn::wall::Action;
                let features=s.plan().features.iter().map(|(key,a)|{
                    let (kind,dimensions)=match a {
                        Action::Grip(d)=>("grip",d.as_slice()),
                        Action::Pad(d)=>("pad",d.as_slice()),
                        Action::Hole(d)=>("hole",d.as_slice()),
                    };
                    json!({"name":key,"kind":kind,"through":key.split_once('.').map(|p|p.0),"dimensions_mm":dimensions.iter().map(|v|v.mm()).collect::<Vec<_>>()})
                }).collect::<Vec<_>>();
                json!({"kind":"shell","width_mm":s.plan().width.mm(),"depth_mm":s.plan().depth.map(|v|v.mm()),"height_mm":s.plan().height.mm(),"wall_mm":s.plan().hollow[0].mm(),"base_mm":s.plan().hollow[1].mm(),"features":features})
            }
            Solid::Sheet(s) => {
                let mut info=json!({"kind":"sheet","rows":s.rows(),"columns":s.columns(),"closed":s.closed()});
                use crate::sweep::sheet::Fit;
                match s.fit.as_deref() {
                    Some(Fit::Rib {host,rise,embed})=>{
                        info["thickness_mm"] = json!(s.thickness());
                        info["kind"] = json!("rib");
                        info["host"] = json!(host);
                        info["rise_mm"] = json!(rise.mm());
                        info["embed_mm"] = json!(embed.mm());
                    }
                    Some(Fit::Seat{host,gap,samples})=>{
                        info["kind"]=json!("seat");
                        info["host"]=json!(host);
                        info["rise_mm"]=json!(s.points[0][2]);
                        info["clearance_mm"]=json!(gap.mm());
                        info["sampled_gap_mm"]=json!(samples);
                    }
                    None=>{info["thickness_mm"]=json!(s.thickness());}
                }
                if s.is_fair(){info["fair"]=json!(true);}
                if let Some(span) = s.span {info["span"]=json!(span);}
                if !s.window_outline().is_empty(){info["window_outline_normalized"]=json!(s.window_outline());}
                else if s.window_outlines().any(|p|!p.is_empty()){info["window_outlines_normalized"]=json!(s.window_outlines().collect::<Vec<_>>());}
                if !s.windows().is_empty(){info["windows_percent"]=json!(s.windows());}
                if s.tiles()>1 {info["tiles"]=json!(s.tiles());info["opening_count"]=json!(s.opening_count());}
                info
            },
            Solid::Route(t) => match t.source() {
                crate::sweep::route::Source::Levels(levels)=>{
                    let mut info=json!({"kind":"loft","levels_mm":levels,"unit_outline":t.outline()});
                    if let Some(r) = t.rim(){info["rim_mm"]=json!(r);}
                    if let Some(c) = t.crown(){info["crown_percent"]=json!(c);}
                    if t.is_fair() {
                        info["fair"]=json!(true);
                        if t.outline().is_empty() && !t.open_foot() {
                            let spans = levels.iter().map(|v| v[0].hypot(v[1]));
                            if let Some(ends) = concentrated_ends(spans, "section_diagonal") {
                                info["concentrated_ends"]=ends;
                            }
                        }
                    }
                    if !t.centers().is_empty() { info["centers_mm"]=json!(t.centers()); }
                    info
                },
                crate::sweep::route::Source::Sections(rings)=>{
                    let mut info = json!({"kind":"loft","sections_mm":rings,"centers_mm":t.centers()});
                    if t.is_fair(){info["fair"]=json!(true);}
                    if t.is_spline(){
                        info["spline"]=json!(true);
                        if !t.open_foot(){
                            let loops = rings.iter().map(|r| perimeter(r));
                            if let Some(ends) = concentrated_ends(loops, "control_perimeter") {
                                info["concentrated_ends"]=ends;
                            }
                        }
                    }
                    if let Some(r)=t.rim_radius_mm(){info["rim_radius_mm"]=json!(r);}
                    if let Some((right,floor,lift,rows))=t.inlay(){
                        info["inlay"]=json!({"right_xy":right,"floor_mm":floor,"lift_mm":lift,"z_left_right_mm":rows});
                    }
                    if let Some((right,floor,fillet,rows))=t.pocket(){
                        info["pocket"]=json!({"right_xy":right,"floor_mm":floor,"fillet_mm":fillet,"z_left_right_mm":rows});
                    } else if t.piercings().next().is_some(){
                        info["pierce"]=json!(t.piercings().map(|(right,rows)|json!({"right_xy":right,"z_left_right_mm":rows})).collect::<Vec<_>>());
                    } else if t.pockets().next().is_some(){
                        info["pockets"]=json!(t.pockets().map(|(right,floor,fillet,rows)|json!({"right_xy":right,"floor_mm":floor,"fillet_mm":fillet,"z_left_right_mm":rows})).collect::<Vec<_>>());
                    }
                    info
                },
                crate::sweep::route::Source::Guided(p)=>{
                use crate::sweep::route::Section;
                let shape=match &p.section {Section::Oval(_)=>"oval",Section::Rectangle(_)=>"rectangle",Section::Outline(_)=>"outline"};
                json!({"kind":"route","section":shape,"unit_outline":t.outline(),"span_mm":t.sizes(),"guide":p.guide,"roll_deg":p.roll,"twist_deg":p.twist,"core_percent":p.core,"points_mm":p.poles.iter().map(|pt|pt.map(|x|x.mm())).collect::<Vec<_>>()})
            }},
            Solid::Tube(t) => {
                use crate::sweep::rail::Path;
                match t.path() {
                    Path::Helix{radius,rise,turns,left}=>json!({"kind":"helix","diameter_mm":t.diameter(),"radius_mm":radius.mm(),"rise_mm":rise.mm(),"turns":turns,"left":left}),
                    Path::Coil{guide,radius,turns,left,phase,leads}=>json!({"kind":"coil","diameter_mm":t.diameter(),"radius_mm":radius.mm(),"turns":turns,"left":left,"phase_deg":phase,"terminals_mm":leads.as_deref().map(|v|[v[0],v[v.len()-1]].map(|p|p.map(|x|x.mm()))),"lead_controls_mm":leads.as_deref().filter(|v|v.len()==4).map(|v|[v[1],v[2]].map(|p|p.map(|x|x.mm()))),"guide_poles_mm":guide.iter().map(|pt|pt.map(|x|x.mm())).collect::<Vec<_>>()}),
                    Path::Cubic(p)=>json!({"kind":"rail","diameter_mm":t.diameter(),"points_mm":p.iter().map(|pt|pt.map(|x|x.mm())).collect::<Vec<_>>()})
                }
            }
            Solid::Sweep(v) => {
                let mut body=json!({
                    "kind":"sweep","height_mm":v.height.mm(),"twist_deg":v.twist,
                    "lip_mm":v.lip.map(|x|x.map(|r|r.mm())),"radii_mm":v.radii.map(|r|r.mm()),
                    "bow_mm":v.bow.mm()
                });
                if v.tip!=v.radii {body["tip_mm"]=json!(v.tip.map(|r|r.mm()));}
                body
            },
            Solid::Plate { bevel, width, depth, height, holes } => {
                let bores = holes.iter().map(|b| json!({
                    "name": b.key, "local_xy_mm": [b.x, b.y],
                    "profile": if b.hex {"hexagon"} else {"circle"}, "diameter_mm": b.radius*2.,
                    "across_flats_mm": if b.hex {b.radius*3f64.sqrt()} else {b.radius*2.}
                })).collect::<Vec<_>>();
                json!({"kind":"plate","bevel_mm":bevel,"size_mm":[width,depth,height],"bores":bores})
            }
            Solid::Cylinder { radius, height } => json!({
                "kind":"cylinder","diameter_mm":radius*2.,"height_mm":height
            }),
        };
        let tools = match &*p.solid {
            Solid::Revolve(b) => b.prisms(),
            Solid::Panel(p)=>Some(p.stock.prisms()),
            Solid::Extrude(e) => Some(e.prisms()),
            _ => None,
        };
        if let Some(prisms) = tools {
            info["prisms"] = json!(prisms.iter().map(|(k,p)| {
                use crate::turn::Footprint;
                let mut item=json!({"key":k, "add":p.add, "heights_mm":p.heights.map(|z|z.mm())});
                match &p.outline {
                    Footprint::Polygon(poly)=>item["outline_mm"]=json!(poly.iter().map(|v|v.map(|p|p.mm())).collect::<Vec<_>>()),
                    Footprint::Web{end,width,radius}=>{
                        item["end_mm"]=json!(end.map(|l|l.mm()));
                        item["width_mm"]=json!(width.mm());
                        item["root_radius_mm"]=json!(radius.mm());
                    }
                    Footprint::Disk{center,diameter}=>{
                        item["center_mm"]=json!(center.map(|l|l.mm()));
                        item["diameter_mm"]=json!(diameter.mm());
                    }
                }
                item
            }).collect::<Vec<_>>());
        }
        if let Solid::Revolve(b) = &*p.solid {
            if let Some((direction,half,profile))=b.pull(){
                info["pull"]=json!({"direction_deg":direction,"half_span_deg":half,"from_to_reach_drop_mm":profile});
            }
            if let Some([x, lo, hi, width, bore]) = b.pad() {
                info["pad_mm"] = json!({
                    "x": x, "low": lo, "high": hi, "width": width, "bore": bore
                });
            }
            if let Some((points, [width, start, end])) = b.path() {
                info["path_mm"] = json!({
                    "control": points, "width": width, "start": start, "end": end
                });
            }
            if let Some(r) = b.pattern() {
                info["radial"] = json!({
                    "count": r.count, "degrees": r.degrees,
                    "slot_mm": r.slot.map(|a| a.map(|v| v.mm())),
                    "cut_mm": r.cuts.first().filter(|_|r.cuts.len()==1).map(|c| [c.diameter.mm(),c.z.mm()]),
                    "join_mm": r.join.map(|b| [b.diameter.mm(),b.z.mm(),b.end.mm()]),
                });
                if let Some(b) = r.join.filter(|b| b.blend.nm()!=0) {
                    info["radial"]["join_blend_mm"] = json!(b.blend.mm());
                }
                if let Some(b) = r.join.filter(|b| b.tilt != 0) {
                    info["radial"]["join_tilt_deg"] = json!(b.tilt);
                }
                if let Some(relief) = &r.relief {
                    info["radial"]["relief"] = json!({
                        "start_mm": relief.start.mm(), "end_mm": relief.end.mm(),
                        "depth_mm": relief.depth.mm(), "ramp_mm": relief.ramp.mm(),
                        "span_deg": relief.span
                    });
                }
                if r.cuts.len()>1 || r.cuts.iter().any(|c| c.offset.mm()!=0. || c.tilt!=0) {
                    info["radial"]["cuts"]=json!(r.cuts.iter().map(|c|json!({"diameter_mm":c.diameter.mm(),"z_mm":c.z.mm(),"offset_mm":c.offset.mm(),"tilt_deg":c.tilt})).collect::<Vec<_>>());
                }
            }
        }
        info["name"] = json!(p.path);
        info["bottom_center_mm"] = json!(p.at);
        info["world_mm"] = json!(p.frame.point(p.at));
        info["parent"] = json!(parent(p.parent));
        info["srgb"] = json!(p.color);
        if let Some(f)=p.finish{
            info["finish"]=json!({"metallic_percent":f.metallic,"roughness_percent":f.roughness,"crease_deg":f.crease});
            if f.planes{info["finish"]["planes"]=json!(true);}
            if let Some(g) = f.gradient {
                let mut v = json!({"axis":(["x","y","z"][g.axis]),"low_srgb":g.low,"high_srgb":g.high});
                if g.stops[0].0 != 0 {
                    v["stops"] = json!(g.stops.iter().take_while(|s| s.0>0).collect::<Vec<_>>());
                }
                if g.wave[0] != 0 { v["wave"] = json!(g.wave); }
                info["finish"]["gradient"] = v;
            }
            if let Some(t)=f.texture{info["finish"]["texture"]=json!({"pattern":format!("{:?}",t.pattern).to_lowercase(),"axes":t.axes,"repeat_mm":t.repeat.mm()});}
            if let Some((kind,value))=f.effect{
                if let crate::design::Effect::BrightGlow(n)=kind {
                    info["finish"]["glow_percent"]=json!(value);
                    info["finish"]["emissive_strength"]=json!(n);
                } else {
                    info["finish"][format!("{kind:?}_percent").to_lowercase()]=json!(value);
                }
            }
        }
        info["volume_mm3"] = json!(p.solid.volume());
        info
    }).collect::<Vec<_>>();
    let mut report = json!({
        "design":s.name(), "collections":collections, "fits":fits,"rows":rows,"parts":parts,"groups":groups,
        "changes":{"added":c.added,"removed":c.removed,"moved":c.moved,
            "reshaped":c.reshaped,"recolored":c.recolored}
    });
    if !s.drafted().is_empty() {
        report["draft"] = json!(s.drafted());
    }
    report
}

/// The report of an unfinished design. `changes` is null when the script as
/// written has no draft to compare with.
pub fn inspect_draft(s: &Scene, changes: Option<&Changes>) -> serde_json::Value {
    let mut report = inspect(s, changes.unwrap_or(&Changes::default()));
    if changes.is_none() {
        report["changes"] = serde_json::Value::Null;
    }
    report
}

// This check never publishes files or advances a revision.
pub fn check(
    scene: &Scene,
    changes: Option<&Changes>,
    expected: BTreeSet<String>,
) -> Result<serde_json::Value> {
    let mut observed = BTreeSet::new();
    if let Some(changes) = changes {
        for (kind, paths) in [
            ("added", &changes.added),
            ("removed", &changes.removed),
            ("moved", &changes.moved),
            ("reshaped", &changes.reshaped),
            ("recolored", &changes.recolored),
            ("reparented", &changes.reparented),
            ("group", &changes.groups),
        ] {
            observed.extend(paths.iter().map(|p| format!("{kind}={p}")));
        }
    } else if !expected.is_empty() {
        return Err("--expect needs --against or --set".into());
    }
    let ok = expected == observed;
    Ok(
        serde_json::json!({"ok":ok,"parts":scene.parts().len(),"changes":observed,
        "missing":expected.difference(&observed).collect::<Vec<_>>(),
        "unexpected":observed.difference(&expected).collect::<Vec<_>>() }),
    )
}
