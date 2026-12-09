//! The test seam (fix_note.md §6): two exports that show and destroy a candidate window without a TSF host, so the
//! locked reload tests can run in CI. Compiled only with the `test-seam` feature. The release DLL has neither export
//! (A.6; the locked test `a6_release_dll_has_no_test_seam` checks it), and build.rs lists them in the DEF file only
//! when the feature is on.
//!
//! The windows are shown through `CandidateWindow::show`, the path a composition uses, and destroyed by dropping the
//! `CandidateWindow` that owns them, the path deactivation uses.

use std::cell::RefCell;

use rpy_core::{Theme, style};
use rpy_engine::Script;
use windows::Win32::Foundation::{E_INVALIDARG, HWND};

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
}
