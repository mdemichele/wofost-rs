//! Tiny C interface used by the WebAssembly build: JSON in, JSON out.

use crate::Scenario;

/// Reserve `len` bytes for the caller to write a scenario into.
#[no_mangle]
pub extern "C" fn wofost_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

/// Release a buffer from [`wofost_alloc`] or [`wofost_run`].
///
/// # Safety
/// `ptr` and `len` must come from one of those functions, and be freed once.
#[no_mangle]
pub unsafe extern "C" fn wofost_free(ptr: *mut u8, len: usize) {
    drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
}

/// Run a JSON scenario. Writes the result's length to `out_len` and returns
/// its address. The JSON is `{"ok": ...}` or `{"error": "..."}`.
///
/// # Safety
/// `ptr` must point to `len` readable bytes and `out_len` must be writable.
#[no_mangle]
pub unsafe extern "C" fn wofost_run(ptr: *const u8, len: usize, out_len: *mut usize) -> *mut u8 {
    let result = serde_json::from_slice::<Scenario>(std::slice::from_raw_parts(ptr, len))
        .map_err(|e| e.to_string())
        .and_then(|s| s.run().map_err(|e| e.to_string()));
    let json = match result {
        Ok(out) => serde_json::json!({ "ok": out }),
        Err(e) => serde_json::json!({ "error": e }),
    };
    let bytes = json.to_string().into_bytes().into_boxed_slice();
    *out_len = bytes.len();
    Box::into_raw(bytes) as *mut u8
}
