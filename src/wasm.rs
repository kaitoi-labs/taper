//! One input and one result per instance. The host never frees guest memory.
use crate::{
    design::Length,
    mesh::{Layout, Resolution},
    output, revision, Result,
};
use std::cell::RefCell;
thread_local! {
    static MESHES:RefCell<output::MeshCache>=RefCell::new(output::MeshCache::default());
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<output::Files> = const { RefCell::new(output::Files::new()) };
}
const KEYS: [&str; 13] = [
    "message",
    "view.glb",
    "solid.step",
    "print.stl",
    "preview.ppm",
    "scene.json",
    "mesh.bin",
    output::VIEWS[0],
    output::VIEWS[1],
    output::VIEWS[2],
    output::VIEWS[3],
    output::VIEWS[4],
    output::VIEWS[5],
];

#[no_mangle]
pub extern "C" fn input(size: u32) -> *mut u8 {
    reserve(size, crate::language::MAX_SOURCE_BYTES as u32)
}
// Allow for two scripts, checks and overrides without changing the build ABI.
#[no_mangle]
pub extern "C" fn request(size: u32) -> *mut u8 {
    reserve(size, 3 * crate::language::MAX_SOURCE_BYTES as u32)
}
fn reserve(size: u32, limit: u32) -> *mut u8 {
    OUTPUT.with_borrow_mut(|out| out.clear());
    INPUT.with_borrow_mut(|v| {
        v.clear();
        if size == 0 || size > limit {
            return std::ptr::null_mut();
        }
        v.resize(size as usize, 0);
        v.as_mut_ptr()
    })
}
enum Output {
    Delivery(u32),
    Display,
    Streams,
}
fn build(
    source: &[u8],
    chord: u32,
    layout: u32,
    output: Output,
    atlas: Option<u32>,
    cache: Option<&mut output::MeshCache>,
) -> Result<output::Files> {
    if source.len() > crate::language::MAX_SOURCE_BYTES {
        return Err("source exceeds 1 MiB".into());
    }
    // The low byte retains the mesh ABI. Zero high bits select Auto.
    let step_layout = match layout >> 8 {
        0 => output::StepLayout::Auto,
        1 => output::StepLayout::Separate,
        2 => output::StepLayout::Grouped,
        _ => return Err("unknown STEP layout".into()),
    };
    let mode = match layout & 255 {
        0 => Layout::Compact,
        1 => Layout::Shared,
        2 => Layout::Rings,
        3 => Layout::Assembly,
        4 => Layout::Lightweight,
        _ => return Err("unknown mesh layout".into()),
    };
    if matches!(output, Output::Delivery(v) if v > 5) {
        return Err("unknown preview direction".into());
    }
    let scene = revision::resolve(std::str::from_utf8(source).map_err(|_| "expected UTF-8")?)?;
    let (q, microns) = if chord == u32::MAX {
        (
            Resolution::automatic(&scene)?,
            Resolution::display_target(&scene).nm() / 1000,
        )
    } else {
        let um = i64::from(chord);
        (
            Resolution::by_chord(&scene, Length::nanometres(um * 1000)?)?,
            um,
        )
    };
    let mut target = output::Target::from(&scene);
    if let Some(c) = cache {
        target = target.with_cache(c);
    }
    if let Some(side) = atlas {
        target = target.with_atlas(side as usize)?
    }
    let mut files = match output {
        Output::Delivery(camera) => output::guest(target, q, mode, camera, step_layout)?,
        Output::Streams => {
            let (json, bin) = output::streams(target, q, mode)?;
            output::Files::from([(KEYS[5], json), (KEYS[6], bin)])
        }
        Output::Display => {
            let glb = output::encode_mesh(target, output::MeshFile::Glb, q, mode)?;
            output::Files::from([(KEYS[1], glb)])
        }
    };
    files.insert(
        KEYS[0],
        format!("{} parts, {} µm chord target", scene.parts().len(), microns).into_bytes(),
    );
    Ok(files)
}
#[no_mangle]
pub extern "C" fn run(chord_um: u32, layout: u32, view: u32) -> u32 {
    execute(|s| build(s, chord_um, layout, Output::Delivery(view), None, None))
}

#[no_mangle]
pub extern "C" fn run_atlas(chord_um: u32, layout: u32, view: u32, size: u32) -> u32 {
    execute(|s| {
        build(
            s,
            chord_um,
            layout,
            Output::Delivery(view),
            Some(size),
            None,
        )
    })
}

/// One instance per editing session. Zero disables UV packing.
#[no_mangle]
pub extern "C" fn run_cached(chord_um: u32, layout: u32, view: u32, size: u32) -> u32 {
    execute(|s| {
        MESHES.with_borrow_mut(|cache| {
            build(
                s,
                chord_um,
                layout,
                Output::Delivery(view),
                (size != 0).then_some(size),
                Some(cache),
            )
        })
    })
}

/// Only the display mesh. Isolated calls discard the instance after reading it.
#[no_mangle]
pub extern "C" fn display(chord_um: u32, layout: u32, size: u32, direct: u32) -> u32 {
    execute(|s| {
        MESHES.with_borrow_mut(|cache| {
            build(
                s,
                chord_um,
                layout,
                if direct == 0 {
                    Output::Display
                } else {
                    Output::Streams
                },
                (size != 0).then_some(size),
                Some(cache),
            )
        })
    })
}

#[no_mangle]
pub extern "C" fn views(mask: u32) -> u32 {
    execute(|raw| {
        let source = std::str::from_utf8(raw).map_err(|_| "expected UTF-8")?;
        // The ninth bit asks for a draft. Its message lists what gave way.
        if mask & 256 == 0 {
            return output::views(source, mask);
        }
        let (mut files, notes) = output::draft_views(source, mask ^ 256, &Default::default())?;
        files.insert(KEYS[0], serde_json::json!(notes).to_string().into_bytes());
        Ok(files)
    })
}

