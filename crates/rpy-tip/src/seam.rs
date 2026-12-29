//! The test seam (fix_note.md §6): two exports that show and destroy a candidate window without a TSF host, so the
//! locked reload tests can run in CI, and one export that reads a published user-layer section through the TIP's own
//! read path (fix note 0005 §6 test 2). Compiled only with the `test-seam` feature. The release DLL has none of them
//! (A.6; the locked test `a6_release_dll_has_no_test_seam` checks it), and build.rs lists them in the DEF file only
//! when the feature is on.
//!
//! The windows are shown through `CandidateWindow::show`, the path a composition uses, and destroyed by dropping the
//! `CandidateWindow` that owns them, the path deactivation uses.

use std::cell::RefCell;

use rpy_core::{Theme, style};
use rpy_engine::Script;
use windows::Win32::Foundation::{E_INVALIDARG, HWND};

use crate::broker_link::read_section;
use crate::data;
use crate::layout::{Item, Model};
use crate::window::CandidateWindow;

/// E_FAIL, returned when a seam export panics (C-68).
const E_FAIL: i32 = 0x8000_4005u32 as i32;

thread_local! {
    /// The windows this thread has shown and not yet destroyed, each with the object that owns it.
    static SHOWN: RefCell<Vec<(isize, CandidateWindow)>> = const { RefCell::new(Vec::new()) };
}

/// The fixed model (fix_note.md §6): two candidates, the first highlighted, no paging arrows.
fn sample_model() -> Model {
    Model {
        items: vec![
            Item {
                label: "1".to_string(),
                text: "你".to_string(),
            },
            Item {
                label: "2".to_string(),
                text: "尼".to_string(),
            },
        ],
        highlighted: 0,
        has_prev: false,
        has_next: false,
    }
}

/// Shows the fixed model with no owner window. Returns the window handle, or 0 when the window could not be created
/// or drawn (E-25). On failure the object is dropped, so nothing is left behind.
fn show() -> isize {
    let mut window = CandidateWindow::new();
    let mut last_good = None;
    let owner = HWND(std::ptr::null_mut());
    let st = style(Theme::Light, Script::Simplified, None, 0);
    if window
        .show(owner, sample_model(), st, None, &mut last_good)
        .is_none()
    {
        return 0;
    }
    let Some(hwnd) = window.window_handle() else {
        return 0;
    };
    let handle = hwnd.0 as isize;
    SHOWN.with(|shown| shown.borrow_mut().push((handle, window)));
    handle
}

/// Destroys a window shown by `show`. Returns 0 (S_OK), or E_INVALIDARG when this thread does not own the handle.
fn destroy(handle: isize) -> i32 {
    // The entry is taken out before the window is destroyed, so no borrow of the list is held during the drop.
    let taken = SHOWN.with(|shown| {
        let mut shown = shown.borrow_mut();
        shown
            .iter()
            .position(|(h, _)| *h == handle)
            .map(|i| shown.remove(i).1)
    });
    match taken {
        Some(window) => {
            drop(window);
            0
        }
        None => E_INVALIDARG.0,
    }
}

/// Test seam (fix_note.md §6): shows a candidate window on the calling thread, with no owner. Returns the window
/// handle, or 0 when the window could not be created or drawn (the E-25 path). The window lives until
/// `RpyTestDestroyCandidateWindow` destroys it.
#[unsafe(no_mangle)]
pub extern "system" fn RpyTestShowCandidateWindow() -> isize {
    std::panic::catch_unwind(show).unwrap_or(0)
}

/// Test seam (fix_note.md §6): destroys a window returned by `RpyTestShowCandidateWindow`, through the same path as
/// deactivation. Returns 0 (S_OK), or a failing HRESULT for an unknown handle.
#[unsafe(no_mangle)]
pub extern "system" fn RpyTestDestroyCandidateWindow(hwnd: isize) -> i32 {
    std::panic::catch_unwind(move || destroy(hwnd)).unwrap_or(E_FAIL)
}

/// The longest section name the read export takes, in UTF-16 units, without its NUL. `read_section` accepts a name of
/// at most 128 bytes, so this bound only stops an unterminated string from being read on.
const MAX_NAME_UNITS: usize = 256;

/// The number of an E-code such as "E-03" (3), as the read export returns it. An unknown code gives E_FAIL.
fn code_number(code: &str) -> i32 {
    code.strip_prefix("E-")
        .and_then(|digits| digits.parse::<i32>().ok())
        .unwrap_or(E_FAIL)
}

/// Reads a user layer section the way `BrokerLink::user_layer` reads a `Response::UserLayer` (fix note 0005 §6 test 2):
/// `read_section`, then `data::user_layer`. Returns the bytes on success, or the E-code number.
fn read_user_layer(name: &str, size: u64) -> Result<Vec<u8>, i32> {
    let bytes = read_section(name, size).map_err(code_number)?;
    data::user_layer(bytes.clone()).map_err(code_number)?;
    Ok(bytes)
}

