# fix_note.md — Candidate window never appears after the TIP DLL is reloaded in a running process

> **Tier / path:** Standard SDLC — Fix Path, step 1 (Architect)
> **Feature branch / worktree:** `feature/m1-pinyin-ime` — `E:\Project\RustPinyin\.claude\worktrees\m1-pinyin-ime`
> **Design:** `design.md` revision 4 (approved). This fix does not edit it.
> **Found in:** the MSI built at `38b3423`, installed by the user on Windows 11 build 26300 (several uninstall/install cycles on 2026-12-08; last reinstall 18:16)
> **Date:** 2026-12-08
> **Status:** APPROVED as a Fix path change by the user on 2026-12-08 ("Approve fix note"), including the feature-gated test seam and the COM-object counting in §4 item 3 (§9 decisions)
> **Earlier fix notes:** `fix_notes/0001-c85-install-acl.md` (C-85 install-folder ACL; approved and done)

---

## 1. The defect

Inline composition works, but **the candidate window never appears**, in any app the orchestrator tried (Notepad, Edge, File Explorer). The user cannot see the list, so in practice can only take candidate 1 (Space).

What works:
- Typing `nihao` in Notepad shows the underlined inline text, and Space commits `你好` (C-61).

What fails, and the evidence (collected live by the orchestrator):
- During composition in Notepad (pid 24428), `EnumWindows` found **no** window of class `RustPinyin.CandidateWindow` owned by Notepad.
- `%LOCALAPPDATA%\RustPinyin\data\logs\broker.log` records `diag code=E-25 count=1` for every keystroke while composing.
- The same log has earlier E-27 entries. E-27 is only queued when `CandidateWindow::show` *succeeds* with a non-host caret source (`service.rs` lines 905–910). So the window has been created and drawn at least once on this machine, earlier.
- Every affected process was started on 2026-12-07, before the reinstall cycles of 2026-12-08. In those processes `rpy_tip.dll` was loaded, unloaded and loaded again.
- Other processes (msedgewebview2, LINE, chrome) each own one window of the class, hidden, with an old rectangle (see §3.3: these are not proven to be stale).

### How to reproduce

1. Install the MSI from `38b3423`. Select RustPinyin in Notepad and type `shi`: the candidate window appears. Commit or Escape.
2. In the same Notepad process, make the TIP DLL unload and load again. Either:
   - switch to another input method, wait until `rpy_tip.dll` is no longer in Notepad's module list (TSF frees unused DLLs after a delay; a Process Explorer DLL view shows it), then switch back; or
   - uninstall and reinstall the MSI while Notepad stays open.
3. Type `shi` again: inline text appears, but no candidate window. `broker.log` gains `diag code=E-25` per keystroke.
4. Start a **new** Notepad and type `shi`: the window appears (expected; see the workaround, still unverified).

## 2. Clauses the defect violates

| ID | What it requires | How it is violated |
|---|---|---|
| **C-71** (Visibility) | The window is shown exactly when the engine is composing, the list is not empty, and C-67 did not hand the list to the host | All three hold (Notepad does not take the list; the log shows the TIP tried to draw), yet no window is shown for the rest of the process's life |
| **C-68** (Never crash the host; no process-wide state) | The DLL "never changes … any other process-wide state" and must not crash the host | The DLL leaves a window class registered in the host process after it unloads, with its window procedure pointing into the unloaded image. That leftover is what breaks C-71 on the next load, and any window of the class that is still alive at unload time is a crash in the host waiting to happen (§3.3). `DllCanUnloadNow` can also return S_OK while COM objects of the DLL are still referenced (§3.4) |
| **C-75** (Mouse), **C-76** (UIA), **C-77** (WinEvents) | Clicking, wheel paging, the UIA list and the IME WinEvents | Unreachable: there is no window |
| **J-02** (journey) | Type `shi`: `IME_Candidate_Window` appears; `=` then `3` commits item 3 of page 2 | Fails in any process where the DLL was reloaded |