/// A preview never invokes any of the manufacturing or interchange writers.
#[no_mangle]
pub extern "C" fn preview(width: u32, height: u32, view: u32) -> u32 {
    execute(|raw| {
        let source = std::str::from_utf8(raw).map_err(|_| "expected UTF-8")?;
        let image = output::snapshot(source, [width as usize, height as usize], view, || false)?;
        let info =
            serde_json::json!({"design":image.design,"parts":image.parts,"sizeMm":image.size_mm});
        Ok(output::Files::from([
            (KEYS[0], info.to_string().into_bytes()),
            (KEYS[4], image.ppm),
        ]))
    })
}

#[no_mangle]
pub extern "C" fn analyze(mode: u32) -> u32 {
    execute(|raw| {
        use crate::{
            language, report,
            revision::{Changes, Document},
        };
        // The host sends NUL-separated fields. A missing optional field
        // is represented by an empty field. Inputs never contain file paths.
        let mut args = std::str::from_utf8(raw)
            .map_err(|_| "expected UTF-8")?
            .split('\0');
        let source = args.next().ok_or("missing source")?;
        let against = args.next().ok_or("missing baseline field")?;
        let rules = args.next().ok_or("missing checks field")?;
        if source.len().max(against.len()) > language::MAX_SOURCE_BYTES {
            return Err("source exceeds 1 MiB".into());
        }
        if raw.len() - source.len() - against.len() > 1 << 20 {
            return Err("checks and options exceed 1 MiB".into());
        }
        let mut settings = language::Overrides::new();
        let mut expected = std::collections::BTreeSet::new();
        while let Some(flag) = args.next() {
            let value = args.next().ok_or("missing option value")?;
            let (key, v) = value.split_once('=').ok_or("expected name=value")?;
            match flag {
                "--set"
                    if !v.contains(['\n', '\r'])
                        && !v.contains("//")
                        && settings.insert(key.into(), v.into()).is_none() =>
                {
                    ()
                }
                "--expect"
                    if mode == 0
                        && !key.is_empty()
                        && !v.is_empty()
                        && expected.insert(value.into()) =>
                {
                    ()
                }
                _ => return Err(format!("invalid or duplicate {flag} {key}")),
            }
        }
        if mode == 3 && against.is_empty() && rules.is_empty() && settings.is_empty() {
            let values = report::params(source)?;
            return Ok(output::Files::from([(
                KEYS[0],
                values.to_string().into_bytes(),
            )]));
        }
        // Use the native statement editor for parameter changes in a live viewer.
        // The subsequent display call resolves the edited source exactly once.
        if mode == 2 && against.is_empty() && rules.is_empty() {
            let edited = language::edited(source, &settings)?;
            if edited.len() > language::MAX_SOURCE_BYTES {
                return Err("edited source exceeds 1 MiB".into());
            }
            return Ok(output::Files::from([(
                KEYS[0],
                serde_json::json!(edited).to_string().into_bytes(),
            )]));
        }
        if mode == 5 && against.is_empty() && rules.is_empty() {
            let (scene, changes) = revision::draft_edit(source, &settings)?;
            let value = report::inspect_draft(&scene, changes.as_ref());
            return Ok(output::Files::from([(
                KEYS[0],
                value.to_string().into_bytes(),
            )]));
        }
        let doc = Document::open(source)?;
        let proposal = (!settings.is_empty())
            .then(|| doc.propose(settings))
            .transpose()?;
        let scene = proposal
            .as_ref()
            .map_or_else(|| doc.current().scene(), |p| p.scene());
        let changes = proposal.as_ref().map(|p| &p.changes);
        let value = match mode {
            0 => {
                if !rules.is_empty() {
                    crate::eval::verify_checks(scene, &language::checks(rules)?)?;
                }
                let diff = (!against.is_empty())
                    .then(|| Document::open(against))
                    .transpose()?
                    .map(|base| Changes::between(base.current().scene(), scene));
                report::check(scene, diff.as_ref().or(changes), expected)?
            }
            1 if against.is_empty() && rules.is_empty() => {
                report::inspect(scene, changes.unwrap_or(&Changes::default()))
            }
            4 if against.is_empty() && rules.is_empty() => {
                serde_json::Value::String(language::seat_checks(scene)?)
            }
            _ => return Err("invalid report options".into()),
        };
        let mut out = output::Files::new();
        out.insert(KEYS[0], value.to_string().into_bytes());
        Ok(out)
    })
}
fn execute(f: impl FnOnce(&[u8]) -> Result<output::Files>) -> u32 {
    OUTPUT.with_borrow_mut(|out| {
        out.clear();
        match INPUT.with_borrow(|s| f(s)) {
            Ok(f) => {
                *out = f;
                0
            }
            Err(e) => {
                out.insert(KEYS[0], e.into_bytes());
                1
            }
        }
    })
}
fn get<T: Default>(id: u32, f: impl FnOnce(&Vec<u8>) -> T) -> T {
    OUTPUT.with_borrow(|out| {
        KEYS.get(id as usize)
            .and_then(|&k| out.get(k))
            .map(f)
            .unwrap_or_default()
    })
}
#[no_mangle]
pub extern "C" fn result_ptr(id: u32) -> *const u8 {
    get(id, Vec::as_ptr)
}
#[no_mangle]
pub extern "C" fn result_len(id: u32) -> usize {
    get(id, Vec::len)
}
