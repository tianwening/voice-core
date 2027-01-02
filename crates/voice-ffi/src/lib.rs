//! Minimal C ABI for the pure, dependency-light `voice-core` contracts.
//!
//! Intentionally excludes `voice-offline` and network stacks so online-only
//! clients can link this library without pulling in ONNX Runtime or models.

use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

fn into_c_string(value: &str) -> *mut c_char {
    let sanitized = value.replace('\0', "");
    CString::new(sanitized)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

unsafe fn read_utf8(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    CStr::from_ptr(ptr).to_str().ok().map(ToOwned::to_owned)
}

#[no_mangle]
pub extern "C" fn voice_core_version() -> *mut c_char {
    catch_unwind(|| into_c_string(env!("CARGO_PKG_VERSION"))).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "C" fn voice_core_pcm_sample_rate_hz() -> u32 {
    voice_api::PCM_SAMPLE_RATE_HZ
}

#[no_mangle]
pub extern "C" fn voice_core_pcm_channels() -> u8 {
    voice_api::PCM_CHANNELS
}

/// # Safety
/// `text_utf8` must be null or a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn voice_core_clean_transcript(text_utf8: *const c_char) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(text) = read_utf8(text_utf8) else {
            return std::ptr::null_mut();
        };
        into_c_string(&voice_text::clean_transcript(&text))
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Returns `1` for a valid 64-character hexadecimal SHA-256 string, `0`
/// otherwise, and `-1` when `digest_utf8` is null or invalid UTF-8.
///
/// # Safety
/// `digest_utf8` must be null or a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn voice_core_validate_sha256(digest_utf8: *const c_char) -> i32 {
    catch_unwind(AssertUnwindSafe(|| {
        let Some(digest) = read_utf8(digest_utf8) else {
            return -1;
        };
        let valid = digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit());
        i32::from(valid)
    }))
    .unwrap_or(-2)
}

/// # Safety
/// `ptr` must be null or returned by a `voice_core_*` allocating function and freed once.
#[no_mangle]
pub unsafe extern "C" fn voice_core_string_free(ptr: *mut c_char) {
    if !ptr.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            drop(CString::from_raw(ptr));
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposes_version_and_pcm_constants() {
        unsafe {
            let ver = voice_core_version();
            assert!(!ver.is_null());
            assert_eq!(
                CStr::from_ptr(ver).to_str().unwrap(),
                env!("CARGO_PKG_VERSION")
            );
            voice_core_string_free(ver);
            assert_eq!(voice_core_pcm_sample_rate_hz(), 16_000);
            assert_eq!(voice_core_pcm_channels(), 1);
        }
    }

    #[test]
    fn cleans_transcript_and_validates_sha256() {
        unsafe {
            let raw = CString::new("<|zh|>你好  世界").unwrap();
            let cleaned = voice_core_clean_transcript(raw.as_ptr());
            assert!(!cleaned.is_null());
            assert_eq!(CStr::from_ptr(cleaned).to_str().unwrap(), "你好世界");
            voice_core_string_free(cleaned);
            assert!(voice_core_clean_transcript(std::ptr::null()).is_null());

            let valid = CString::new("a".repeat(64)).unwrap();
            let invalid = CString::new("not-a-digest").unwrap();
            assert_eq!(voice_core_validate_sha256(valid.as_ptr()), 1);
            assert_eq!(voice_core_validate_sha256(invalid.as_ptr()), 0);
            assert_eq!(voice_core_validate_sha256(std::ptr::null()), -1);
        }
    }
}