Not violated, recorded for the trace:
- **C-78 / E-25.** E-25 is the right code when the window "could not be created or drawn" (the comment on `show`, `window.rs` lines 542–545). The defect is that the failure is self-inflicted and permanent, not that it is reported.
- **C-58 Deactivate** ("destroys the window"). Deactivation does destroy it (`service.rs` line 474 replaces the window; `CandidateWindow::drop`, `window.rs` lines 676–685, calls `DestroyWindow`).
- **C-69** (only the candidate window). No other window or class is created.
- **INV-15.** Its list (DPI awareness, error mode, exception filter) is unchanged. C-68's broader "any other process-wide state" is the clause that covers the class.

## 3. Root cause

### 3.1 The window class is never unregistered (confirmed in the code)

- `crates/rpy-tip/src/window.rs` lines 448–468: `register_class()` calls `RegisterClassExW` once per DLL load, guarded by a `static Once` (`REGISTER`) and a `static AtomicBool` (`CLASS_OK`). The class is application-local (no `CS_GLOBALCLASS`), with `hInstance` = this DLL's module handle and `lpfnWndProc` = `wnd_proc` in this DLL.
- Nothing calls `UnregisterClassW` anywhere in `rpy-tip`, and the DLL has no `DllMain` or other process-detach handling (`lib.rs`; the four exports in `build.rs` lines 54–61).
- `DllCanUnloadNow` (`lib.rs` lines 148–150) returns S_OK as soon as `register::live_objects() == 0`, so COM/TSF may free the DLL once the last text service instance is gone (switching input method, deactivation, uninstall).
- Windows does not unregister a DLL's window classes when the DLL unloads; the DLL must do it. So the class stays registered in the host process, keyed by (name, module handle), with a window procedure address inside an image that is no longer mapped.

### 3.2 Why the next load cannot create the window (confirmed, with one condition)

- On the next load the statics are fresh, so `register_class()` runs again and calls `RegisterClassExW` with the same name and the new module handle.
- **Condition:** registration fails with `ERROR_CLASS_ALREADY_EXISTS` only when the reloaded DLL is mapped at the **same base address** (the same module handle) as before. That is the normal case when the same file is loaded again while Windows still caches its image. If the reload lands at a different base, registration succeeds and the window works. This explains why the defect hits processes that reload the same DLL, and it means the fix must not depend on the base address changing.
- After the failure, `CLASS_OK` is false for the life of the load and the `Once` never retries: `create()` (line 489) returns None, `show()` (line 556) returns None, and `show_window` (`service.rs` lines 911–914) queues E-25 on every keystroke.
- The evidence fits this path and not a drawing failure: had `CreateWindowExW` succeeded and only drawing failed, a hidden window of the class would exist in Notepad (`show` keeps the HWND). None does.

### 3.3 Windows that outlive an unload (latent; not observed)

- A window of the class that is still alive when the DLL unloads has a dangling window procedure. The next message sent to it (a broadcast, a theme or DPI change, a UIA query) executes unmapped memory inside the host: an access violation that crashes the host (C-68).
- In normal operation this does not happen: each text service instance owns its window through `Session.window`, deactivation destroys it, and dropping the instance destroys it (`CandidateWindow::drop`). The click handler holds only a `Weak` to the core, and the sinks hold `Weak` too, so there is no `Rc` cycle that would keep a window alive.
- It **can** happen when the last reference to a text service instance is released on a thread other than the one that created its window: `DestroyWindow` then fails (a window can only be destroyed by its own thread), the result is ignored (`let _ =`, line 681), `live_objects()` drops to 0, and the DLL may be unloaded under a live window. Apartment threading makes this unlikely but nothing enforces it.
- **The hidden windows seen in Edge, LINE and Chrome are not proven stale.** The window is created once per instance and only hidden between compositions (`hide()`, line 629), so a hidden window with an old rectangle is normal while the DLL is still loaded in that process. They are dangling only if `rpy_tip.dll` is no longer loaded there. The orchestrator's analysis treats them as dangling; that is not established.

### 3.4 Other per-process state that can outlive an unload (checked)

