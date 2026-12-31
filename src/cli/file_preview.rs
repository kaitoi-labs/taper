//! Native shell bridge, linked only into the optional file viewers.
use std::{
    ffi::{c_char, c_void, CString},
    time::{Duration, Instant},
};

use modeling::output::{self, DisplayVertex};

type Triangles = extern "C" fn(*mut c_void, *const DisplayVertex, usize);
type Indexed = extern "C" fn(*mut c_void, *const DisplayVertex, usize, *const u32, usize);
type Maps = extern "C" fn(*mut c_void, *const f32, usize, *const u8, usize, usize);
type Problem = extern "C" fn(*mut c_void, *const c_char);
enum Model {
    Flat(Triangles),
    Indexed(Indexed, Option<Maps>),
}

/// # Safety
/// The host supplies a readable byte slice and synchronous callbacks as
/// specified in the companion header. No pointers survive the call.
#[no_mangle]
pub unsafe extern "C" fn script_preview(
    data: *const u8,
    len: usize,
    width: u32,
    height: u32,
    context: *mut c_void,
    stopped: extern "C" fn(*mut c_void) -> bool,
    frame: extern "C" fn(*mut c_void, *const u8, *const c_char, *const c_char),
    model: Option<Triangles>,
) -> bool {
    unsafe {
        render(
            (data, len),
            [width, height],
            context,
            stopped,
            frame,
            model.map(Model::Flat),
            None,
        )
    }
}

/// # Safety
/// The host supplies a readable byte slice and synchronous callbacks as
/// specified in the companion header. No pointers survive the call.
#[no_mangle]
pub unsafe extern "C" fn script_preview_indexed(
    data: *const u8,
    len: usize,
    width: u32,
    height: u32,
    context: *mut c_void,
    stopped: extern "C" fn(*mut c_void) -> bool,
    frame: extern "C" fn(*mut c_void, *const u8, *const c_char, *const c_char),
    model: Option<Indexed>,
) -> bool {
    unsafe {
        render(
            (data, len),
            [width, height],
            context,
            stopped,
            frame,
            model.map(|send| Model::Indexed(send, None)),
            None,
        )
    }
}

/// Like the indexed API, with optional parallel UV coordinates and RGBA tiles.
/// # Safety
/// All buffers are borrowed for the synchronous callbacks only.
#[no_mangle]
pub unsafe extern "C" fn script_preview_mapped(
    data: *const u8,
    len: usize,
    width: u32,
    height: u32,
    context: *mut c_void,
    stopped: extern "C" fn(*mut c_void) -> bool,
    frame: extern "C" fn(*mut c_void, *const u8, *const c_char, *const c_char),
    model: Option<Indexed>,
    maps: Option<Maps>,
) -> bool {
    unsafe {
        script_preview_report(
            data, len, width, height, context, stopped, frame, model, maps, None,
        )
    }
}

/// Bounded source size in bytes, including comments.
#[no_mangle]
pub extern "C" fn script_preview_limit() -> usize {
    modeling::language::MAX_SOURCE_BYTES
}

/// Like the mapped API, with an optional source-only explanation.
/// # Safety
/// As for script_preview_mapped. Copy the message during the callback.
#[no_mangle]
pub unsafe extern "C" fn script_preview_report(
    data: *const u8,
    len: usize,
    width: u32,
    height: u32,
    context: *mut c_void,
    stopped: extern "C" fn(*mut c_void) -> bool,
    frame: extern "C" fn(*mut c_void, *const u8, *const c_char, *const c_char),
    model: Option<Indexed>,
    maps: Option<Maps>,
    problem: Option<Problem>,
) -> bool {
    unsafe {
        render(
            (data, len),
            [width, height],
            context,
            stopped,
            frame,
            model.map(|send| Model::Indexed(send, maps)),
            problem,
        )
    }
}

unsafe fn render(
    (data, len): (*const u8, usize),
    [width, height]: [u32; 2],
    context: *mut c_void,
    stopped: extern "C" fn(*mut c_void) -> bool,
    frame: extern "C" fn(*mut c_void, *const u8, *const c_char, *const c_char),
    model: Option<Model>,
    problem: Option<Problem>,
) -> bool {
    let fail = |message: &str| {
        if let Some(send) = problem {
            // Only a short first line, never the entire input or a backtrace.
            let line = message.lines().next().unwrap_or("").trim();
            let text: String = line.chars().take(100).filter(|c| !c.is_control()).collect();
            if !text.is_empty() {
                if let Ok(reason) = CString::new(text) {
                    send(context, reason.as_ptr());
                }
            }
        }
        false
    };
    if len == 0 {
        return fail("Empty script");
    }
    if data.is_null() || len > script_preview_limit() {
        return fail("Over 1 MiB · source truncated");
    }
    std::panic::catch_unwind(|| {
        let deadline = Instant::now() + Duration::from_secs(2);
        let cancelled = || Instant::now() >= deadline || stopped(context);
        let bytes = unsafe { std::slice::from_raw_parts(data, len) };
        let Ok(source) = std::str::from_utf8(bytes) else {
            return fail("Expected UTF-8 text");
        };
        let (w, h) = (width as usize, height as usize);
        let pic = match model {
            Some(Model::Flat(send)) => {
                output::interactive_preview(source, [w, h], cancelled).map(|(pic, v)| {
                    if !v.is_empty() {
                        send(context, v.as_ptr(), v.len());
                    }
                    pic
                })
            }
            Some(Model::Indexed(send, maps)) => output::orbit_preview(source, [w, h], cancelled)
                .map(|(pic, mesh)| {
                    if !mesh.vertices.is_empty() {
                        if let Some(send_maps) = maps.filter(|_| !mesh.tiles.is_empty()) {
                            let side = output::PREVIEW_SIDE;
                            send_maps(
                                context,
                                mesh.uv.as_ptr().cast(),
                                mesh.uv.len(),
                                mesh.tiles.as_ptr().cast(),
                                side,
                                mesh.tiles.len() / (side * side),
                            );
                        }
                        let (indices, count) = mesh
                            .indices
                            .as_ref()
                            .map_or((std::ptr::null(), 0), |ids| (ids.as_ptr(), ids.len()));
                        send(
                            context,
                            mesh.vertices.as_ptr(),
                            mesh.vertices.len(),
                            indices,
                            count,
                        );
                    }
                    pic
                }),
            None => output::snapshot(source, [w, h], 0, cancelled),
        };
        let pic = match pic {
            Ok(pic) => pic,
            Err(_) if Instant::now() >= deadline => return fail("Preview exceeded two seconds"),
            Err(reason) => return fail(&reason),
        };
        let [x, y, z] = pic.size_mm.map(|v| {
            format!("{:.2}", v)
                .trim_end_matches('0')
                .trim_end_matches('.')
                .to_owned()
        });
        let label = if pic.parts == 1 { "part" } else { "parts" };
        let name = CString::new(pic.design).unwrap();
        let info =
            CString::new(format!("{} {label}   ·   ≈ {x} × {y} × {z} mm", pic.parts)).unwrap();
        frame(
            context,
            pic.ppm[pic.ppm.len() - w * h * 3..].as_ptr(),
            name.as_ptr(),
            info.as_ptr(),
        );
        true
    })
    .unwrap_or_else(|_| fail("Preview failed"))
}
