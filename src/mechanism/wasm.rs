//! One bounded request per instance. No imports, host pointers or filesystem.
use super::Request;
use crate::Result;
use std::cell::RefCell;

thread_local! {
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[no_mangle]
pub extern "C" fn request(size: u32) -> *mut u8 {
    BUFFER.with_borrow_mut(|v| {
        v.clear();
        if !(1..=1_048_576).contains(&size) {
            return std::ptr::null_mut();
        }
        v.resize(size as usize, 0);
        v.as_mut_ptr()
    })
}

// Preserve the original JSON (including duplicate keys) for the shared parser.
// A missing third field differs from an explicitly supplied empty companion.
fn run(bytes: &[u8], chord: u32, mjcf: u32) -> Result<(String, u8)> {
    let text = std::str::from_utf8(bytes).map_err(|_| "expected UTF-8")?;
    let mut fields = text.split('\0');
    let source = fields.next().unwrap_or_default();
    let output = match (mjcf, fields.next()) {
        (0, Some("")) => Request::Inspect,
        (1, Some("")) => Request::Mjcf,
        (0, Some(pose)) => Request::Pose(pose),
        _ => return Err("invalid mechanism request".into()),
    };
    let companion = fields.next();
    if fields.next().is_some() {
        return Err("unexpected request field".into());
    }
    output.run(source, companion, chord.into())
}

#[no_mangle]
pub extern "C" fn mechanism(chord: u32, mjcf: u32) -> u32 {
    BUFFER.with_borrow_mut(|buffer| {
        let (text, status) = run(buffer, chord, mjcf).unwrap_or_else(|message| (message, 1));
        *buffer = text.into_bytes();
        status.into()
    })
}

#[no_mangle]
pub extern "C" fn result_ptr() -> *const u8 {
    BUFFER.with_borrow(|v| v.as_ptr())
}

#[no_mangle]
pub extern "C" fn result_len() -> u32 {
    BUFFER.with_borrow(|v| v.len() as u32)
}