- **No** other window class, no `SetWindowsHookEx`, no WinEvent hook (only `NotifyWinEvent`, which leaves nothing behind), no timers, no threads started by the TIP.
- **COM objects not counted by `DllCanUnloadNow`.** Only `TextService` increments `live_objects()` (`service.rs` lines 172 and 190). These are not counted, and each has its vtable and `Release` inside the DLL:
  - the class factory (`factory.rs`), and `LockServer` is a no-op (lines 43–45), against the COM rule that a locked server must not report it can unload;
  - the UIA providers (`uia.rs`): handed to UI Automation through `UiaReturnRawElementProvider` (line 379) and `UiaRaiseAutomationEvent`. UIA can hold them for clients in other processes. The window never tells UIA to drop them when it is destroyed;
  - the `ITfCandidateListUIElement` handed to the UI-element manager (`ui_element.rs`), the display-attribute objects (`display.rs`), the sinks and edit sessions (`service.rs`, `edit.rs`).
- If any of these is released after the DLL was freed, the host crashes in `Release`. This is the same defect class as §3.3 (C-68): it is included in the fix's required outcome (§4, item 3) because the fix touches the same unload path. See §9 if you prefer to split it out.

## 4. Intended correction (WHAT, not HOW)

After the fix, in any host process:

1. **Reload works.** After `rpy_tip.dll` is unloaded and loaded again in the same process, at the same base address or a different one, the candidate window is created and shown whenever C-71 says so. A window created by the TIP always runs the window procedure of the image that is loaded now.
2. **Nothing of the DLL survives an unload.** When the DLL is unloaded, no window class it registered remains registered in the process, and no window of its class exists.
3. **`DllCanUnloadNow` tells the truth.** It returns S_OK only when no window of the DLL exists, no COM object of the DLL is referenced by anyone (the class factory, the text service, sinks, UI elements, display-attribute objects, UIA providers), and the server is not locked through `LockServer`. Otherwise it returns S_FALSE. A destroyed candidate window leaves no UIA provider held on its behalf.
4. **A creation failure is not permanent.** If the window cannot be created at one composition update (E-25), a later update tries again. E-25 stays the reported code, and inline composition continues (C-78).

Not part of the correction: the window's look, placement, DPI, events and UIA tree (C-70, C-72–C-77) are unchanged. No new export ships in the release DLL (A.6 stays at exactly four exports).

## 5. Blast radius

