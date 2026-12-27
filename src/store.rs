//! Immutable revision bundles. HEAD is the only mutable publication point.
//! A digest detects stale or damaged files. This is not a signature.
use crate::{
    eval::Scene,
    language::{edited, Overrides},
    mesh::{Layout, Sampling},
    output::{bundle, publish, Files, DEFAULT_SEGMENTS},
    producer::Producer,
    revision::{assign, resolve},
    step::{delivery, Delivery, Encoding},
    Result,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::Path,
};

fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn read(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}
fn io<T>(v: std::io::Result<T>) -> Result<T> {
    v.map_err(|e| e.to_string())
}
const REPLAY_MISMATCH: &str = "fresh rebuild differs from archived delivery. Retry with the original compiler and build profile";
// The schema describes the container. Version the recipe separately so
// changing file generation does not invalidate historical byte checks.
const GENERATOR: &str = "bundle-v8";
const PREVIOUS: &str = "shared-v2";
const CURRENT: &str = "shared-v3";
fn recipe(meta: &Value) -> Result<(Sampling, Encoding)> {
    match (meta.get("generator"), meta.get("sampling")) {
        (None, None) => Ok((Sampling::Grid, Encoding::Independent)),
        (None, Some(s)) if s == "contour-v1" => Ok((Sampling::Contour, Encoding::Independent)),
        (None, Some(s)) if s == "shared-v1" => Ok((Sampling::Shared, Encoding::Independent)),
        (Some(g), Some(s)) if g == "bundle-v2" && (s == PREVIOUS || s == CURRENT) => {
            Ok((Sampling::Shared, Encoding::Independent))
        }
        (Some(g), Some(s)) if g == "bundle-v3" && s == CURRENT => {
            Ok((Sampling::Shared, Encoding::SharedV3))
        }
        (Some(g), Some(s)) if g == "bundle-v4" && s == CURRENT => {
            Ok((Sampling::Shared, Encoding::SharedV4))
        }
        (Some(g), Some(s)) if g == "bundle-v5" && s == CURRENT => {
            Ok((Sampling::Shared, Encoding::SharedV5))
        }
        (Some(g), Some(s))
            if (g == GENERATOR || g == "bundle-v7" || g == "bundle-v6") && s == CURRENT =>
        {
            Ok((Sampling::Shared, Encoding::Shared))
        }
        _ => Err("unsupported archive generator or sampling version".into()),
    }
}
fn hashes(files: &Files) -> BTreeMap<&'static str, String> {
    files.iter().map(|(k, v)| (*k, hash(v))).collect()
}
// Historical display inputs are restricted to the three known swatches.
// Recreate the full mesh and material bindings before checking every digest.
#[derive(Default)]
struct Recorded {
    identity: Producer,
    images: BTreeMap<crate::design::Pattern, Vec<u8>>,
}
impl Recorded {
    fn recover(&mut self, data: &[u8]) {
        use crate::design::Pattern::*;
        for (i, bytes) in data.windows(8).enumerate() {
            if bytes != b"\x89PNG\r\n\x1a\n" {
                continue;
            }
            for (pattern, size, digest) in [
                (
                    Brush,
                    1344,
                    "259301c2859a5768897694558b73f59e60c1b388ce925883954a0576805aeb13",
                ),
                (
                    Grain,
                    1729,
                    "caf19761fae2fda72f833b7d800682956fb71612f3d5877f13834b2092c0f007",
                ),
                (
                    Weave,
                    151,
                    "b19bdca700b53f1a5e694745921f5778c526a094cc7de3d35a22e076b5bb2b52",
                ),
            ] {
                if let Some(image) = data[i..].get(..size).filter(|b| hash(b) == digest) {
                    self.images.insert(pattern, image.to_vec());
                    break;
                }
            }
        }
    }
}

