# coder_feedback.md — Auditor, Standard Fix Path (candidate window after a DLL reload)

- **Date:** 2026-12-09
- **Fix baseline:** `913ad5b`; **checkpoint:** `c173e4f`; Coder iteration 10
- **Verdict:** REJECTED to the Coder (Standard Phase 2). One blocking finding. Everything else passed (see the end of this file).

## Blocking

### 1. The release DLL exports `DllMain`: five exports, and A.6 pins four

- **Where:** `crates/rpy-tip/src/lib.rs:149-167` (`#[unsafe(no_mangle)] pub extern "system" fn DllMain`).
- **Evidence:** the export table of the release `target/release/rpy_tip.dll` (built with `cargo build --release --workspace --locked` from the current tree) is:
  `DllCanUnloadNow, DllGetClassObject, DllMain, DllRegisterServer, DllUnregisterServer`.
  The seam DLL (`target/seam/release/rpy_tip.dll`) has the same five names plus the two seam exports.
- **Rule failed:**
  - design.md A.6 (line 577) and B (line 752): the DLL exports exactly `DllGetClassObject`, `DllCanUnloadNow`, `DllRegisterServer`, `DllUnregisterServer`;
  - fix_note.md §4, last paragraph: "No new export ships in the release DLL (A.6 stays at exactly four exports)";
  - Fix path scope rule: the diff must change no public interface.
- **Why the tests did not catch it:** the locked test `a6_release_dll_has_no_test_seam` checks only that the two seam names are absent. The DEF file in `build.rs` does not limit the export table: rustc also exports every `#[no_mangle]` item of a cdylib.
- **Fix scope:** keep the §4 item 2 outcome (no window class of the DLL survives an unload; locked test `c71_c68_candidate_window_after_dll_reload` asserts the class is gone right after `FreeLibrary`), but the release DLL must export exactly the four A.6 names, and the seam DLL exactly those four plus `RpyTestShowCandidateWindow` and `RpyTestDestroyCandidateWindow`. How you get there is your choice. Whatever mechanism you use, the CRT must still call the entry point on `DLL_PROCESS_DETACH`. Check this with the locked test and not by assumption. Stay inside `crates/rpy-tip`. Add no dependency. Do not edit `design.md` or anything under `tests/`.
- **Verify before handoff:** list the export table of both DLLs (for example `dumpbin /exports`, or a PE export-table read) and record the output in your Coder Notes. Then repeat the full regression list below.

## Not blocking (advisory; act on them only if they fit the scope above)

- **UIA teardown** (`window.rs` `CandidateWindow::drop`, about line 741): the root provider is disconnected with `UiaDisconnectProvider` before `DestroyWindow`, which meets §4 item 3. Microsoft's guidance for a window that hosts a provider is also to call `UiaReturnRawElementProvider(hwnd, 0, 0, None)` when the window is destroyed (WM_DESTROY), so UIA drops every provider it holds for that HWND. This is optional. The item providers are counted by `Alive`, so they keep the DLL loaded, which is safe.
- **Pre-existing, out of scope (§3.3):** if `DestroyWindow` fails because the drop runs on a foreign thread, the window survives with `GWLP_USERDATA` pointing at the freed `Shared` box. `windows_alive()` now keeps the DLL loaded in that case, but the dangling user-data pointer remains. Do not fix it in this round. It is recorded for a later fix note.

## Passed in this audit (no action)

- Acceptance lock: `git diff --stat 913ad5b -- tests/` and `git status --porcelain -- tests/` are empty.
- Boundary: HEAD = `c173e4f`, no stash, no reflog entry after the checkpoint, diff only in `crates/rpy-tip/**` and `task.md`, `Cargo.lock`, `design.md` and `.github/` unchanged, no `.env*` or credential file.
- `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo clippy -p rpy-tip --features test-seam --all-targets --locked -- -D warnings`: all clean.
- Unit tests: 264 passed (workspace); `rpy-tip` with `test-seam`: 71 passed.
- Acceptance: debug 309 passed; release (CI form) 310 passed, 3 ignored; `tip_unload -- --ignored` with `RPY_SEAM_DLL`: 25/25 passed.
- Unterminated wide strings: no other `PCWSTR` in `rpy-tip` is built from an unterminated buffer. The remaining `encode_utf16().collect()` uses go to length-counted slice APIs (`SetText`, `RegisterProfile`, `PreserveKey`, `CreateTextLayout`).
