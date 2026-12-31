//! Remove an interior point only when the surrounding polygon can be
//! retriangulated from a neighbor. Never move the wall or a retained point.
use super::*;

#[derive(Default, Clone)]
struct Site {
    faces: [u32; 6],
    count: usize,
    used: bool,
}

pub(super) fn reduce(m: &mut Mesh, rim: usize, up: bool) {
    let mut sites = vec![Site::default(); m.vertices.len() - rim];
    for (i, t) in m.faces.iter().enumerate() {
        for &v in t {
            if v as usize >= rim {
                let site = &mut sites[v as usize - rim];
                if let Some(index) = site.faces.get_mut(site.count) {
                    *index = i as u32;
                }
                site.count += 1;
            }
        }
    }
    // Start with the most recent insertions. Skip adjacent sites so each
    // edited neighborhood still has its original list of incident faces.
    for i in (0..sites.len()).rev() {
        let site = &sites[i];
        if site.used || !(3..=site.faces.len()).contains(&site.count) {
            continue;
        }
        let from = (rim + i) as u32;
        let faces = site.faces;
        let fan = &faces[..site.count];
        let mut best = 15f64.to_radians().sin().powi(2);
        let mut target = None;
        for &index in fan {
            let t = m.faces[index as usize];
            let to = t[if t[0] == from {
                1
            } else if t[1] == from {
                2
            } else {
                0
            }];
            let Some(j) = (to as usize).checked_sub(rim) else {
                continue;
            };
            // Two shared faces disappear. Don't create an eight-edge fan.
            if sites[j].count + fan.len() > 7 + 4 {
                continue;
            }
            let mut score = 1f64;
            for &f in fan {
                let tri = m.faces[f as usize];
                if tri.contains(&to) {
                    continue;
                }
                let trial = tri.map(|k| if k == from { to } else { k });
                let [a, b, c] = trial.map(|v| m.vertices[v as usize]);
                let (area, sides) = assembly::angle_terms(&m.vertices, trial);
                if (cross(sub(b, a), sub(c, a))[2] > 0.) != up || area <= best * sides {
                    score = 0.;
                    break;
                }
                score = score.min(area / sides);
            }
            if score > best {
                best = score;
                target = Some(to);
            }
        }
        if let Some(to) = target {
            sites[to as usize - rim].count += fan.len() - 2;
            for &f in fan {
                let tri = &mut m.faces[f as usize];
                let gone = tri.contains(&to);
                for &v in tri.iter() {
                    if let Some(j) = (v as usize).checked_sub(rim) {
                        sites[j].used = true;
                        sites[j].count -= usize::from(gone);
                    }
                }
                *tri = if gone {
                    [0; 3]
                } else {
                    tri.map(|k| if k == from { to } else { k })
                };
            }
        }
    }
    m.faces.retain(|t| t[0] != t[1]);
}
