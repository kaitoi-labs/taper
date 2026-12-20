//! One input and one result per instance. The host never frees guest memory.
use crate::{
    design::Length,
    mesh::{Layout, Resolution},
    output, revision, Result,
};
use std::cell::RefCell;
thread_local! {
    static INPUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static OUTPUT: RefCell<output::Files> = const { RefCell::new(output::Files::new()) };
}
const KEYS: [&str; 5] = [
    "message",
    "view.glb",
    "solid.step",
    "print.stl",
    "preview.ppm",
];

#[no_mangle]
pub extern "C" fn input(size: u32) -> *mut u8 {
    OUTPUT.with_borrow_mut(|out| out.clear());
    INPUT.with_borrow_mut(|v| {
        v.clear();
        if size == 0 || size > 262144 {
            return std::ptr::null_mut();
        }
        v.resize(size as usize, 0);
        v.as_mut_ptr()
    })
}
fn build(source: &[u8], chord: u32, layout: u32, view: u32) -> Result<output::Files> {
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
        _ => return Err("unknown mesh layout".into()),
    };
    if view > 5 {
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
    let mut files = output::guest(&scene, q, mode, view, step_layout)?;
    files.insert(
        KEYS[0],
        format!("{} parts, {} µm chord target", scene.parts().len(), microns).into_bytes(),
    );
    Ok(files)
}
#[no_mangle]
pub extern "C" fn run(chord_um: u32, layout: u32, view: u32) -> u32 {
    OUTPUT.with_borrow_mut(|out| {
        out.clear();
        match INPUT.with_borrow(|s| build(s, chord_um, layout, view)) {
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