pub struct Snapshot {
    pub source: String,
    pub head: String,
    pub manifest: Value,
}
impl Snapshot {
    fn read(root: &Path, h: &str) -> Result<(Self, Recorded)> {
        if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("bad revision reference".into());
        }
        let dir = root.join(h);
        let raw = read(&dir.join("manifest.json"))?;
        if hash(&raw) != h {
            return Err("manifest digest mismatch".into());
        }
        let meta: Value = serde_json::from_slice(&raw).map_err(|e| e.to_string())?;
        if meta["schema"] != 1 {
            return Err("unsupported revision schema".into());
        }
        let src = read(&dir.join("source.model"))?;
        if hash(&src) != meta["source"] {
            return Err("changed source".into());
        }
        let source = String::from_utf8(src).map_err(|e| e.to_string())?;
        let files = meta["files"].as_object().ok_or("missing deliveries")?;
        if ["view.glb", "print.stl", "preview.ppm"]
            .iter()
            .any(|name| !files.contains_key(*name))
            || files.contains_key("solid.step") == (meta["cad"] == "unsupported sweep")
        {
            return Err("incomplete archive delivery list".into());
        }
        // Some revisions have no STEP file. Keep the producer separately
        // so a later release can still reproduce the other deliveries.
        let identity = match meta.get("producer") {
            Some(p) => Producer::from_fields(
                p["name"].as_str().unwrap_or_default(),
                p["version"].as_str().unwrap_or_default(),
            )
            .ok_or("invalid archive producer")?,
            None if meta["generator"] == GENERATOR => return Err("missing archive producer".into()),
            None => Producer::legacy(),
        };
        let mut producer = Recorded {
            identity,
            ..Recorded::default()
        };
        for (file, digest) in files {
            if !matches!(
                file.as_str(),
                "view.glb" | "print.stl" | "preview.ppm" | "solid.step"
            ) {
                return Err("unexpected delivery".into());
            }
            let data = read(&dir.join(file))?;
            if hash(&data) != *digest {
                return Err(format!("stale or damaged {file}"));
            }
            if file == "view.glb"
                && meta["generator"] != GENERATOR
                && meta["generator"] != "bundle-v7"
            {
                producer.recover(&data);
            }
            if file == "solid.step" && producer.identity.legacy {
                if let Some(p) = Producer::recorded(&data) {
                    producer.identity = p;
                }
            }
        }
        Ok((
            Self {
                source,
                head: h.into(),
                manifest: meta,
            },
            producer,
        ))
    }
    fn head(root: &Path) -> Result<(Self, Recorded)> {
        let h = io(fs::read_to_string(root.join("HEAD")))?;
        Self::read(root, h.trim())
    }
    fn segments(&self) -> Result<usize> {
        self.manifest["segments"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| "missing resolution".into())
    }
    fn identities(&self) -> Result<BTreeMap<String, u64>> {
        let ids: BTreeMap<String, u64> =
            serde_json::from_value(self.manifest["ids"].clone()).map_err(|e| e.to_string())?;
        let high = self.manifest["high_water"]
            .as_u64()
            .ok_or("missing identity history")?;
        let mut seen = std::collections::BTreeSet::new();
        if ids
            .values()
            .any(|&id| id == 0 || id > high || !seen.insert(id))
        {
            return Err("invalid identity history".into());
        }
        Ok(ids)
    }
    // Replay current geometry first. Only warn if a historical recipe
    // is needed to reproduce every file. Two writers used shared-v1.
    fn replay(&self, producer: &Recorded) -> Result<Option<(Files, Sampling)>> {
        let (mode, encoding) = recipe(&self.manifest)?;
        let scene = resolve(&self.source)?;
        let ids = self.identities()?;
        if ids.len() != scene.parts().len()
            || scene.parts().iter().any(|p| !ids.contains_key(&p.path))
        {
            return Err("archive identities disagree with design".into());
        }
        let n = self.segments()?;
        let attempt = |mode| -> Result<Option<(Files, Sampling)>> {
            let mut files = bundle(&scene, n, mode, Some((encoding, &producer.identity)))?;
            if json!(hashes(&files)) == self.manifest["files"] {
                return Ok(Some((files, mode)));
            }
            if self.manifest["generator"] != GENERATOR && self.manifest["generator"] != "bundle-v7"
            {
                crate::output::historical_views(&scene, n, mode, &producer.images, &mut files)?;
                if json!(hashes(&files)) == self.manifest["files"] {
                    return Ok(Some((files, mode)));
                }
            }
            Ok(None)
        };
        let result = attempt(mode);
        if mode == Sampling::Shared
            && self.manifest["sampling"] != CURRENT
            && !matches!(result, Ok(Some(_)))
        {
            if let Ok(Some(old)) = attempt(Sampling::LegacyFront) {
                return Ok(Some(old));
            }
            if self.manifest["sampling"] == "shared-v1" {
                if let Ok(Some(legacy)) = attempt(Sampling::LegacyOpenings) {
                    return Ok(Some(legacy));
                }
            }
        }
        result
    }
    fn exact(&self, producer: &Recorded) -> Result<(Files, Sampling)> {
        self.replay(producer)?.ok_or_else(|| REPLAY_MISMATCH.into())
    }
    pub fn current(root: &Path, verify: bool) -> Result<Self> {
        let (archive, producer) = Self::head(root)?;
        if verify {
            archive.exact(&producer)?;
        } else {
            recipe(&archive.manifest)?;
        }
        Ok(archive)
    }
    /// Only intact archives receive a report. Reproduction proves byte
    /// equivalence, not that an old triangulation meets a physical brief.
    pub fn audit(root: &Path, strict: bool) -> Result<Value> {
        let (snapshot, producer) = Self::head(root)?;
        let mut status = json!({"integrity":"intact","geometry":"unchecked"});
        status["replay"] = match snapshot.replay(&producer) {
            Ok(Some((_, mode))) => {
                if mode == Sampling::LegacyFront {
                    status["warning"]=json!("legacy drilled walls may contain intersecting triangles. Upgrade and check geometry before use");
                } else if mode == Sampling::LegacyOpenings {
                    status["warning"]=json!("legacy drilled walls may contain reversed triangles. Upgrade and check geometry before use");
                }
                json!("exact")
            }
            Ok(None) if !strict => json!("different"),
            Err(e) if !strict => {
                status["reason"] = json!(e);
                json!("unavailable")
            }
            Err(e) => return Err(e),
            Ok(None) => return Err(REPLAY_MISMATCH.into()),
        };
        Ok(json!({"head":snapshot.head,"manifest":snapshot.manifest,"verification":status}))
    }
}

