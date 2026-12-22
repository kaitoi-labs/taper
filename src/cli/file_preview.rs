//! Native shell bridge, linked only into the optional file viewers.
use std::{
    ffi::{c_char, c_void, CString},
    time::{Duration, Instant},
};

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
    model: Option<extern "C" fn(*mut c_void, *const modeling::output::DisplayVertex, usize)>,
) -> bool {
    if data.is_null() || !(1..=262144).contains(&len) {
        return false;
    }
    std::panic::catch_unwind(|| {
        let deadline = Instant::now() + Duration::from_secs(2);
        let cancelled = || Instant::now() >= deadline || stopped(context);
        let bytes = unsafe { std::slice::from_raw_parts(data, len) };
        let Ok(source) = std::str::from_utf8(bytes) else {
            return false;
        };
        let (w, h) = (width as usize, height as usize);
        let pic = if let Some(send) = model {
            let Ok((pic, vertices)) =
                modeling::output::interactive_preview(source, [w, h], cancelled)
            else {
                return false;
            };
            if !vertices.is_empty() {
                send(context, vertices.as_ptr(), vertices.len());
            }
            pic
        } else {
            let Ok(pic) = modeling::output::snapshot(source, [w, h], 0, cancelled) else {
                return false;
            };
            pic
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
    .unwrap_or(false)
}
