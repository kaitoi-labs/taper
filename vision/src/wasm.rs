//! One fresh instance per request. The host copies into guest-owned bounded buffers.
//! Pointers are offsets into the current memory and must never survive memory.grow.
use crate::{run, Output, IMAGE_LIMIT, PLAN_LIMIT};
use std::cell::RefCell;

#[derive(Default)]
struct Call {
    inputs: Vec<Vec<u8>>,
    output: Option<Output>,
}
thread_local! {static JOB:RefCell<Call>=RefCell::default();}

#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn reserve(len: usize) -> *mut u8 {
    JOB.with_borrow_mut(|state| {
        let n = state.inputs.len();
        let limit = if n == 0 { PLAN_LIMIT } else { IMAGE_LIMIT };
        if len == 0 || len > limit || n >= 4 || state.output.is_some() {
            return std::ptr::null_mut();
        }
        let mut data = vec![0; len];
        let ptr = data.as_mut_ptr();
        state.inputs.push(data);
        ptr
    })
}
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn execute() -> u32 {
    JOB.with_borrow_mut(|state| {
        if state.output.is_some() {
            return 2;
        }
        let inputs = std::mem::take(&mut state.inputs);
        let result = inputs
            .split_first()
            .ok_or("empty_request")
            .and_then(|(job, frames)| run(job, frames));
        let status = u32::from(result.is_err());
        state.output = Some(result.unwrap_or_else(|e| {
            Output {
                facts: serde_json::json!({"version":1,"error":e})
                    .to_string()
                    .into_bytes(),
                image: vec![],
            }
        }));
        status
    })
}
fn slice_info(index: u32) -> (*const u8, usize) {
    JOB.with_borrow(|job| {
        let data = match (index, &job.output) {
            (0, Some(res)) => res.facts.as_slice(),
            (1, Some(res)) => res.image.as_slice(),
            _ => &[],
        };
        (data.as_ptr(), data.len())
    })
}
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn result_ptr(index: u32) -> *const u8 {
    slice_info(index).0
}
#[allow(unsafe_code)]
#[no_mangle]
pub extern "C" fn result_len(index: u32) -> usize {
    slice_info(index).1
}