pub enum Action {
    Init(String),
    Edit(Overrides),
    Undo,
    Upgrade,
}
// Closing our descriptor alone can leave a lock alive if a concurrent
// process launch inherited a duplicate. Unlock on every return path.
struct WriterLock(File);
impl Drop for WriterLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}
pub fn commit(
    root: &Path,
    expected: Option<u64>,
    action: Action,
    segments: Option<usize>,
) -> Result<Snapshot> {
    if matches!(action, Action::Init(_)) {
        io(fs::create_dir_all(root))?
    }
    let lock = io(File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(".lock")))?;
    lock.try_lock().map_err(|err| match err {
        std::fs::TryLockError::WouldBlock => "another writer has this document open".to_string(),
        std::fs::TryLockError::Error(e) => e.to_string(),
    })?;
    let _writer = WriterLock(lock);
    let head = root.join("HEAD");
    let mut high = 0u64;
    if segments.is_some() && matches!(action, Action::Undo | Action::Upgrade) {
        return Err("undo and upgrade preserve resolution".into());
    }
    let mut parent = None;
    let mut old_ids = BTreeMap::new();
    let mut n = segments.unwrap_or(DEFAULT_SEGMENTS);
    let (source, number) = match action {
        Action::Init(src) => {
            if head.try_exists().map_err(|e| e.to_string())? {
                return Err("document already exists".into());
            }
            (src, 0)
        }
        action => {
            let (before, producer) = Snapshot::head(root)?;
            recipe(&before.manifest)?;
            let revision = before.manifest["revision"]
                .as_u64()
                .ok_or("missing revision")?;
            if expected != Some(revision) {
                return Err(format!("stale revision, current base is {revision}"));
            }
            high = before.manifest["high_water"]
                .as_u64()
                .ok_or("missing identity history")?;
            let number = revision.checked_add(1).ok_or("revision limit")?;
            if matches!(action, Action::Undo) {
                let prior = before.manifest["parent"]
                    .as_str()
                    .ok_or("no earlier revision")?;
                let (previous, writer) = Snapshot::read(root, prior)?;
                let (files, _) = previous.exact(&writer)?;
                let mut meta = previous.manifest;
                meta["revision"] = json!(number);
                meta["high_water"] = json!(high);
                return save(root, meta, previous.source, files);
            }
            let old = before.manifest["generator"] != GENERATOR;
            if old {
                let (_, mode) = before.exact(&producer)?;
                if matches!(mode, Sampling::LegacyOpenings | Sampling::LegacyFront)
                    && !matches!(action, Action::Upgrade)
                {
                    return Err(format!(
                        "upgrade this archive before editing with --base {revision}"
                    ));
                }
            }
            let source = match action {
                Action::Upgrade if old => before.source.clone(),
                Action::Upgrade => return Err("already using the current generator".into()),
                Action::Edit(edits) => {
                    if edits.is_empty() && segments.is_none() {
                        return Err("no change requested".into());
                    }
                    edited(&before.source, &edits)?
                }
                _ => unreachable!(),
            };
            old_ids = before.identities()?;
            if segments.is_none() {
                n = before.segments()?;
            }
            parent = Some(before.head);
            (source, number)
        }
    };
    let scene = resolve(&source)?;
    let ids = assign(&scene, &old_ids, &mut high)?;
    let producer = Producer::default();
    let files = bundle(
        &scene,
        n,
        Sampling::Shared,
        Some((Encoding::Shared, &producer)),
    )?;
    let cad = match delivery(&scene) {
        Delivery::Faceted if crate::step::has_grooves(&scene) => "includes faceted grooves",
        Delivery::Faceted => "includes faceted casts",
        Delivery::Analytic => "analytic",
        Delivery::Trimmed => "analytic with fitted trims",
        Delivery::Fitted => "fitted splines",
        Delivery::Unsupported => "unsupported sweep",
    };
    let metadata = json!({"schema":1,"generator":GENERATOR,"sampling":CURRENT,"parent":parent,"revision":number,"ids":ids,"high_water":high,
        "producer":{"name":producer.name,"version":producer.version},
        "source":hash(source.as_bytes()),"files":hashes(&files),"segments":n,"cad":cad,
        "units":{"source":"mm","solid.step":"mm","view.glb":"m","print.stl":"mm","preview.ppm":"pixels"}});
    save(root, metadata, source, files)
}
fn save(root: &Path, metadata: Value, source: String, mut files: Files) -> Result<Snapshot> {
    let manifest = serde_json::to_vec_pretty(&metadata).map_err(|e| e.to_string())?;
    let key = hash(&manifest);
    files.insert("manifest.json", manifest);
    files.insert("source.model", source.as_bytes().to_vec());
    let dest = root.join(&key);
    if !dest.exists() {
        write_set(&dest, files, Flush::Sync)?;
    }
    let (saved, _) = Snapshot::read(root, &key)?;
    publish(&root.join("HEAD"), format!("{key}\n").as_bytes())?;
    Ok(saved)
}

