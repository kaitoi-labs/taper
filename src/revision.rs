//! Session-local revision tokens and stable instance handles. Editing rebuilds from source.
use crate::{
    eval::{evaluate, Scene},
    language::{parse, Overrides},
    Result,
};
use std::{collections::BTreeMap, sync::Arc};

pub(crate) fn resolve(source: &str) -> Result<Scene> {
    parse(source, &Overrides::new())
        .and_then(|design| evaluate(&design))
        .map_err(|e| crate::language::explain(source, e, false))
}

/// A scene to look at while a design is unfinished. A rounding or bend that
/// is too large gives way, and [`Scene::drafted`] lists what was changed.
pub fn draft(source: &str) -> Result<Scene> {
    let slack = std::rc::Rc::default();
    let mut notes = vec![];
    let mut scene = crate::language::parse_draft(source, &slack)
        .and_then(|mut design| crate::draft::evaluate(&mut design, &mut notes))
        .map_err(|e| crate::language::explain(source, e, true))?;
    scene.drafted = slack.notes.take();
    scene.drafted.extend(notes);
    Ok(scene)
}

/// A draft with some fields replaced, and how it differs from the draft of
/// the script as written. No changes are known when that one fails.
pub fn draft_edit(source: &str, settings: &Overrides) -> Result<(Scene, Option<Changes>)> {
    let scene = draft(&crate::language::edited(source, settings)?)?;
    let changes = if settings.is_empty() {
        Some(Changes::default())
    } else {
        draft(source)
            .ok()
            .map(|base| Changes::between(&base, &scene))
    };
    Ok((scene, changes))
}

// The same allocation rule applies to saved projects and in-memory edits.
// A removed path is absent from the next map. Undo restores an earlier
// map but never lowers the highest handle already handed out.
pub(crate) fn assign(
    scene: &Scene,
    previous: &BTreeMap<String, u64>,
    high: &mut u64,
) -> Result<BTreeMap<String, u64>> {
    let mut ids = BTreeMap::new();
    for p in scene.parts() {
        let id = match previous.get(&p.path) {
            Some(&id) => id,
            None => {
                *high = high.checked_add(1).ok_or("identity limit")?;
                *high
            }
        };
        ids.insert(p.path.clone(), id);
    }
    Ok(ids)
}

#[derive(Clone, Debug)]
pub struct Revision {
    number: u64,
    scene: Scene,
    ids: BTreeMap<String, u64>,
    source: String,
}
impl Revision {
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn number(&self) -> u64 {
        self.number
    }
    pub fn scene(&self) -> &Scene {
        &self.scene
    }
    pub fn id(&self, name: &str) -> Option<u64> {
        self.ids.get(name).copied()
    }
}
#[derive(Debug, Default)]
pub struct Changes {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub moved: Vec<String>,
    pub reshaped: Vec<String>,
    pub recolored: Vec<String>,
    pub reparented: Vec<String>,
    pub groups: Vec<String>,
}

impl Changes {
    /// Compare evaluated part paths and named group frames in two designs.
    pub fn between(base: &Scene, scene: &Scene) -> Self {
        let mut old: BTreeMap<_, _> = base.parts().iter().map(|p| (&p.path, p)).collect();
        let mut changes = Changes::default();
        for p in scene.parts() {
            let name = &p.path;
            if let Some(q) = old.remove(name) {
                if p.parent.map(|i| &scene.groups()[i].name)
                    != q.parent.map(|i| &base.groups()[i].name)
                {
                    changes.reparented.push(name.clone());
                }
                if p.at != q.at || p.frame != q.frame {
                    changes.moved.push(name.clone())
                }
                if p.solid != q.solid {
                    changes.reshaped.push(name.clone())
                }
                if p.color != q.color || p.finish != q.finish {
                    changes.recolored.push(name.clone())
                }
            } else {
                changes.added.push(name.clone());
            }
        }
        changes.removed = old.into_keys().cloned().collect();
        let groups = |s: &Scene| {
            s.groups()
                .iter()
                .map(|g| {
                    (
                        g.name.clone(),
                        (g.local, g.parent.map(|i| s.groups()[i].name.clone())),
                    )
                })
                .collect::<BTreeMap<_, _>>()
        };
        let mut previous = groups(base);
        for (name, frame) in groups(scene) {
            if previous.remove(&name) != Some(frame) {
                changes.groups.push(name);
            }
        }
        changes.groups.extend(previous.into_keys());
        changes
    }
}
pub struct Proposal {
    base: Arc<Revision>,
    candidate: Revision,
    high: u64,
    pub changes: Changes,
}
impl Proposal {
    /// The exact source used to resolve this proposal, before committing it.
    pub fn source(&self) -> &str {
        self.candidate.source()
    }
    pub fn scene(&self) -> &Scene {
        &self.candidate.scene
    }
}
pub struct Document {
    history: Vec<Arc<Revision>>,
    high: u64,
}
impl Document {
    pub fn open(source: &str) -> Result<Self> {
        let scene = resolve(source)?;
        let mut high = 0;
        let ids = assign(&scene, &BTreeMap::new(), &mut high)?;
        Ok(Self {
            history: vec![Arc::new(Revision {
                number: 0,
                scene,
                ids,
                source: source.into(),
            })],
            high,
        })
    }
    pub fn current(&self) -> &Revision {
        self.history.last().unwrap()
    }
    pub fn propose(&self, edits: Overrides) -> Result<Proposal> {
        let base = self.current();
        let source = crate::language::edited(&base.source, &edits)?;
        let scene = resolve(&source)?;
        let mut high = self.high;
        let ids = assign(&scene, &base.ids, &mut high)?;
        let changes = Changes::between(&base.scene, &scene);
        let candidate = Revision {
            number: base.number.checked_add(1).ok_or("revision limit")?,
            scene,
            ids,
            source,
        };
        Ok(Proposal {
            base: Arc::clone(self.history.last().unwrap()),
            candidate,
            high,
            changes,
        })
    }
    pub fn commit(&mut self, p: Proposal) -> Result<&Revision> {
        if !Arc::ptr_eq(&p.base, self.history.last().unwrap()) {
            return Err("stale revision, evaluate against current state".into());
        }
        self.high = p.high;
        self.history.push(Arc::new(p.candidate));
        Ok(self.current())
    }
    pub fn undo(&mut self) -> Result<&Revision> {
        if self.history.len() < 2 {
            return Err("no earlier revision".into());
        }
        let number = self
            .current()
            .number
            .checked_add(1)
            .ok_or("revision limit")?;
        self.history.pop();
        // A proposal may still hold the old Arc. Never revive its base.
        Arc::make_mut(self.history.last_mut().unwrap()).number = number;
        Ok(self.current())
    }
}