- **Who is affected today:** every process in which the TIP DLL is unloaded and loaded again:
  - switching to another input method and back, once TSF has freed the unused DLL;
  - uninstall then install, reinstall or repair, while apps stay open (as on the user's PC);
  - a future major upgrade (a new `bin\<version>\` path usually maps at a new base, so it is less likely to hit §3.2, but §3.3 and §3.4 still apply to the old image).

  Long-running hosts are hit hardest: Explorer, browsers and their WebView2 hosts, chat apps. The effect lasts until that process exits.
- **Crash risk (C-68):** a host can crash when a window (§3.3) or a COM object (§3.4) of an unloaded image receives a message or a `Release`. No crash has been observed or reported. It is a latent risk.
- **Code the fix may touch** (all in `crates/rpy-tip`):
  - `src/window.rs`: class registration and unregistration, creation retry, window teardown, `CandidateWindow::drop`;
  - `src/lib.rs`: `DllCanUnloadNow`, and process attach/detach handling if the Coder adds it;
  - `src/register.rs`: the live-object count;
  - `src/factory.rs`: `LockServer` and class-factory lifetime;
  - `src/uia.rs`, `src/ui_element.rs`, `src/display.rs`, `src/edit.rs`, `src/service.rs`: only to count their COM objects, and for `uia.rs` to release providers when the window is destroyed;
  - `build.rs`: only to add the test seam exports when the `test-seam` feature is on (§6);
  - `Cargo.toml` of `rpy-tip`: the `test-seam` feature (no new dependency).
- **Test wiring** (no product change): one CI step that builds the seam DLL and sets `RPY_SEAM_DLL` (§6). This is the same kind of test wiring the Auditor accepted in fix 0001.
- **Callers:** TSF/COM (`DllGetClassObject`, `DllCanUnloadNow`), the text service (`service.rs` `show_window`, `deactivate`, `poison`), UI Automation clients (`WM_GETOBJECT`). Behaviour seen by callers: the window appears again after a reload; `DllCanUnloadNow` returns S_FALSE in more cases, so the DLL may stay loaded a little longer.
- **Not touched:** the engine, dictionary, core, broker, ctl, installer, data formats, IPC, and `design.md`.

## 6. Reproducing tests the Reviewer should lock (step 2)

Each names its clause IDs. Tests 1–3 fail at `38b3423`.

### The seam (pinned here so the Reviewer can write the tests first)

No existing export can create a candidate window: the window is only created during a composition in a real TSF context. The Coder adds two exports, compiled **only** with the `rpy-tip` cargo feature `test-seam`. The release build, the MSI and the CI release artifact do not enable it.

- `RpyTestShowCandidateWindow() -> isize` (`extern "system"`). On the calling thread, with no owner window, it shows a candidate window for a fixed non-empty model (two candidates, highlight 0) through the same code path a composition uses (`CandidateWindow::show`). It returns the window handle, or 0 when the window could not be created or drawn (the E-25 path). The window stays alive until destroyed through the second export.
- `RpyTestDestroyCandidateWindow(hwnd: isize) -> i32` (`extern "system"`). It destroys a window returned by the first export through the same path as deactivation, and returns 0 (S_OK), or a failing HRESULT for an unknown handle.

The seam DLL is built with `cargo build -p rpy-tip --release --features test-seam --target-dir target/seam`. The tests find it through `RPY_SEAM_DLL`. When the variable is not set, they fail with a clear message, like the C-24 and `RPY_SMOKE_MSI` tests. A copy of the DLL in a temporary directory is fine, as long as both loads in a test use the same file.

If the Reviewer finds a way to drive the real COM path in-process (a thread manager, a context and a key) without a seam, it may use that instead and drop the seam from the Coder's items.

### Tests

1. **Acceptance, Windows, CI (windows-2025, non-elevated): `c71_c68_candidate_window_after_dll_reload`.**
   - `LoadLibraryW(RPY_SEAM_DLL)`; record the module base.
   - `RpyTestShowCandidateWindow()` returns a non-zero handle; destroy it; `DllCanUnloadNow()` returns S_OK.
   - `FreeLibrary`; assert the module is no longer loaded (precondition).
   - Assert `GetClassInfoExW(old base, "RustPinyin.CandidateWindow")` fails: the class is gone (§4 item 2). Fails today.
   - `LoadLibraryW` the same file again. Precondition: the base is the same as before. If it is not, repeat the unload/load cycle a few times; if the base never repeats, fail as "inconclusive: the reload never mapped at the same base", because only the same-base case reproduces §3.2.
   - `RpyTestShowCandidateWindow()` returns a non-zero handle (§4 item 1). Fails today (returns 0).
   - Destroy, `FreeLibrary`.
2. **Acceptance, Windows, CI: `c68_dllcanunloadnow_false_while_a_window_exists`.**
   - Load the seam DLL; show a window; assert `DllCanUnloadNow()` returns S_FALSE (1) while it exists. Fails today (S_OK, because no `TextService` exists).
   - Destroy it; assert S_OK.
   - `FreeLibrary`; assert no window of class `RustPinyin.CandidateWindow` exists on the test thread (`EnumThreadWindows`) or in the test process.
   - The test never frees the DLL while a window exists: that would make the test process run unmapped code.
3. **Acceptance, Windows, CI, on the release DLL (`RPY_BIN_DIR`, as `tip.rs` does): `c68_dllcanunloadnow_counts_factory_and_locks`.**
   - `DllGetClassObject(CLSID_TEXT_SERVICE, IID_IClassFactory)`; while the factory is held, `DllCanUnloadNow()` returns S_FALSE. Fails today.
   - Release the factory: S_OK.
   - Get the factory, `LockServer(TRUE)`, release the factory: S_FALSE. Fails today. `LockServer(FALSE)` (on a fresh factory reference, released afterwards): S_OK.
   - `CreateInstance` a text service, hold it: S_FALSE (passes today; kept as a guard). Release: S_OK.
4. **Acceptance, Windows, CI, guard: `a6_release_dll_has_no_test_seam`.** The release `rpy_tip.dll` from `RPY_BIN_DIR` does not export `RpyTestShowCandidateWindow` or `RpyTestDestroyCandidateWindow`. Passes today; it keeps the seam out of the shipped DLL.
5. **Smoke, staging VM, after install (manual or scripted, not CI): `c71_j02_candidate_window_after_input_method_round_trip`.**
   - Start Notepad, select RustPinyin, type `shi`: `IME_Candidate_Window` is visible (as J-02).
   - Switch the input method to another keyboard. Wait until `rpy_tip.dll` is no longer in Notepad's module list (poll for up to a few minutes; TSF frees unused DLLs on its own schedule). If it never unloads, record the test as inconclusive, not passed.
   - Switch back, type `shi`: `IME_Candidate_Window` is visible again. Then run J-02's paging and selection.
   - Repeat with an uninstall and reinstall of the MSI while the same Notepad stays open.
6. **Manual (Auditor review plus a Phase 4 check), no automated test: the UIA part of §4 item 3.** Inspect the candidate window with Accessibility Insights (or run Narrator) during a composition, close the composition, switch the input method away until the DLL unloads, then back. Notepad and the inspecting tool do not crash, and the list appears again. Reason it is manual: UIA's provider lifetime cannot be observed reliably from a test.

Why the reproducing tests run in CI and not only on staging: tests 1–4 need no install, no elevation and no TSF host. They need only a window station, which the windows-2025 runner provides (the existing renderer unit tests already draw there).

## 7. Manual check for the user (after the fix ships)

1. Install the fixed MSI. **Do not restart your apps.**
2. In an app that was already running before the install (for example Edge or a Notepad window you left open), type `shi`: the candidate list appears.
3. Switch the input method to another one (Win+Space), use it for a minute or two, then switch back to RustPinyin and type `shi`: the list still appears.
4. Click candidate 2 in the list: it is committed.

## 8. Workaround until the fix ships

**UNVERIFIED** (the orchestrator could not test a fresh process because the user was away): close and restart the affected app, or sign out and in. A fresh process has no stale class, so the list should appear. Do not uninstall or reinstall again while apps are open; that is what triggers the defect. This workaround is also the decisive check of the root cause: if the list does **not** appear in a newly started Notepad, the cause is something else, and this note must be revisited before the Reviewer locks tests.

## 9. Why this qualifies for the Fix path

| Rule (standard_sdlc.md, Fix Path) | Holds? | Reason |
|---|---|---|
| An existing clause describes the correct behaviour | **Yes** | C-71 already requires the window whenever the engine composes a non-empty list that the host did not take. C-68 already forbids crashing the host and leaving process-wide state. Neither says "only in a fresh process" |
| Section A does not change | **Yes** | No clause, error entry or invariant changes. E-25 keeps its meaning. A.6 keeps exactly four exports in the shipped DLL |
| No schema or data migration | **Yes** | — |
| No new dependency | **Yes** | The `test-seam` feature only gates code in `rpy-tip`; it adds no crate |
| No trust-boundary change | **Yes** | The TIP stays in-process in the host. No new IPC, file, registry or network access |

**Conclusion:** it qualifies.

**Points for the user's decision:**
1. **The test seam.** Two test-only exports exist only in a DLL built with the `test-seam` feature, never in the shipped DLL (test 4 guards this). I treat this as test wiring, not a public-interface change. If you consider any extra export a change to A.6, the alternative is to drop tests 1 and 2 and rely on smoke test 5 alone, which runs only on staging and is slower and less reliable (it depends on when TSF frees the DLL).
2. **Scope of §4 item 3.** The uncounted COM objects (§3.4) are the same defect class (unload safety, C-68), touch the same unload path, and are cheaper to fix now than to rediscover after a host crash. I recommend keeping them in this fix. If you prefer a narrower fix, item 3 can be cut down to "`DllCanUnloadNow` returns S_FALSE while a candidate window exists", test 3 dropped, and the rest recorded as a separate fix.

## 10. Other observations (not part of this fix)

1. **Earlier E-27 entries.** They mean the caret rectangle came from a fallback, not the host (C-72, C-90), in at least one host. That is allowed behaviour and is reported as designed; it is unrelated to this defect. If the list appears in the wrong place after the fix, that is where to look.
2. **The analysis this note started from** was correct on §3.1 and §3.2, with two corrections: the reload fails only when the DLL maps at the same base address (§3.2), and the hidden windows in Edge, LINE and Chrome are not shown to be dangling (§3.3). It also missed the uncounted COM objects (§3.4).

## 11. Amendment (Reviewer, Fix path step 2, 2026-12-09): test wiring, locked tests, and one finding

**Test wiring (no product change).** One step is added to the `lint-test` job of `.github/workflows/sdlc-ci.yml`, after the release acceptance step: it builds the seam DLL with `cargo build -p rpy-tip --release --features test-seam --target-dir target/seam`, sets `RPY_SEAM_DLL` to `target/seam/release/rpy_tip.dll`, and runs `cargo test -p rpy-acceptance --release --test tip_unload -- --ignored`. The seam is built in its own target directory, so the release DLL that tests 3–4 check and the installer job ships never contains it. The step installs and registers nothing. This is the same kind of test wiring as the C-85 step (fix_notes/0001 §4 amendment). On the GitHub-hosted runner the account is an administrator with UAC off, so "non-elevated" cannot be enforced there; the tests do nothing that depends on elevation.

**Where the tests are** (locked in the fix baseline):
- `tests/acceptance/tests/tip_unload.rs`: `c71_c68_candidate_window_after_dll_reload` (§6 test 1) and `c68_dllcanunloadnow_false_while_a_window_exists` (§6 test 2) are `#[ignore]` by default, like the CI-only C-85 MSI test, and run only in the CI step above (or locally with `RPY_SEAM_DLL` set and `--ignored`). When run, an unset `RPY_SEAM_DLL`, a missing file, or a DLL without the two seam exports fails them with a clear message. `c68_dllcanunloadnow_counts_factory_and_locks` (§6 test 3) and `a6_release_dll_has_no_test_seam` (§6 test 4) use the release DLL from `RPY_BIN_DIR` and run in the default acceptance suite.
- `tests/acceptance/smoke/tests/smoke.rs`: `c71_j02_candidate_window_after_input_method_round_trip` (§6 test 5), staging VM only, needs `RPY_SMOKE_MSI`. It reports INCONCLUSIVE (a failure, not a pass) when TSF never frees the DLL within 11 minutes.
- The seam signatures are pinned in the header of `tip_unload.rs`, word for word from §6. The tests identify the window by its class name `RustPinyin.CandidateWindow` (§1); the fix must keep that name.

**Phase 4 manual check (§6 test 6; this is the B.7a-style manual list entry for this fix; design.md is not edited).** With the fixed MSI on the staging VM: open Notepad, type `shi`, inspect the candidate window with Accessibility Insights (or run Narrator) while the list is shown; end the composition; switch Notepad to another input method until `rpy_tip.dll` leaves its module list; switch back and type `shi`. Pass: neither Notepad nor the inspecting tool crashes, and the list appears again. Record the result in the Phase 4 report.

**Finding while checking the tests (for the Coder and the Auditor; §3 is not edited).** To confirm that tests 1 and 2 fail for the defect and not for a test fault, the Reviewer built a throwaway seam DLL outside the repository (HEAD plus only the two seam exports). In the test process, `CreateWindowExW` failed with `ERROR_CANNOT_FIND_WND_CLASS` on the **first** load, before any reload. Cause: `window.rs` `wide()` (line 111) returns UTF-16 with **no terminating NUL**, and both `register_class` (line 455) and `create` (line 492) pass it as a `PCWSTR`. The class name Windows reads therefore depends on whatever memory follows the buffer, so registration and creation can use different names. With a NUL added, the first load worked and the tests failed exactly on the defect: test 1 on the leftover class and the failed same-base reload, test 2 on `DllCanUnloadNow` returning S_OK under a live window. A minimal unregister-and-count change then made both pass, three runs in a row. This is a second cause of E-25 under C-71, independent of reloads. It is inside this fix's required outcome (§4 item 1) and blast radius (`window.rs`). It also means the §8 workaround (restart the app) may not always work.