/// Publish STEP, GLB and STL together in a new directory. A failed
/// conversion leaves the target absent and never replaces an old set.
pub fn deliver(scene: &Scene, dest: &Path, segments: usize) -> Result<()> {
    deliver_with_layout(scene, dest, segments, Layout::default())
}
pub fn deliver_with_layout<'a>(
    scene: impl Into<crate::output::Target<'a>>,
    dest: &Path,
    segments: impl Into<crate::mesh::Resolution>,
    layout: Layout,
) -> Result<()> {
    deliver_with_flush(scene, dest, segments, layout, Flush::Sync)
}
pub use crate::output::Flush;

pub fn deliver_with_flush<'a>(
    scene: impl Into<crate::output::Target<'a>>,
    dest: &Path,
    segments: impl Into<crate::mesh::Resolution>,
    layout: Layout,
    flush: Flush,
) -> Result<()> {
    deliver_with_options(
        scene,
        dest,
        segments,
        layout,
        flush,
        crate::step::StepLayout::Auto,
    )
}

pub fn deliver_with_options<'a>(
    scene: impl Into<crate::output::Target<'a>>,
    dest: &Path,
    segments: impl Into<crate::mesh::Resolution>,
    layout: Layout,
    flush: Flush,
    step_layout: crate::step::StepLayout,
) -> Result<()> {
    if io(dest.try_exists())? {
        return Err("choose a new delivery directory".into());
    }
    layout.check(false)?;
    write_set(
        dest,
        crate::output::assemble(
            scene.into(),
            segments.into(),
            layout.sampling(),
            None,
            None,
            step_layout,
        )?,
        flush,
    )
}

fn verify_bytes(name: &str, path: &Path, bytes: &[u8]) -> Result<()> {
    if read(path)? != bytes {
        return Err(format!("short write of {name}"));
    }
    Ok(())
}

fn write_set(dest: &Path, files: Files, flush: Flush) -> Result<()> {
    let name = dest
        .file_name()
        .ok_or("missing delivery name")?
        .to_string_lossy();
    let stage = dest.with_file_name(format!(".stage-{}-{name}", std::process::id()));
    io(fs::create_dir(&stage))?;
    let result = (|| -> Result<()> {
        // Submit every write before the syncs so the filesystem can flush
        // them together. The fixed format set bounds the number of workers.
        let mut pending = Vec::with_capacity(files.len());
        for (name, bytes) in files {
            let path = stage.join(name);
            let mut file = io(File::create_new(&path))?;
            io(file.write_all(&bytes))?;
            pending.push((name, path, file, bytes));
        }
        if flush == Flush::Buffered {
            for (name, path, _, bytes) in &pending {
                verify_bytes(name, path, bytes)?;
            }
        } else {
            std::thread::scope(|scope| -> Result<()> {
                let mut workers = Vec::new();
                for (name, path, file, bytes) in &pending {
                    let verify = move || -> Result<()> {
                        io(file.sync_all())?;
                        verify_bytes(name, path, bytes)
                    };
                    match std::thread::Builder::new().spawn_scoped(scope, verify) {
                        Ok(worker) => workers.push(worker),
                        Err(_) => verify()?,
                    }
                }
                for worker in workers {
                    worker.join().map_err(|_| "delivery worker failed")??;
                }
                Ok(())
            })?;
        }
        drop(pending);
        io(fs::rename(&stage, dest))
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(stage);
    }
    result
}