/// Reads the NUL-terminated UTF-16 string at `name`, at most `MAX_NAME_UNITS` units. None when it is not terminated
/// in that bound or is not valid UTF-16.
fn utf16_name(name: *const u16) -> Option<String> {
    let mut units = Vec::new();
    loop {
        if units.len() == MAX_NAME_UNITS {
            return None;
        }
        // SAFETY: the caller passes a NUL-terminated UTF-16 string (fix note 0005 §6 test 2). The read stops at the
        // first NUL, and never goes beyond `MAX_NAME_UNITS` units.
        let unit = unsafe { *name.add(units.len()) };
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    String::from_utf16(&units).ok()
}

/// The body of `RpyTestReadUserLayer`. Checks the arguments before any read, so an invalid call reads nothing and
/// writes nothing except `*out_len = 0`.
fn read_user_layer_into(
    name: *const u16,
    size: u64,
    out: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> i32 {
    if out_len.is_null() {
        return E_INVALIDARG.0;
    }
    // SAFETY: `out_len` is non-null and, by the pinned contract, points to a `usize` the caller owns.
    unsafe { *out_len = 0 };
    let cap_fits = u64::try_from(out_cap).is_ok_and(|cap| cap >= size);
    if name.is_null() || (out.is_null() && out_cap > 0) || !cap_fits {
        return E_INVALIDARG.0;
    }
    let Some(name) = utf16_name(name) else {
        return E_INVALIDARG.0;
    };
    match read_user_layer(&name, size) {
        Ok(bytes) => {
            // SAFETY: `out` is valid for `out_cap >= size` bytes (checked above), `size == bytes.len()` (read_section
            // returns exactly `size` bytes), and `bytes` is a separate allocation, so the ranges do not overlap.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
                *out_len = bytes.len();
            }
            0
        }
        Err(code) => code,
    }
}

/// Test seam (fix_note.md §6 test 2, D-2 option B): reads the section `name` (NUL-terminated UTF-16) of `size` bytes
/// through `BrokerLink::user_layer`'s read path (`read_section`, then `data::user_layer`), and copies the bytes into
/// `out`. Returns 0 on success with exactly `size` bytes in `out[..size]` and `*out_len == size`. Otherwise returns the
/// number of the E-code (3 for E-03, 5 for E-05, ...) with `*out_len == 0`. E_INVALIDARG for an unusable argument,
/// before any read. E_FAIL when the export panics (C-68).
#[unsafe(no_mangle)]
pub extern "system" fn RpyTestReadUserLayer(
    name: *const u16,
    size: u64,
    out: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> i32 {
    std::panic::catch_unwind(move || read_user_layer_into(name, size, out, out_cap, out_len))
        .unwrap_or(E_FAIL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_model_has_two_candidates_with_the_first_highlighted() {
        let m = sample_model();
        assert_eq!(m.items.len(), 2);
        assert_eq!(m.highlighted, 0);
        assert!(!m.has_prev && !m.has_next);
    }

    #[test]
    fn destroying_an_unknown_handle_fails_with_invalid_argument() {
        assert_eq!(destroy(0), E_INVALIDARG.0);
        assert_eq!(RpyTestDestroyCandidateWindow(0x1234), E_INVALIDARG.0);
    }

    #[test]
    fn a_shown_window_is_destroyed_once_and_the_second_destroy_fails() {
        let _serial = crate::window::CLASS_TESTS
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let handle = RpyTestShowCandidateWindow();
        assert_ne!(handle, 0, "the window is shown on the test thread");
        assert_eq!(RpyTestDestroyCandidateWindow(handle), 0);
        assert_eq!(
            RpyTestDestroyCandidateWindow(handle),
            E_INVALIDARG.0,
            "a handle is destroyed once"
        );
        assert_eq!(
            crate::window::windows_alive(),
            0,
            "no window is left behind"
        );
    }

    #[test]
    fn the_read_export_refuses_a_null_out_len_before_any_read() {
        let name: Vec<u16> = "Local\\rpy-x\0".encode_utf16().collect();
        let mut out = [0u8; 4];
        assert_eq!(
            read_user_layer_into(name.as_ptr(), 4, out.as_mut_ptr(), 4, std::ptr::null_mut()),
            E_INVALIDARG.0
        );
    }

    #[test]
    fn the_read_export_refuses_a_null_name_and_a_buffer_smaller_than_the_size() {
        let mut out = [0u8; 4];
        let mut len = 99usize;
        assert_eq!(
            read_user_layer_into(std::ptr::null(), 4, out.as_mut_ptr(), 4, &mut len),
            E_INVALIDARG.0
        );
        assert_eq!(len, 0, "*out_len is 0 on an invalid call");
        let name: Vec<u16> = "Local\\rpy-x\0".encode_utf16().collect();
        len = 99;
        assert_eq!(
            read_user_layer_into(name.as_ptr(), 8, out.as_mut_ptr(), 4, &mut len),
            E_INVALIDARG.0,
            "out_cap < size is refused"
        );
        assert_eq!(len, 0);
    }

    #[test]
    fn the_read_export_returns_the_e_code_of_a_refused_name() {
        // A name outside `Local\rpy-*` is E-03 from read_section, before any open (fix note 0005 §6 test 2).
        let name: Vec<u16> = "Global\\evil\0".encode_utf16().collect();
        let mut out = [0u8; 16];
        let mut len = 99usize;
        assert_eq!(
            read_user_layer_into(name.as_ptr(), 16, out.as_mut_ptr(), 16, &mut len),
            3,
            "E-03 is returned as 3"
        );
        assert_eq!(len, 0);
    }

    #[test]
    fn an_e_code_is_returned_as_its_number() {
        assert_eq!(code_number("E-03"), 3);
        assert_eq!(code_number("E-05"), 5);
        assert_eq!(code_number("not a code"), E_FAIL);
    }

    #[test]
    fn an_unterminated_name_is_refused_without_reading_past_the_bound() {
        let name = vec![u16::from(b'a'); MAX_NAME_UNITS + 4];
        assert!(utf16_name(name.as_ptr()).is_none());
        let short: Vec<u16> = "Local\\rpy-x\0".encode_utf16().collect();
        assert_eq!(utf16_name(short.as_ptr()).as_deref(), Some("Local\\rpy-x"));
    }
}
