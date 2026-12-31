# task.md — RustPinyin M1: Windows 11 full-pinyin IME (TSF) in Rust

> **Workflow:** Standard SDLC — Phase 2 (Coder)
> **Assigned to:** `coder` subagent (`.claude/agents/coder.md`)
> **Coder model:** `claude-haiku-5-5`, effort `high` (pinned in `coder.md` frontmatter; record any change here)
> **Source of truth:** `design.md` revision 4 (approved by the user on 2026-12-05). Section A is the WHAT (clauses C-01–C-93, errors E-01–E-30, invariants INV-01–INV-20). Section B is the WHERE (stack, components, trust boundaries, persistence)
> **Status:** `In Progress` — Phase 1.5 baseline locked at `a8927d9`; data vendored; ready for the Coder. `design.md` revision 2 and this `task.md` were approved by the user on 2026-12-05 ("Approve with defaults"). The revision 3 amendment (Phase 1.5 gaps G-1, G-2 and minor ambiguities) was approved by the user on 2026-12-05 ("Approve revision 3"), with Q-13 resolved as yes (Auditor review plus a Phase 4 manual checklist for the B.7a (b) items; the user runs the C-73 two-monitor check if they have a second monitor, otherwise it is recorded as Auditor review only). The revision 4 amendment (the user's decisions on the Coder round 2 questions: Direct2D renderer, unreadable input scope composes without learning, `thiserror` and `embed-resource` dropped, MSI built in CI only) was approved by the user on 2026-12-05 ("Approve revision 4"). **Re-baseline pending:** new acceptance tests for C-93 and INV-20 need a Phase 1.5 re-baseline before the next Coder round.

---

## Acceptance Baseline (filled by Claude — Reviewer: Phase 2 Regulated, Phase 1.5 Standard)
<!-- Read-only for the Coder. The Auditor checks the directory is unchanged since the latest SHA below. -->
<!-- On re-baselining, add the new SHA as a new line; never delete earlier lines (audit trail). -->
- **Directory:** `tests/acceptance/`
- **Baseline SHA:** `a8927d92bbffcc83be340f8a6fe4b67a11471cc8` — 2026-12-05 — initial baseline (design.md revision 3, approved by the user 2026-12-05: "Approve revision 3"; Standard tier, no coverage-table gate)
- **Baseline SHA:** `ccfb9905391001dbedc2d381aabd9a665097f29f` — 2026-12-05 — re-baseline, defects A (INV-18 assertion in `engine_properties.rs` asserted more than C-14/C-19) and B (`RawPipe` synchronous-handle deadlock in `src/win.rs`) reported by the Coder
- **Baseline SHA:** `cbf1144785af23f0993d8e571087f9a9ab88a167` — 2026-12-06 — re-baseline, Phase 1 revision 4 (approved by the user 2026-12-05: "Approve revision 4"): C-93 and INV-20 tests, C-28 off-inventory note test; `ScopeQuery`/`scopes_from_query` stubs added to `rpy-core`
- **Baseline SHA:** `3337bd49f8101307c2c5eb4ab5ad78f276c59f52` — 2026-12-08 — Fix path, C-85 ACL (fix_note.md approved by the user 2026-12-08: "Approve fix note"): reproducing tests `c85_c84_install_folder_sddl_grants_users_read`, `c85_built_msi_lock_permissions_grant_users_read` (CI only, `RPY_SMOKE_MSI`), smoke `c84_j01_standard_user_can_use_install`
- **Baseline SHA:** `913ad5b89c3e50b58f0b4d4ff64a864348d41736` — 2026-12-09 — Fix path, candidate window after a DLL reload (fix_note.md approved by the user 2026-12-08: "Approve fix note", including the `test-seam` seam and §4 item 3): reproducing tests `c71_c68_candidate_window_after_dll_reload`, `c68_dllcanunloadnow_false_while_a_window_exists` (both CI only, `RPY_SEAM_DLL`, `--ignored`), `c68_dllcanunloadnow_counts_factory_and_locks`, guard `a6_release_dll_has_no_test_seam`, smoke `c71_j02_candidate_window_after_input_method_round_trip`; CI step in `lint-test` (fix_note.md §11)
- **Baseline SHA:** `fcc37ed7eddbeb72050e990a6344305fd9b84cb9` — 2026-12-28 — Fix path, C-87 major upgrade across package languages (fix_note.md approved by the user 2026-12-28, with the v0.1.0 broker as a documented limitation, §4): reproducing tests `c87_major_upgrade_ignores_language`, `c87_built_msi_upgrade_rows_detect_any_language` (CI only, `RPY_SMOKE_MSI`, `--ignored`), helper check `c87_source_helpers_read_attributes`; CI step in `installer` (fix_note.md §6)
- **Baseline SHA:** `040ab8c3d45b343071fa40857d3d9490c80824f2` — 2026-12-28 — Fix path, C-47 subscribe before Welcome (fix_notes/0004, approved by the user 2026-12-28: "核准"): reproducing test and two guards in `tests/acceptance/tests/broker_c47_load.rs`; red in CI run 52253358836 (93 of 408 probes)

## Coder Checkpoints (filled by Claude — orchestrator, before each Coder invocation)
<!-- Read-only for the Coder. The Auditor's boundary check compares against the latest line. Add one line per invocation; never delete earlier lines (audit trail). -->
<!-- Trigger: initial | rejected by <phase> | re-baseline | Phase 1 revision. Any commit after the latest checkpoint (re-baseline, Phase 1 revision) needs a new checkpoint before the Coder runs again. -->
<!-- Rejection limit: the first three "rejected by" lines need no decision. Before writing the fourth (and every later one), stop and ask the user; record the decision on that line, e.g. "rejected by Auditor — round 5 approved by [user]". -->
- **Checkpoint SHA:** `efea4ca0a168e98fc3f9ded34417e4d138213884` — 2026-12-05 18:58 — invocation 1 — initial
- **Checkpoint SHA:** `0f6d68006cc3eba3f1c62e2cd0139b8875e38b43` — 2026-12-05 20:37 — invocation 2 — re-baseline (ccfb990) + incomplete handoff from invocation 1 (not a rejection)
- **Checkpoint SHA:** `b8e5b03417d38fb1fdf60314c24222646446c032` — 2026-12-06 00:04 — invocation 3 — Phase 1 revision 4 + re-baseline (cbf1144); Direct2D deviation fix (not a rejection)
- **Checkpoint SHA:** `455051835e94125cddbe1bc559d5bfb36a7cf420` — 2026-12-06 00:37 — invocation 4 — rejected by Auditor (rejection 1 of 3)
- **Checkpoint SHA:** `e0bef3433e0ac563ffc0525d079ec254b6951957` — 2026-12-28 15:52 — Fix path C-87 (major upgrade from v0.1.0), invocation 1 — initial. Run on branch `claude/project-thread-bgb9co` in an isolated cloud container, which stands in for the dedicated worktree

## Prerequisites (orchestrator, before the first Coder invocation)
- [x] Pinned data sources vendored (2026-12-05: rime-luna-pinyin@84685a7, rime-essay@d95eeae, OpenCC@f850085) into `data/sources/`, with `SOURCES.toml` recording the commit SHA and the SHA-256 of each file:
  - rime-luna-pinyin and rime-essay (LGPL-3.0)
  - OpenCC `STPhrases.txt` and `STCharacters.txt` (Apache-2.0)

  See design.md B.1a, B.8 and Q-06. The Coder has no network access.
- [x] Open questions in design.md B.9 answered: all resolved with their defaults on 2026-12-05 (Q-01 yes, Q-02 yes, Q-06 yes, Q-07 yes, Q-08 yes, Q-09 off, Q-10 yes, Q-11 yes, Q-12 yes)

## Setup & Scaffolding
- [x] Cargo workspace with the packages in design.md A.1 (`rpy-engine`, `rpy-dict`, `rpy-core`, `rpy-tip`, `rpy-broker`, `rpy-ctl`, `rpy-dictc`) plus the existing `tests/acceptance` packages as members (you choose the file layout)
- [x] `rust-toolchain.toml` pinned to 1.100.1, edition 2024; `rpy-tip` built with `panic = "unwind"` (C-68)
- [x] Dependencies exactly as in design.md B.1 "Allowed dependencies", at the pinned versions; `Cargo.lock` committed
  - not ticked (iteration 2): `git diff` of `Cargo.lock` against HEAD is empty, so the lock is unchanged since the checkpoint; `thiserror` (design B.1 "Errors") is in the lock but no workspace crate uses it; `embed-resource` (design B.1 build) is not in the lock and cannot be resolved offline; both stay declared in the root `Cargo.toml` (decisions in Iteration 2)
  - ticked in iteration 3: `thiserror` and `embed-resource` are removed from the root `Cargo.toml` (revision 4). `cargo check --locked --offline --workspace` passes, and `Cargo.lock` has no diff. `thiserror` stays in the lock only as a transitive dependency of the pinned `rusqlite` (`sqlite-wasm-rs` to `rsqlite-vfs`), which B.1 allows. `embed-resource` is not in the lock. No manifest warnings remain
- [x] Licence files: `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE` (project + OpenCC attribution), and the LGPL-3.0/GPL-3.0 texts for the Rime data
  - done in iteration 3: the orchestrator added the official `licenses/GPL-3.0.txt` and removed the placeholder. The references to `GPL-3.0-MISSING.txt` in both `NOTICE` files and in `installer/build-msi.ps1` are updated; `build-msi.ps1` now requires `licenses\GPL-3.0.txt` in its input list
  - partly done in iteration 1 and checked in iteration 2: root and `licenses/` copies of `LICENSE-MIT`, `LICENSE-APACHE` and `NOTICE` (with the Rime and OpenCC attribution); `licenses/rime/LICENSE-LGPL-3.0`; `licenses/opencc/LICENSE-APACHE-2.0`. The GPL-3.0 full text is not available offline, so `licenses/GPL-3.0-MISSING.txt` stands in for it and this item stays open until `licenses/GPL-3.0.txt` is added (Iteration 2)
- [x] CI: replace the SETUP placeholders in `.github/workflows/sdlc-ci.yml`:
  - the `lint-test` job runs on `windows-2025`: fmt, clippy `-D warnings`, unit tests, and `cargo test -p rpy-acceptance` in debug and `--release`
  - add an `ubuntu-24.04` job for INV-17
  - smoke tests are not run in CI
  - done in iteration 2: `lint-test` builds the release workspace, builds the data with `rpy-dictc`, runs the acceptance suite in debug and in release with `RPY_SYSTEM_LEXICON` and `RPY_S2T_CONVERTER`, and builds the smoke package with `--no-run`; `inv17-portability` runs on `ubuntu-24.04`

## Acceptance Tests (Locked — Run Only)
<!-- Written by the Reviewer (Phase 2 Regulated, Phase 1.5 Standard). Do not create, modify, or delete anything in the acceptance directory. -->
<!-- Standard: smoke/ holds E2E tests that run against staging in Phase 4 — do not run them here. -->
<!-- If a test looks wrong, stop and report it under "Flagged for Auditor" with the test name and clause ID; do not edit the test. -->
- [x] Ran the acceptance suite before writing code — all tests FAILING (red). Recorded by the orchestrator before this invocation: 286 failed, 9 passed, 1 ignored (see Iteration 1 notes)

## Core Implementation
<!-- Implement only what is needed to make the acceptance tests pass. -->
<!-- Respect component and trust boundaries in design.md Section B. Internal HOW is your choice. -->
- [x] **Engine (`rpy-engine`)** — C-01–C-25, INV-01–INV-07, INV-18; no Windows dependency (INV-17):
  - syllable inventory and full-pinyin graph, fuzzy pairs
  - sentence candidate, ranking, paging and keys, partial selection
  - learning records and session overlay
  - punctuation that follows the mode, Shift-tap mode switch
  - script switch, Traditional display through `ScriptConverter`
  - note: `inv07_inv18_just_learned_goes_first` fails on a defective assertion, see Flagged for Auditor item 1
- [x] **Dictionary (`rpy-dict`)** — C-26–C-36, INV-08, INV-10:
  - `.rpylex` and `.rpyconv` formats with safe readers
  - `CompiledConverter` following the C-25 algorithm
  - `UserStore` (feature `store`): learn, forget, import, export, clear, backups, restore, corruption recovery
- [x] **Dict compiler (`rpy-dictc`)** — the `rime` and `opencc` subcommands with deterministic output and licence metadata (C-28); produce `system.rpylex` and `s2t.rpyconv` from the vendored sources
- [x] **Core (`rpy-core`)** — C-37–C-45, C-89, INV-09, INV-19, plus C-46 and C-50 for the IPC parts:
  - config schema, loading and default template; `state.toml` model
  - the built-in style and contrast check
  - host policy, candidate-window placement, `ShiftTapDetector`, `ffi_guard`
  - revision 3 seams: `resolve_caret` (C-90), `OutboundQueue` (C-91), `RetryGate` (C-92); the TIP must use them
  - revision 4: `ScopeQuery` + `scopes_from_query` (C-93); a failed scope query maps to `[Private]` (INV-20)
  - `code()` on every public error type, returning the A.11 ID; E-14 `Display` names the key (A.1, G-1)
  - IPC types and framing, and the pipe client with its server identity check
- [x] **Broker (`rpy-broker`)** — C-39, C-47–C-54, INV-12, INV-13, B.6:
  - windowless single-instance pipe server with the client identity check
  - authorisation by client kind, validation and rate limit
  - user layer in shared memory, `state.toml` writes, config template and pickup
  - status, backup and restore, shutdown, logging without text, directory ACLs
  - note: three acceptance tests deadlock on a harness defect, see Flagged for Auditor item 2
- [x] **Ctl (`rpy-ctl`)** — the console commands `status`, `export`, `import`, `clear`, `restore-backup`, `config-path`, `check-config`, `enable` and `delete-my-data`, with the defined exit codes (C-80–C-83)
- [x] **TIP (`rpy-tip`)** — C-55–C-69, INV-14–INV-16:
  - COM exports, registration and unregistration
  - activation and sinks, host traits and policy
  - key mapping with Shift-tap detection, Ctrl+Shift+F preserved key and script persistence through the broker
  - composition and display attribute, compartments
  - broker client, data loading, UI-element protocol, panic containment
  - no language-bar item and no other UI
  - done in iteration 2: compartment sinks (C-64), UIElement protocol (C-67, `ui_element.rs`), INV-16 input-scope detection (`input_scope.rs`, fail-closed for the policy's scope kinds), display attribute provider (`display.rs`). The live TSF behaviour of these (compartment advise, scope read in a real context, attribute rendering) is not verified here and is listed under Iteration 2 Flagged
- [x] **Candidate window (in `rpy-tip`)** — C-70–C-79:
  - layered, never activated, follows the caret
  - per-monitor DPI; one-row built-in style with light/dark, accent colour and script font
  - mouse, UIA provider, WinEvents, render-failure handling
  - not ticked (iteration 2): the UIA provider (C-76, `uia.rs`) and the Windows accent colour (C-41, C-74, `accent.rs`) are implemented. The window is drawn with GDI (`window.rs`), but design B.1 names Direct2D and DirectWrite for it: this stack deviation is reported to the orchestrator to route back (Iteration 2)
  - ticked in iteration 3: the window now draws with Direct2D and DirectWrite into a 32-bit premultiplied DIB (`render.rs`) and is presented with `UpdateLayeredWindow` (per-pixel alpha). The GDI drawing is gone. The layered, never-activated popup, per-monitor-v2 DPI (now taken from the caret's monitor, C-73), the accent colour, INV-19 contrast and the UIA provider are kept. A failed call drops the renderer and retries once with new resources (C-78). A second failure returns E-25 and the window hides. Unit tests read back the drawn pixels
- [x] **Revision 4 changes** (design.md "What changed in revision 4"):
  - [x] Candidate window renders with Direct2D + DirectWrite (B.1, with the listed `windows` features); any other renderer is replaced
    - done in iteration 3. The `windows` features `Win32_Graphics_Direct2D`, `Win32_Graphics_Direct2D_Common`, `Win32_Graphics_DirectWrite`, `Win32_Graphics_Dxgi_Common` and `Win32_Graphics_Gdi` are enabled, and `Foundation_Numerics` is added for `Vector2`
  - [x] TIP derives `scopes` through `scopes_from_query` (C-58, C-93); a field whose input scope cannot be read composes but sends no `Learn` (INV-20)
    - done in iteration 3: `input_scope.rs` maps every read to `ScopeQuery::Read`, `NotSet` or `Failed`, and `rpy_core::scopes_from_query` produces the kinds. A failed read is `[Private]`
  - [x] `thiserror` and `embed-resource` removed from the workspace manifests and `Cargo.lock`; error types use hand-written `Display`/`Error` with `E-xx: detail` text; `rpy-tip` `build.rs` runs `rc.exe` (Windows SDK 10.0.26100.0) for the icon and version resource, and passes the `.def` file to the linker
    - done in iteration 3: `build.rs` prefers `rc.exe` from SDK 10.0.26100.0 and warns when it falls back to the newest SDK. It now also compiles a VERSIONINFO resource (B.1 "version info"). `Cargo.lock` keeps `thiserror` only as a transitive dependency of `rusqlite` (see the dependencies item)
- [x] **Installer (`installer/`, WiX 7.0.1, built in CI only)** — C-84–C-88. Deliverables are the WiX sources plus a GitHub Actions job on `windows-2025` that installs the .NET SDK and WiX 7.0.1 as a dotnet tool, builds the MSI and uploads it as an artifact (design.md B.8, revision 4). No local MSI build is required:
  - per-machine x64 MSI: prerequisite check, versioned DLL folder, registration through `DllRegisterServer`
  - ACLs, HKLM Run, optional enable-for-user, silent install
  - uninstall order, major upgrade, optional signing step
  - drafted in iteration 2, not built: `installer/RustPinyin.wxs`, `installer/build-msi.ps1` and `.config/dotnet-tools.json` (WiX 7.0.1). The offline environment has no WiX toolchain and no network, so the MSI is untested (Iteration 2)
  - ticked in iteration 3 (revision 4, B.8: "WiX sources + CI build job"): the `installer` job in `.github/workflows/sdlc-ci.yml` runs on `windows-2025` after `lint-test`. It installs the .NET SDK, restores WiX 7.0.1 with `dotnet tool restore`, builds the release binaries and the data, runs `installer/build-msi.ps1`, and uploads `target/installer/*.msi` and its `.sha256` as the artifact `RustPinyin-msi`. The MSI is not built locally (expected). Open items: the action pins (see Iteration 3 Flagged) and the WiX EULA command (unverified)
- [x] **Branding resources** — placeholder black-and-white branding icon (16–48 px, 32-bit alpha) embedded in the DLL for the profile and the taskbar indicator (C-55, Q-08); not copied from Microsoft assets
  - done in iteration 2: `crates/rpy-tip/build.rs` generates the placeholder icon (16, 32 and 48 px, 32-bit alpha), compiles it with `rc.exe` and links it into the DLL; `ExtractAssociatedIcon` returns the 32 px icon at index 0; the DLL exports are exactly the four COM exports
- [x] All acceptance tests now PASSING (`cargo test -p rpy-acceptance` and `--release`)
  - done in iteration 2: release run 296 passed, 0 failed, 0 ignored, with `RPY_SYSTEM_LEXICON` and `RPY_S2T_CONVERTER` set (C-24 runs); debug run 295 passed, 0 failed, 1 ignored (C-24, release only). The tests that failed or did not run in iteration 1 pass against the re-baselined suite (ccfb990); the acceptance directory is unchanged

## Unit Tests
<!-- One entry per module/function written above. Unit tests live outside the acceptance directory. -->
- [x] Write unit tests for the engine (graph construction, scoring, key state machine, punctuation, script re-rendering)
  - done: `crates/rpy-engine/tests/key_state.rs` (29 tests: starting and editing, selection, paging, shift tap and mode, punctuation, script re-rendering, learning, `would_handle` agreement, config) plus the existing graph, syllable and ranking tests
- [x] Write unit tests for the dictionary (format writers and readers, converter matching, user store, recovery)
  - done: `crates/rpy-dict/tests/converter.rs` (13 tests: C-25 matching, longest phrase, character fallback, pass-through, first value, truncation and wrong-kind rejection), `crates/rpy-dict/tests/store.rs` (21 tests, feature `store`: learn, forget, import and export, backups, restore, corruption recovery E-07, too-new schema E-08, eviction above 200,000 entries) plus the existing format tests
- [x] Write unit tests for the dict compiler (Rime reading derivation, OpenCC parsing)
  - done: `crates/rpy-dictc/src/derivation_tests.rs` (5 tests on `rime_entries`, the derivation that `build_rime` now calls), plus the existing Rime and OpenCC parsing tests
- [x] Write unit tests for core (config, state, style, policy, placement, Shift-tap detector, framing)
  - done: `crates/rpy-core/tests/core_units.rs` (40 tests: config, state, policy, placement, framing, IPC error codes), `crates/rpy-core/tests/style.rs` (6 tests: themes, default and windows accent, highlight contrast, script font, font size), plus the existing Shift-tap, queue, retry and contrast tests
- [x] Write unit tests for the broker (authorisation, rate limit, path validation, generation publishing, state writes)
  - done: `crates/rpy-broker/src/service_tests.rs` (8 tests, Windows: the first generation on open, generation and `UserLayerChanged` on learn, forget and clear, invalid records, learning off, client-kind authorisation, script persistence, shutdown, default config), plus the `rules.rs` tests (rate limit, path validation, authorisation, state write) and the `log.rs` tests
- [x] Write unit tests for `rpy-ctl` (argument parsing, `--yes` guard, exit codes)
- [x] Write unit tests for the TIP's Windows-independent logic (key mapping, host-trait derivation, row layout measurement)
- [x] All unit tests pass locally (209 across the non-acceptance crates, 0 failed: broker 18, core 55, ctl 4, dict 40, dictc 14, engine 47, rpy-tip 31)

## Checklist Before Handoff to Auditor
- [x] All above tasks checked off
  - done in iteration 3: every item above is ticked (the open points are listed in Iteration 3 Flagged for Auditor)
- [x] Linter passes with zero findings (`cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; the only remaining output is two Cargo manifest warnings for unused workspace dependencies)
- [x] Full acceptance suite passes
  - done in iteration 2: release 296 passed, 0 failed; debug 295 passed, 1 ignored (C-24, release only); see the acceptance item above
- [x] Nothing in the acceptance directory created, modified, or deleted (`git status --short tests/acceptance` is empty)
- [x] Baseline stubs kept: every public signature, derive and `code()` method unchanged; no `#[must_use]` added to contracted items (design.md A.1)
  - not ticked: in iteration 2 the public signatures of `rpy-engine`, `rpy-dict` and `rpy-core` were compared with design.md A.1 and match; the `rpy-tip` and `rpy-broker` surfaces are not compared, and additions include `rpy-tip` `module_handle`, `module_path`, `class_object` and the test-only modules
  - ticked in iteration 3: the `rpy-tip` and `rpy-broker` public surfaces were compared with the baseline stubs at `a8927d9` and with A.5 and A.6. Every stub item is present with the same name, fields, derives and `code()`. Additions are allowed extras: `rpy-tip` public modules `data`, `host`, `keymap` and `layout`, the constant `PROFILE_DESCRIPTION`, and `rpy-broker` `BrokerHandle::wait` and `BrokerError::new` (crate-private). One availability difference is flagged: `rpy-tip::registration_plan` is `cfg(windows)` (see Iteration 3 Flagged). `scopes_from_query` and `ScopeQuery` keep the revision 4 stub
- [x] B.7a (b) items are implemented so the Auditor can review them (named error paths, `ffi_guard` on every COM entry, no write calls in `rpy-tip`)
- [x] Component boundaries in code match `design.md` Section B:
  - the engine has no Windows dependencies
  - the TIP has no SQLite, writes no files and creates no UI other than the candidate window
  - only the broker writes `data\` and `state.toml`
  - done in iteration 2: the INV-11 and INV-17 isolation checks pass in the release run
- [x] No hardcoded secrets or credentials in code
- [x] No debug print/log statements left in production code; no typed text in any log or `Diag` (the remaining `println!`/`eprintln!` calls are `rpy-ctl` command output and the broker's start-failure message on stderr)
- [x] No network-capable dependency or import (INV-11)
  - done in iteration 2: `inv11_no_network_crates_in_broker` passes in the release run
- [x] All new files listed in the Coder's final summary

## Fix: C-85 install-folder ACL
<!-- Fix path (standard_sdlc.md, Fix Path). Approved by the user on 2026-12-08 ("Approve fix note"). Source: fix_note.md. -->
<!-- Violated clauses: C-84, C-66, C-65/B.5, C-52, C-80–C-83, J-01, J-08, R-01 (C-85 is the implementation site). -->
- [x] `installer/RustPinyin.wxs` — the `InstallFolderAcl` SDDL grants BUILTIN\Users (`BU`) Read & Execute, inherited (`OICI`), alongside the existing AppContainer, SYSTEM, Administrators and TrustedInstaller ACEs; the comment above the component is corrected (the DACL is replaced, not merged)
- [x] The reproducing tests locked by the Reviewer (fix_note.md §6) pass, and so do the full acceptance suite (excluding `smoke/`) and every unit test (Fix path regression check) — Iteration 9
- [x] The diff stays within `installer/RustPinyin.wxs` (Fix path scope check) — met after the Auditor accepted the CI test-wiring step (fix_note.md §4 amendment, 2026-12-08). Original Coder note: the diff also touches `.github/workflows/sdlc-ci.yml` (one CI step, added at the orchestrator's request; fix_note.md §4 said the CI workflow does not change) and `task.md`. See Iteration 9, Flagged for Auditor.
- **Deferred:** the C-85 wording clarification (naming BUILTIN\Users read access explicitly; text in fix_note.md §5) goes into the next `design.md` revision. It is not part of this fix, and `design.md` is not edited here.
- The fix note for this fix is archived at `fix_notes/0001-c85-install-acl.md`.

## Fix: candidate window after a DLL reload
<!-- Fix path (standard_sdlc.md, Fix Path). APPROVED by the user on 2026-12-08. Source: fix_note.md (2026-12-08). -->
<!-- Violated clauses: C-71, C-68 (and, as consequences, C-75, C-76, C-77, J-02). -->
- [x] **Candidate window (`rpy-tip`, `window.rs`)** — after the DLL is unloaded and loaded again in the same process, at the same base address or another, the window is created and shown whenever C-71 says so; a window always runs the procedure of the image loaded now; a failed creation (E-25) is retried at a later update (fix_note.md §4 items 1, 2, 4)
- [x] **Unload safety (`rpy-tip`, `lib.rs`, `register.rs`, `factory.rs`, `uia.rs`, and the COM object types)** — after an unload, no window class or window of the DLL remains in the process; `DllCanUnloadNow` returns S_OK only when no window and no COM object of the DLL exists and the server is not locked; a destroyed window leaves no UIA provider held for it (fix_note.md §4 items 2, 3; scope of item 3 subject to the user's decision in §9)
- [x] **Test seam (`rpy-tip`, feature `test-seam` only)** — `RpyTestShowCandidateWindow` and `RpyTestDestroyCandidateWindow` as pinned in fix_note.md §6; absent from the release DLL, which keeps exactly the four A.6 exports
- [x] The reproducing tests locked by the Reviewer (fix_note.md §6) pass, and so do the full acceptance suite (excluding `smoke/`) and every unit test (Fix path regression check)
- [x] The diff stays within the components named in fix_note.md §5, plus the CI step that builds the seam DLL and sets `RPY_SEAM_DLL` (Fix path scope check)
- **Reviewer notes (step 2, 2026-12-09):** the locked tests and the CI wiring are described in fix_note.md §11. Run the seam tests locally with `cargo build -p rpy-tip --release --features test-seam --target-dir target/seam`, then `RPY_SEAM_DLL=<worktree>/target/seam/release/rpy_tip.dll cargo test -p rpy-acceptance --release --test tip_unload -- --ignored`. Read the §11 finding first: `window.rs` passes a class name with no terminating NUL to `RegisterClassExW` and `CreateWindowExW`, which makes window creation fail even on a first load in the test process.
- **Audit record (Auditor, Fix path step 4, re-audit after Coder round 2, 2026-12-09 17:2x): PASS.** Round 1 (checkpoint `ec00330`) failed on one item, the release DLL exporting `DllMain`; it is resolved. Fix baseline `913ad5b`; checkpoint `ec00330` (HEAD).
- **User check (2026-12-13):** the user installed the MSI built from `06d9673`, signed out and in, and confirmed the candidate list appears and a candidate can be picked ("yes, it works"). Still open for Phase 4 on the staging VM: §6 test 5 (smoke, input-method round trip and reinstall with Notepad open) and §6 test 6 (manual UIA check).
- **Phase 4 manual checklist (2026-12-13):** all items in `release_checklist.md` pass on the user's PC ("all pass"). The staging-VM smoke run is waived by the user ("I think I can test it myself"); see `release_checklist.md` Results.
  - Acceptance lock: `git diff --stat 913ad5b -- tests/` and `git status --porcelain -- tests/` both empty.
  - Boundary: HEAD = `ec00330`; stash list empty; no reflog entry after 17:10:03; diff vs checkpoint = `crates/rpy-tip/src/lib.rs`, `crates/rpy-tip/src/window.rs`, `task.md` (M) and `coder_feedback.md` (D, allowed). Diff vs `913ad5b` stays in `crates/rpy-tip/**` and `task.md`; `Cargo.lock`, `design.md`, `.github/` unchanged; `rpy-tip/Cargo.toml` adds only the `test-seam = []` feature (no dependency). No `.env*` or credential file touched.
  - Export tables (read by the Auditor's own PE reader on DLLs built fresh at 17:19): `target/release/rpy_tip.dll` (`cargo build --release --workspace --offline --locked`) has exactly 4 functions: DllCanUnloadNow, DllGetClassObject, DllRegisterServer, DllUnregisterServer (A.6). `target/seam/release/rpy_tip.dll` (`--features test-seam --target-dir target/seam`) has those 4 plus RpyTestDestroyCandidateWindow and RpyTestShowCandidateWindow (6).
  - `DllMain` trampoline, checked on a scratch release build of the same tree linked with `/MAP` (outside the repo): the only `DllMain` definition is from the rpy_tip object (no `dll_dllmain_stub.obj` pulled from msvcrt); its bytes are `e9 9b 4f 00 00` = `jmp rel32` to `rpy_tip::dll_main` (the real function, not stripped by optimisation; the `sym` operand keeps it); the entry point is `_DllMainCRTStartup`, and `dllmain_dispatch` calls `DllMain` at two sites. The stub has no `.pdata` entry, which is correct for a leaf that touches neither RSP nor a non-volatile register: as a tail jump it is never on the stack when `dll_main` runs or unwinds, and `dll_main`'s own unwind info (with its `catch_unwind`) is intact. DLL_PROCESS_DETACH runs: the locked class-gone assertion after `FreeLibrary` passes (12/12 runs below).
  - `CLASS_NAME` is a compile-time `[u16; 27]` (NUL-terminated, ASCII-asserted in a `const fn`); `unregister_class` under the loader lock takes only an SRW-backed `Mutex` and calls `UnregisterClassW`, no allocation. `UiaReturnRawElementProvider(hwnd, 0, 0, None)` on WM_DESTROY, then `DefWindowProcW`, is the documented release of a window's UIA providers (§4 item 3).
  - `cargo fmt --all -- --check`: exit 0. `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`: exit 0. `cargo clippy -p rpy-tip --features test-seam --all-targets --offline --locked -- -D warnings`: exit 0 (both re-run after touching `lib.rs`, not from cache).
  - Unit tests `cargo test --workspace --exclude rpy-acceptance --exclude rpy-smoke --offline --locked`: 265 passed, 0 failed. `cargo test -p rpy-tip --features test-seam --offline --locked`: 72 passed, 0 failed.
  - Acceptance debug `cargo test -p rpy-acceptance --offline --locked`: 309 passed, 0 failed, 4 ignored. Release, CI form (`RPY_SYSTEM_LEXICON`/`RPY_S2T_CONVERTER` = `target/rpy-data`): 310 passed, 0 failed, 3 ignored (the C-85 MSI test and the two seam tests); `a6_release_dll_has_no_test_seam` and `c68_dllcanunloadnow_counts_factory_and_locks` ok.
  - Seam `RPY_SEAM_DLL=<worktree>/target/seam/release/rpy_tip.dll cargo test -p rpy-acceptance --release --test tip_unload --offline --locked -- --ignored`, 12 runs: 12/12 exit 0, 2 passed each; inconclusive (reload at a different base) 0/12. (The round-1 "25/25" was a run count, not a test count; the `--ignored` run has 2 tests.)
  - Trace: §4.1 reload → `register_class` per load with `CLASS_OK` retry (no `Once`) → `c71_c68_candidate_window_after_dll_reload`; §4.2 nothing survives unload → `dll_main` → `unregister_class` → class-gone and no-window assertions in both seam tests; §4.3 `DllCanUnloadNow` → `register::in_use` (objects + locks + windows) → `c68_dllcanunloadnow_false_while_a_window_exists`, `c68_dllcanunloadnow_counts_factory_and_locks`; UIA release on WM_DESTROY → manual §6 test 6 (staging, Phase 4, still open); §4.4 retry → `CLASS_OK` false after a failure, retried at the next `create`; §11 NUL-terminated name → `CLASS_NAME` static + unit test `the_compile_time_class_name_matches_the_runtime_encoding`; A.6 four exports → export read above + `a6_release_dll_has_no_test_seam`. Backward: the new private `dll_main`, the non-exported `DllMain` symbol and the WM_DESTROY branch add no public interface, error path or side effect outside §4.
  - Open, not blocking: smoke `c71_j02_candidate_window_after_input_method_round_trip` and the manual UIA check (§6 tests 5, 6) run on staging in Phase 4. Iteration 11's "17:05" start time predates the checkpoint (17:10:03); file times (17:13–17:16) show the edits came after it — clerical only. The §3.3 foreign-thread `DestroyWindow` case remains as recorded. Nothing outside the worktree can be checked from inside it.

## Fix: major upgrade from v0.1.0
<!-- Fix path (standard_sdlc.md, Fix Path). Approved by the user on 2026-12-28. Source: fix_note.md (2026-12-28). The earlier note is now fix_notes/0002-c71-window-after-reload.md. -->
<!-- Violated clauses: C-87 (and, as consequences, R-11, C-86). -->
- [x] **Installer upgrade detection (`installer/RustPinyin.wxs`, `MajorUpgrade`)**: a package from this repository finds an installed RustPinyin with the same UpgradeCode in any language, in both the upgrade and the downgrade row. `Package/@Language` stays 1028; `Schedule`, version ranges and the custom actions are unchanged (fix note §3). *(Verified at source level by `c87_major_upgrade_ignores_language`; the built-MSI row outcome is CI test 2 and has not run here.)*
- [x] The reproducing tests locked by the Reviewer (fix note §6 tests 1–2) pass, and so do the full acceptance suite (excluding `smoke/`) and every unit test (Fix path regression check). *(Open: test 1 passes and the acceptance suite passes; test 2 is CI only and has not run; the unit check covered engine, dict and core only.)* — orchestrator: the four Windows conditions passed in CI run 52251961829 on `e670b1c` (2026-12-28)
- [x] The diff stays within `installer/RustPinyin.wxs`, plus the CI step in the `installer` job that runs the built-MSI Upgrade-table test (Fix path scope check). *(Open: the diff is in `installer/RustPinyin.wxs` only; the CI step is not added, because this invocation excluded the workflow.)*
- **Outside this fix (release work):** bump the workspace version to 0.1.1 before the upgrade check; release notes for v0.1.1 cover the v0.1.0 broker limitation (fix note §4) and say not to run the v0.1.0 MSI after upgrading (§5).
- **Deferred to the next `design.md` revision:** the new product's `ShutdownBroker` cannot work on an upgrade under `afterInstallInitialize` (fix note §4).
- **Manual check (user's PC, Phase 4):** fix note §6 item 3.
- **Audit record (Auditor, Fix path step 4, 2026-12-28): PASS, with CI conditions.** Fix baseline `fcc37ed`; checkpoint `e0bef34` (HEAD).
  - Acceptance lock: `git diff --stat fcc37ed -- tests/acceptance` and `git status --porcelain -- tests/acceptance` both empty.
  - Boundary and scope: HEAD = `e0bef34`; stash list empty; no reflog entry after the checkpoint commit (07:52:17 UTC = 15:52 in the checkpoint line's clock); diff vs checkpoint = `installer/RustPinyin.wxs` and `task.md` (M) only, no untracked files. The wxs change is one attribute (`IgnoreLanguage="yes"` on `MajorUpgrade`) plus its comment; `Package/@Language` = 1028, `Schedule`, `DowngradeErrorMessage`, no `AllowDowngrades`, custom actions untouched. No public interface, error path, side effect, dependency or schema change.
  - **Correction to Iteration 12 (CI step):** the Coder's statement that the CI step is not added is wrong. The step "Check the built MSI's major upgrade rows (C-87, CI only)" is already in the `installer` job of `.github/workflows/sdlc-ci.yml`, after the C-85 step; the Reviewer added it in the baseline commit `fcc37ed`. It sets `RPY_SMOKE_MSI` and runs `cargo test -p rpy-acceptance --locked --test major_upgrade -- --ignored`, throwing on a non-zero exit (fix note §6 test 2 wiring). The scope item is therefore met and is ticked.
  - Verified here (Linux): `cargo test -p rpy-acceptance --test major_upgrade --locked`: 2 passed, 0 failed; `cargo fmt --all --check`: exit 0; `installer/RustPinyin.wxs` parses as well-formed XML. The new comment is accurate (v0.1.0 `ProductLanguage` 2052 per fix note §1; this package 1028). Full acceptance (265 passed, 1 ignored) and portable unit tests (159 passed) were run by the Coder on the same tree and not repeated.
  - Trace: C-87 (§3 item 1, any language in both rows) → `MajorUpgrade/@IgnoreLanguage` → `c87_major_upgrade_ignores_language` (source) and `c87_built_msi_upgrade_rows_detect_any_language` (built MSI, CI); §3 item 2 (language stays 1028) and item 3 (rest unchanged) → the same portable test's `Package/@Language`, `Schedule` and `AllowDowngrades` assertions. Backward: the change adds no behaviour outside C-87.
  - **Conditions (PR CI, windows-2025), not yet passed:** the WiX 7.0.1 build accepts `IgnoreLanguage`; `c87_built_msi_upgrade_rows_detect_any_language` passes; `cargo clippy --workspace --all-targets --locked -- -D warnings` is clean (the Linux `dead_code` errors are in Windows-gated `rpy-broker` code untouched by this diff); full unit regression `cargo test --workspace --exclude rpy-acceptance --exclude rpy-smoke --locked` passes. The regression item above stays open until then. Manual fix note §6 item 3 remains for the user's PC. Nothing outside the worktree can be checked from inside it.

---

## Coder Notes
<!-- The Coder fills this section. APPEND-ONLY: each invocation adds a new Iteration block; prior iterations are part of the audit trail and must not be edited or removed. -->

### Iteration 1 — 2026-12-05 20:29
**Triggered by:** initial invocation

**Assumptions made:**
- The red baseline before implementation was 286 failed, 9 passed, 1 ignored, as recorded by the orchestrator.
- Compiled data was built outside `tests/` into `target/rpy-data/`: `system.rpylex` (278,913 entries, from `rpy-dictc rime` on `data/sources/rime-luna-pinyin/luna_pinyin.dict.yaml` and `data/sources/rime-essay/essay.txt`) and `s2t.rpyconv` (49,285 phrases and 4,012 characters, from `rpy-dictc opencc`). The release acceptance runs set `RPY_SYSTEM_LEXICON` and `RPY_S2T_CONVERTER` to these files.
- Acceptance runs used `cargo build --release --workspace` first, so the ctl and broker binaries are current.
- Unit tests for engine, dict, dictc and core were added late in this iteration, covering the helpers listed under Unit Tests; gaps are listed there.

**Deviations from plan:**
- `rpy-broker/src/section.rs`: the layer section is now created with the default security, written through the creator's handle, and only then given the read-only DACL with `SetKernelObjectSecurity`. Creating it with the restricted DACL in place failed intermittently with `ERROR_ACCESS_DENIED` (reported as E-06 at `rpy_broker::start`) in about half of parallel broker starts. Without any DACL the failure disappeared, and `c47_section_is_read_only` (which needs the DACL) was the only failure in that trial, so the DACL is still applied. Three consecutive broker runs after the change passed 29 of 29.
- `rpy-engine/src/engine.rs`: the candidate display is now built per run of consecutive lexicon words (converted together, so a phrase such as 头发 converts as one unit), with literal segments passed through unchanged. This follows C-19 (each candidate's display is the converter's output for its simplified text, literal segments are not converted). Committed selections still concatenate each segment's displayed text (C-14, INV-18).
- Clippy-driven edits: `nonexact_count` merged its two identical branches into one `||` condition with the same semantics; `display_text` uses a let-chain; `Cand` is returned directly; `learn` uses an explicit `if`; `rpy-dict/src/store.rs` uses `sort_by_key(Reverse)`; `rpy-broker/src/main.rs` has a `ParsedArgs` type alias; `rpy-tip` has a `ClickHandler` type alias and `broker_link::user_layer` uses `as_ref()?`.
- `rpy-broker/src/service.rs`: daily backup before every store write (C-33), `backed_up_day` state.
- `rpy-ctl/src/main.rs`: `export` and `import` file arguments parsed as a single file (fixes the "unexpected argument" failures).
- Root `Cargo.toml` is unchanged. Cargo's two warnings for unused workspace dependencies (`thiserror`, `embed-resource`) remain; I did not remove declared dependencies without a decision.

**Flagged for Auditor (Claude):**
1. **Suspected acceptance test defect (Reviewer re-baseline).** `tests/acceptance/tests/engine_properties.rs`, `inv07_inv18_just_learned_goes_first`, assertion at line 263 (`INV-18: learn text is the Simplified source of the commit`). It requires `converter.to_traditional(learn.text) == commit`. C-14 defines the commit as the concatenated displayed texts of the selected segments, and the learn text as the concatenated Simplified texts. When a converter phrase spans a segment boundary, the two differ: segments 头 and 发 are displayed as 頭 and 發 (commit 頭發), while the phrase 头发 converts to 頭髮 for the learn text. The property test finds this with random selections (proptest, no persistence), so it fails intermittently. Minimal reported input: `toufa`, Traditional commit. The assertion at line 176 (INV-07, retype) depends on the same expectation. Clauses: INV-18, C-14, C-19.
2. **Harness defect (Reviewer re-baseline).** `tests/acceptance/src/win.rs`, `RawPipe::open`: the reader thread uses `try_clone()` of the synchronous pipe handle. After the reader re-arms its blocking `ReadFile`, a write on the other duplicate of the same file object waits behind it, so the second frame sent after a reply never leaves the client. Confirmed with broker-side traces: the server sends Welcome, then receives nothing. Affects `c49_e18_learn_rate_limit`, `e19_bad_set_script_value` and `e19_garbage_frame_disconnects` (each sends a frame after Welcome). These three were not run; I used `--skip` to get the rest of the results. Suggested fix: a separate `CreateFile` handle for reads, or overlapped I/O.
3. **Environment blocker, not a code failure.** `tests/acceptance/tests/isolation.rs`: `inv11_no_network_crates_in_broker` and `inv17_engine_and_dict_have_no_windows_dependency_with_all_features` run `cargo tree --offline`, which needs `rsqlite-vfs 0.2.0` (through `sqlite-wasm-rs 0.6.3`, present in `Cargo.lock`). That crate is not in the offline cache (only `rsqlite-vfs-0.1.1.crate` is). Plain `cargo tree -p rpy-broker --offline` works. I did not change `Cargo.lock`. The INV-11 and INV-17 checks need a network-enabled run or a populated cache.
4. **Broker tests that were intermittent.** `c39_existing_config_is_never_rewritten`, `c40_state_survives_broker_restart` and `c53_config_error_reported` failed with E-06 at start under parallel load. The cause was the section DACL (item in Deviations). Please review `rpy-broker/src/section.rs`, the only security-sensitive change in this iteration.
5. **Test ordering.** The broker acceptance binary, when run with the three hung tests included, leaves a hung process; I stopped it with taskkill (my own process).
6. **Not implemented in this iteration (blocks the checkboxes above):** licence files and NOTICE; the CI placeholders in `.github/workflows/sdlc-ci.yml`; the WiX installer (C-84 to C-88, E-28); the branding icon resource (C-55, icon index 0); UIA provider (C-76); UIElement protocol (C-67); compartment sinks (C-64); INV-16 input-scope detection (a security-relevant gap); accent colour (built-in default); display attribute provider (host default underline).
7. **Linker notices.** `LNK4104` for `DllCanUnloadNow`, `DllGetClassObject`, `DllRegisterServer` and `DllUnregisterServer` ("should be PRIVATE") on the `rpy-tip` cdylib. These are linker messages, not clippy findings, and are left as they are.
8. **Dependencies.** `memmap2` 0.9.12 and `xxhash-rust` 0.8.21 were added to `Cargo.lock`; both appear in the design's B.1 stack table. The `thiserror` and `embed-resource` workspace declarations are unused.
9. **Unit test coverage is partial** for engine (key state machine, punctuation), dictionary (converter matching, user store, recovery), dict compiler (Rime reading derivation in `build_rime`), core (config, state, policy, placement, framing) and broker (generation publishing). Acceptance tests cover these behaviours, but the unit-test rule is not met for them.
10. **Debug output.** The `eprintln!` and `println!` calls that remain are `rpy-ctl` command output and the broker's start-failure message on stderr. No typed text is logged.

### Iteration 2 — 2026-12-05 21:17
**Triggered by:** re-baseline `ccfb990` (defects A and B from iteration 1) and an incomplete handoff from iteration 1. This is an orchestrator re-invocation, not a rejection; no `coder_feedback.md` was present. Checkpoint `0f6d680` is recorded in Coder Checkpoints.

**Done in this iteration (in priority order from the orchestrator):**
1. INV-16 input-scope detection (`input_scope.rs`, `host.rs` `scope_kind`): read in a read-only edit session through `ITfContext::GetAppProperty` and `ITfReadOnlyProperty`; `IS_PASSWORD`, `IS_NUMERIC_PASSWORD`, `IS_NUMERIC_PIN`, `IS_ALPHANUMERIC_PIN`, `IS_ALPHANUMERIC_PIN_SET` map to Password or Pin; `IS_PRIVATE` maps to Private. The policy is refreshed on focus and on the first key decision.
2. TIP behaviour: UIElement protocol (`ui_element.rs`, C-67), compartment sinks for keyboard open/close and input mode (`compartment.rs`, C-64), UIA provider (`uia.rs`, C-76; `WM_GETOBJECT` in `window.rs`), display attribute provider (`display.rs`, `GUID_PROP_ATTRIBUTE`), Windows accent colour (`accent.rs`, C-41/C-74; default `#0067C0`), branding icon at index 0 (`build.rs`, C-55, Q-08 placeholder).
3. Licence files: see the licence item above. Root and `licenses/` copies exist. The GPL-3.0 text is not available offline and is not reproduced from memory; `licenses/GPL-3.0-MISSING.txt` says how to add it.
4. WiX installer: drafted in `installer/RustPinyin.wxs` (per-machine x64, versioned DLL folder, C-85 ACL for the AppContainer SIDs, HKLM Run, regsvr32 registration and unregistration, enable action), `installer/build-msi.ps1` (input checks, GPL presence check, `dotnet tool run wix`, optional `signtool` with SHA-256 and RFC 3161 timestamp only when `RPY_SIGN_CERT_THUMBPRINT` is set, SHA-256 file) and `.config/dotnet-tools.json` (WiX 7.0.1). Not built: no WiX toolchain offline.
5. CI: `.github/workflows/sdlc-ci.yml` (see the CI item above).
6. Unit tests: `rpy-engine/tests/key_state.rs` (29), `rpy-dict/tests/converter.rs` (13), `rpy-dict/tests/store.rs` (21, feature `store`), `rpy-dictc/src/derivation_tests.rs` (5), `rpy-core/tests/core_units.rs` (40), `rpy-core/tests/style.rs` (6), `rpy-broker/src/service_tests.rs` (8, Windows). Totals: 209 non-acceptance unit tests pass.
7. Cleanup: `LNK4104` is fixed by a generated module definition file (`rpy_tip.def`, four exports) passed with `/DEF`; `cargo clippy` is clean; the Cargo.lock diff against HEAD is empty; the public signatures of `rpy-engine`, `rpy-dict` and `rpy-core` were compared with design.md A.1 and match.

**Verification (final, after the last edit):**
- `cargo fmt --all -- --check`: exit 0.
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: exit 0.
- `cargo test --workspace --exclude rpy-acceptance --exclude rpy-smoke --offline`: 209 passed, 0 failed (broker 18, core 55, ctl 4, dict 40, dictc 14, engine 47, rpy-tip 31).
- `cargo build --release --workspace --offline`: exit 0. `rpy-dictc` data regenerated with the CI commands (`system.rpylex`: 278,913 entries; `s2t.rpyconv`: 49,285 phrases and 4,012 characters).
- `cargo test -p rpy-acceptance --release --offline` with `RPY_SYSTEM_LEXICON` and `RPY_S2T_CONVERTER` set to `target\rpy-data`: 296 passed, 0 failed, 0 ignored. Not elevated.
- `cargo test -p rpy-acceptance --offline` (debug): 295 passed, 0 failed, 1 ignored (C-24, release only).
- `cargo test -p rpy-smoke --no-run --offline`: builds. Not run.
- `git status --short -- tests/acceptance`: empty. The acceptance directory is unchanged from `ccfb990`.

**Assumptions made:**
- The re-baselined suite (`ccfb990`) is the locked suite. Defect A (INV-18) and defect B (`RawPipe` deadlock) were fixed in the suite, and I did not touch it.
- An unreadable input scope is an ordinary field (no scope kinds). Design treats a context whose scope cannot be read as ordinary; I followed that. See Flagged item 1.
- The Rime essay derivation (C-28) drops words whose reading is not settled. In this build 193,065 essay-only words were dropped and 44 dict lines were skipped for syllables outside the inventory; both counts are printed by `rpy-dictc` at build time.
- Broker unit tests run one at a time (`service_tests.rs` holds a process-wide lock per test). `section.rs` documents intermittent section creation failures, and this avoids concurrent opens inside the test process.
- The `DictErrorKind` variants used only by the `store` feature are allowed to be dead when that feature is off (`#[cfg_attr(not(feature = "store"), allow(dead_code))]`). They are still constructed in the store build.

**Deviations from plan:**
- `embed-resource` is not used. It needs `vswhom` and `winreg`, which are not in the offline cache. `rpy-tip/build.rs` calls `rc.exe` directly (`RC_EXE` or the newest Windows Kits x64 `rc.exe`). The declaration stays in the root `Cargo.toml`, and cargo reports it as unused (one of the two manifest warnings).
- `thiserror` is not used. Design B.1 names it for the error types, but the five error types have closed `code()` methods with manual `Display` and `Error` impls that produce the same `E-nn: detail` text. Deriving `thiserror` would restructure private error state in five crates, which I did not do this iteration. The declaration stays and cargo reports it as unused.
- The candidate window is drawn with GDI (`window.rs`). Design B.1 names Direct2D and DirectWrite. This is a stack deviation I did not resolve, and I am reporting it for the orchestrator to route back.
- UIA `GetPageIndex` reports a single page.
- `CreateInstance` on the class factory is now wrapped in `com_guard`. An earlier background edit that was meant to do this did not land; I made the change directly in this iteration.
- `rpy-dictc`: the Rime derivation is extracted into `fn rime_entries(...)`, which `build_rime` calls. Behaviour is unchanged (the derivation tests and the regenerated data cover it).
- `cargo fmt --all` was applied to the workspace (formatting only).

**Flagged for Auditor:**
1. **INV-16 fail-open when a scope cannot be read.** If `read_scopes` fails, the context gets no scope kinds and the host policy treats it as an ordinary field. A password field in an application whose scope cannot be read therefore gets composition, learning and broker access as ordinary text. Please confirm with the design whether this should be fail-closed for an unreadable scope. Review `crates/rpy-tip/src/input_scope.rs`.
2. **Scope refresh timing.** The scope is read on focus events and on the first key decision. A context whose scope changes without a focus change is not re-read until one of those happens.
3. **Runtime TSF behaviour is not verified.** This environment has no Windows TSF host. Please check in the Phase 4 manual checks (B.7a) and review the `unsafe` blocks in `ui_element.rs`, `uia.rs`, `display.rs`, `input_scope.rs` and `compartment.rs`: compartment advise through `ITfSource`, scope read through `ITfReadOnlyProperty::GetValue`, `GUID_PROP_ATTRIBUTE` rendering, `BeginUIElement` with `pbShow` FALSE (the host draws the list), and UIA events raised only when `UiaClientsAreListening`.
4. **B.7a (b) coverage.** Every COM method in `rpy-tip` is wrapped: `service.rs` (18 methods, `guard` or `com_guard`), `uia.rs` (27, `com_guard`), `ui_element.rs` (12), `display.rs` (9), `edit.rs` (`DoEditSession`), `factory.rs` (`CreateInstance` and `LockServer`). The four DLL exports use `ffi_guard`. The Auditor should check this list against the code.
5. **Intermittent section creation (`rpy-broker/src/section.rs`).** Iteration 1 recorded E-06 at broker start under parallel load. The production path is serialised by the service mutex. The broker unit tests are now serialised as well. Please review whether the section DACL sequence needs more than the comment in `section.rs` says.
6. **Rime derivation counts.** 193,065 essay-only words are dropped by C-28 because their readings are not settled, out of the essay list. This matches the rule as implemented, but the Auditor should judge whether the count is acceptable for M1.
7. **GPL-3.0 text.** `licenses/GPL-3.0.txt` is missing. `installer/build-msi.ps1` refuses to build until it is added. The LGPL-3.0 and Apache texts were written in iteration 1 and were not re-verified against upstream offline.
8. **WiX installer is untested.** The registration sequence (`RegisterTip` with `regsvr32`, the `EnableIme` custom action, and the `UnregisterTip` order before file removal) is drafted and unvalidated. The `Wix4UtilCA_X64` `WixQuietExec64` pattern needs checking with WiX 7.0.1.
9. **Stack deviation.** Candidate window GDI versus Direct2D and DirectWrite (B.1). Route back.
10. **Background shell.** A background command from the earlier context (`bifvfxby0`, the factory wrap) was still listed as running. Its edit did not land, and I did not restart it. Please check that nothing else edits `factory.rs`.

**Files created in this iteration:** `crates/rpy-engine/tests/key_state.rs`, `crates/rpy-dict/tests/converter.rs`, `crates/rpy-dict/tests/store.rs`, `crates/rpy-core/tests/core_units.rs`, `crates/rpy-core/tests/style.rs`, `crates/rpy-broker/src/service_tests.rs`, plus the iteration 1 files (`crates/rpy-tip/src/{accent,compartment,display,input_scope,ui_element,uia}.rs`, `crates/rpy-tip/build.rs`, `crates/rpy-dictc/src/derivation_tests.rs`, `installer/`, `licenses/`, `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, `.config/dotnet-tools.json`).

**Files modified in this iteration:** `crates/rpy-broker/src/service.rs` (test module declaration), `crates/rpy-dict/src/lib.rs` (`dead_code` allowance), `crates/rpy-tip/src/input_scope.rs` (tail expression, clippy), `crates/rpy-tip/src/factory.rs` (`CreateInstance` wrapped in `com_guard`), `task.md`. Plus formatting-only changes across the workspace from `cargo fmt --all`.

**Files deleted:** none.

### Iteration 3 — 2026-12-06 00:23
**Triggered by:** initial invocation of this round (orchestrator, checkpoint `b8e5b03`; design.md revision 4 approved 2026-12-05, re-baselined at `cbf1144`). This is not a rejection; no `coder_feedback.md` was present.

**Done in this iteration (in the orchestrator's order):**
1. **C-93 and INV-20.** `scopes_from_query` is implemented in `rpy-core` (the stub signature and derives are unchanged; the `#[allow(unused_variables)]` on the stub is removed). `Read` gives one kind per value: 31 and 63 Password, 64 to 66 Pin, 61 Private, every other value Other. `NotSet` gives an empty list. `Failed` gives `[Private]`. Unit tests: `crates/rpy-core/tests/scope_units.rs` (9).
2. **TIP scope read (C-58).** `crates/rpy-tip/src/input_scope.rs` reads the context into a `Found` (values, not set, or failed) and maps it with `scopes_from_query`. The read is `Failed` when the edit session is refused, `GetAppProperty` fails, `GetValue` fails, the value is not VT_UNKNOWN, the `ITfInputScope` cast fails, or `GetInputScopes` fails. It is `NotSet` when the value is empty. Before this round every failure became an empty list (an ordinary field). The TIP-local `scope_kind` mapping in `host.rs` is removed. `host.rs` tests now check that a failed read reaches the policy as Private (no learning, `Connect`) and that a Password read turns composition off.
3. **Direct2D and DirectWrite candidate window.** New `crates/rpy-tip/src/render.rs`:
   - a Direct2D DC render target (96 DPI, `B8G8R8A8_UNORM`, premultiplied) bound to a 32-bit top-down DIB;
   - DirectWrite text formats and layouts for measuring and drawing, with grayscale text antialiasing;
   - a rounded background, a border, an optional shadow, the highlight, labels at `label_size_ratio`, candidate text, and the paging arrows;
   - presentation with `UpdateLayeredWindow` (`ULW_ALPHA`, `AC_SRC_ALPHA`).
   `window.rs` keeps the layered never-activated popup, hit testing, the click and wheel handling, the UIA snapshot, WinEvents, and `show`/`hide`. The GDI drawing and the colour-key path (`SetLayeredWindowAttributes`) are removed. The `rpy-tip` feature list gains the five `Win32_Graphics_*` features from B.1 and `Foundation_Numerics`.
4. **Device loss (C-78, E-25).** Any failing render or measure call drops the `Renderer` (factories and surfaces), recreates it, and retries once. A second failure makes `show` return `None`, which the service already reports as E-25. The window is hidden and inline composition continues. No drawing path panics: every D2D and DirectWrite call returns `Result`, and `EndDraw` runs even when the drawing failed.
5. **DPI (C-73).** The drawing DPI is the DPI of the monitor that holds the resolved caret (`GetDpiForMonitor`, `MDT_EFFECTIVE_DPI`). It falls back to `GetDpiForWindow`, then 96.
6. **Manifests.** `thiserror` and `embed-resource` are removed from the root `Cargo.toml`. `cargo check --locked --offline --workspace` passes, `Cargo.lock` has no diff, and cargo prints no manifest warnings.
7. **`build.rs` (B.1 revision 4).** `rc.exe` from Windows SDK 10.0.26100.0 is preferred. If that SDK is absent, the newest installed `rc.exe` is used and a `cargo:warning` names it. The script now also compiles a VERSIONINFO resource (B.1 says "version info"). Unit tests: `version_quad` and `version_resource` (2).
8. **Signature diff (A.1, A.5, A.6).** `rpy-tip` and `rpy-broker` compared with the baseline stubs at `a8927d9` (see the checklist item). Result: no signature, field, derive or `code()` mismatch. The additions are listed under Deviations and Flagged.
9. **Installer and CI.** `installer/build-msi.ps1`: GPL placeholder references removed, `licenses\GPL-3.0.txt` added to the required inputs, and `dotnet tool run wix -- eula accept wix7` run before the build (see Flagged). `.github/workflows/sdlc-ci.yml` gains an `installer` job on `windows-2025`, after `lint-test`, that installs .NET 8 and 10, builds the release binaries and the data, runs `build-msi.ps1`, and uploads the MSI and its `.sha256` as the artifact `RustPinyin-msi`. `NOTICE` and `licenses/NOTICE` now refer to the official `licenses/GPL-3.0.txt`.
10. **Unit tests added.** `rpy-core/tests/scope_units.rs` (9). `rpy-tip` render tests (6): colour conversion, translucent alpha, DIP conversion, rounded rectangles, a real Direct2D paint that reads the premultiplied pixels back (transparent corner, opaque white background), and DIB reuse for the same size. `rpy-tip` window plan tests (4): one row with a next arrow, height scaling with DPI, the widths kept. `rpy-tip` host tests (2, replacing the scope mapping test). `build.rs` tests (2).

**Verification (final, after the last edit):**
- `cargo fmt --all --check`: exit 0.
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: exit 0, no warnings.
- `cargo build --release --workspace --offline`: exit 0, no warnings (no linker warnings either).
- `cargo check --locked --offline --workspace`: exit 0.
- Unit tests, `cargo test --workspace --exclude rpy-acceptance --exclude rpy-smoke --offline`: 227 passed, 0 failed.
- Acceptance, debug, not elevated, `cargo test -p rpy-acceptance --offline`: 305 passed, 0 failed, 1 ignored (C-24, release only). The earlier red run had 9 failures, all in the revision 4 tests, and these now pass.
- Acceptance, release, not elevated, with `RPY_SYSTEM_LEXICON=target\rpy-data\system.rpylex` and `RPY_S2T_CONVERTER=target\rpy-data\s2t.rpyconv`: 306 passed, 0 failed, 0 ignored. C-24 runs and passes.
- Smoke package: `cargo test -p rpy-smoke --no-run --offline` builds. Not run.
- `git status --short tests/acceptance`: empty. `git diff cbf1144 -- tests/acceptance`: empty.

**Assumptions made:**
- A failed `GetAppProperty` call is `Failed` (private, composes, no learning). A property that is present but empty is `NotSet`. I did not hard-code a TSF "no property" HRESULT, because `TF_E_NOPROP` is not in the pinned `windows` 0.101.0 and I could not confirm its value offline. See Flagged item 1.
- A property value that is not VT_UNKNOWN is `Failed`. The design lists no case for it, and `Failed` is the conservative choice.
- An empty `GetInputScopes` list is `Read(&[])`, which gives an empty list (an ordinary field), as C-93 says.
- DirectWrite's locale is `zh-TW` for the JhengHei family and `zh-CN` otherwise. A null locale gave `E_INVALIDARG` in the first test run, so a real name is required. The design does not name a locale.
- The DPI for drawing is that of the monitor holding the resolved caret (C-73 reads "the monitor the window is on").
- `activate()` still passes an empty scope list. No context exists yet, which is the same as `NotSet`. The first focus change reads the real scope.

**Deviations from plan:**
- **Shadow.** `CS_DROPSHADOW` is removed from the window class. Per-pixel-alpha contents do not take the class shadow, so C-41's "subtle shadow" is drawn inside the row: a 1 DIP translucent black offset under the background (`shadow = true`). The window size is unchanged.
- **Label size.** Labels are now drawn at `label_size_ratio` (0.85 times the text size), as C-41 says. The GDI version drew labels at the full size. This is a visible change to the look, and the Auditor should check it against C-41.
- **Colour key.** No `SetLayeredWindowAttributes` and no colour key. The corners are transparent through the DIB's alpha.
- **Show sequence.** `UpdateLayeredWindow` sets the content and position, and `SetWindowPos(HWND_TOPMOST, SWP_NOACTIVATE | SWP_SHOWWINDOW)` shows the window at that position.
- **`build.rs`.** The SDK pin and the VERSIONINFO resource are added (see item 7). The fallback to the newest SDK is a deviation from the pin; it is announced by a build warning.
- **`thiserror` in the lock.** It stays in `Cargo.lock` only as a transitive dependency of the pinned `rusqlite`, through `sqlite-wasm-rs` and `rsqlite-vfs`. B.1 allows transitive dependencies. Removing it would change `rusqlite`.

**Flagged for Auditor:**
1. **Underspecified clause, C-93 / C-58 (design defect candidate, not structural).** C-93 says `NotSet` means "the context has no input-scope property". It also says `Failed` covers "getting the property ... returned an error". The clause does not say which TSF result a context without the property produces: an error from `GetAppProperty`, or an empty `VT_EMPTY` value. I implemented an error as `Failed`. If the host reports an absent property as an error, every ordinary field becomes `[Private]`. Such fields then compose but never learn, so J-03 (learning) fails on staging. The Phase 4 manual check should confirm that learning works in Notepad. The orchestrator may want C-93 to name the TSF result that means "no property". I did not work around it.
2. **Live behaviour not verified.** This environment has no TSF host and no display device. Verified here: the renderer's Direct2D output (the offscreen DIB readback test), the scope mapping, and the scope read paths (by review). Not verified: `UpdateLayeredWindow` in a real host, the visual result, the device-loss recovery path (only by review: `window.rs` `render_op`, `render.rs` `Renderer`), and the `GetInputScopes` path in a real TSF context.
3. **Review points for C-41 and C-74.** Label size now 0.85 times the text (item 2 of the deviations). Shadow drawn inside the row (item 1). Please check both against C-41 with the Phase 4 visual check.
4. **`registration_plan` availability.** The stub is unconditional. The function is now `#[cfg(windows)]`, because its category GUIDs come from the `windows` crate. The only acceptance test that calls it, `tests/acceptance/tests/tip.rs`, is `#![cfg(windows)]`, so the acceptance suite is unaffected. The non-Windows `rpy-tip` has no `registration_plan`.
5. **Public additions.** `rpy-tip` adds public modules `data`, `host`, `keymap` and `layout`, and the constant `PROFILE_DESCRIPTION`. `rpy-broker` adds `BrokerHandle::wait` and a crate-private `BrokerError::new`. These are extra public helpers, which A.1 allows. The `BrokerError` fields are private, as A.5 allows.
6. **CI pins (rule breach until fixed).** `actions/setup-dotnet@v4` and `actions/upload-artifact@v4` are not pinned to commit SHAs, which `sdlc-ci.yml` requires for third-party actions. The Coder has no network access to resolve the SHAs. The workflow carries `TODO(pin)` comments. The orchestrator or Publisher must pin both before the first CI run. The .NET versions `8.0.x` and `10.0.x` are chosen without checking WiX 7.0.1's runtime requirement.
7. **WiX EULA command (unverified).** `dotnet tool run wix -- eula accept wix7` is my recollection of WiX's licence-acceptance command for version 7. I could not check it offline. A non-zero exit only prints a warning. If acceptance is still needed, the next `wix build` stops with the reason.
8. **MSI not built.** No WiX toolchain offline (expected, B.8). The MSI, its registration sequence and the `.wxs` remain untested (carried over from Iteration 2, item 8).
9. **`thiserror` in `Cargo.lock`.** The root manifest no longer declares it. The lock keeps it as a transitive dependency of `rusqlite` (`rsqlite-vfs` to `sqlite-wasm-rs`), which B.1 allows. The Auditor should confirm that is acceptable under "removed from `Cargo.lock`".
10. **Render device loss and E-25.** `show` returns `None` only after two failed attempts. It also returns `None` when the renderer cannot be created. Both reach the existing E-25 queue in `service.rs`.
11. **Stale notes.** The Iteration 2 note "the candidate window is drawn with GDI" and its flagged item 9 (stack deviation) are resolved by this iteration. They stay as written, because the audit trail must not be edited.

**Files created:** `crates/rpy-tip/src/render.rs`, `crates/rpy-core/tests/scope_units.rs`.

**Files modified:** `Cargo.toml` (root, `thiserror` and `embed-resource` removed), `crates/rpy-core/src/lib.rs` (`scopes_from_query`), `crates/rpy-tip/Cargo.toml` (features), `crates/rpy-tip/build.rs` (SDK pin, VERSIONINFO, tests), `crates/rpy-tip/src/{host.rs,input_scope.rs,lib.rs,window.rs}`, `installer/build-msi.ps1`, `NOTICE`, `licenses/NOTICE`, `.github/workflows/sdlc-ci.yml`, `task.md`.

**Files deleted:** none by this invocation. The orchestrator removed `licenses/GPL-3.0-MISSING.txt` before it started, and I did not touch it.

### Iteration 4 — 2026-12-06 00:58
**Triggered by:** `coder_feedback.md` from the Auditor (rejection 1 of 3; checkpoint `4550518`, recorded in Coder Checkpoints). Every blocking item (1 to 8) is resolved. The Recommended items are handled as listed below. The Auditor's file and its "Before handoff" list were followed.

**Resolution of each feedback item:**
1. **C-93 `NotSet` for an unsupported property (blocking, fixed).** `crates/rpy-tip/src/input_scope.rs`: a pure helper `classify_property` maps the `GetAppProperty` result. `Ok` continues the read. `Err` with a success code (`Error::empty()` for a null object, or S_FALSE) is `NotSet`. `Err` with a failing code is `Failed`. `value_is_empty` treats VT_NULL like VT_EMPTY (`NotSet`). `Failed` stays for a failed `GetValue`, the `ITfInputScope` cast and `GetInputScopes`. The module doc says that S_FALSE means NotSet. Unit tests (`input_scope.rs`, 9): `Error::empty()` → NotSet, `Error::from(S_FALSE)` → NotSet, `E_FAIL` → Failed, `E_INVALIDARG` → Failed, `Ok` → continue, VT_EMPTY and VT_NULL are empty and VT_UNKNOWN is not.
2. **Refused scope-read session latched `Failed` (fixed).** `read_scopes` returns `Option<Vec<ScopeKind>>`. `None` means `edit::run` returned an error, so the host refused the session. `map_read(ran, outcome)` is the pure mapping. In `service.rs`, `scope_decision` maps `None` to `ScopeDecision::KeepStale`. `refresh_policy` then sets `policy_stale = true` and returns, keeping the previous policy. The next key re-reads, and a stale policy eats no key (`test_key`, `key_down`). A session that ran but whose read failed is still `Failed` (`Private`). Tests: `input_scope.rs` (`refused_session_gives_no_scopes`, `failed_read_is_private`, `session_without_outcome_is_failed`, `not_set_is_an_ordinary_field`, `password_value_is_password`); `service.rs` (`a_refused_scope_read_keeps_the_policy_stale`, `a_read_that_ran_applies_its_scopes`).
3. **Section-name collision (blocking, fixed).** `crates/rpy-broker/src/section.rs`:
   - `name_for(pid, generation)` uses a process-wide `AtomicU64` sequence, with the `Local\rpy-layer-` prefix kept. The nanosecond clock is gone.
   - `create` returns `Result<isize, CreateError>`. `CreateError::{NameInUse, Failed}`, both with `code()` = E-06.
   - Collision is detected in two ways. (a) `GetLastError() == ERROR_ALREADY_EXISTS` after `CreateFileMappingW`: the handle is closed and nothing is written. (b) `CreateFileMappingW` fails with `ERROR_ACCESS_DENIED`. This is the case the new unit test showed: when the name exists and the existing object's DACL does not allow the full open, the call fails before the `ERROR_ALREADY_EXISTS` path. This is also a collision, so it maps to `NameInUse`.
   - `service.rs` `create_layer` retries with a new name up to `LAYER_NAME_ATTEMPTS` = 3 times, then returns E-06. `publish` calls it.
   - The read-only DACL is now passed in `SECURITY_ATTRIBUTES` at creation. `SetKernelObjectSecurity` is removed. It is not kept, because the post-write restriction was only a workaround for the collision and no run needed it (see Verification).
   - Recommended: the size is split into high and low DWORDs with `u32::try_from`, so no `as` truncation remains. The SDDL gains the `OW` ACE `(A;;0x0004;;;OW)`.
   - Unit tests (`section.rs`, 4): names are unique in the process, a second create of the same name returns `NameInUse`, a colliding create leaves the first section's bytes intact (read back), and the error code is E-06.
4. **Unguarded `wnd_proc` and click handler (blocking, fixed).** `crates/rpy-tip/src/window.rs`: `contain(f, on_panic)` runs `catch_unwind`. `wnd_proc` runs the old body, now `handle_message`, inside `contain`, with `DefWindowProcW` as the fallback. `crates/rpy-tip/src/service.rs`: `on_click` runs `click` under `guard`, so a panic poisons the instance (E-24). The closure in `activate` calls `on_click`. The UIA `Select` path reaches the same closure through `fire`. Tests: `window.rs` (`contain_returns_the_value_when_nothing_panics`, `contain_gives_the_fallback_when_the_body_panics`, `a_panicking_click_handler_does_not_unwind_through_the_window_procedure`, which drives `fire` inside `contain`); `service.rs` (`a_panic_on_the_click_path_poisons_the_instance_and_is_contained`, `a_normal_click_path_result_is_passed_through_and_does_not_poison`).
5. **C-65 IPC budget (blocking, fixed).** `crates/rpy-tip/src/broker_link.rs`:
   - `IpcBudget` (pure arithmetic over `now_ms`): `start`, `starting_at`, and `request_timeout(now, max)`, which returns `min(max, left)` and `None` when less than `MIN_REQUEST_MS` (5) is left. `KEY_PRESS_BUDGET_MS` = 45.
   - One budget is created per key press at `key_down`, `key_up` and `click`. The script-toggle and compartment-sink entry points create their own. The budget is passed to `ensure`, `user_layer`, both `flush` calls and `deliver`. `FLUSH_BUDGET` is removed.
   - `ensure` checks the budget before `RetryGate::should_try`, because `should_try` uses up the retry slot when it answers true.
   - When no time is left, `user_layer` returns the cached layer and stays stale, so the next key fetches it. `prepare_broker` therefore does not drop the user layer.
   - Tests (`broker_link.rs`, 7): the full maximum is given when there is room, the time left is given when that is less, no request starts below the minimum, `connect + layer + flushes` never exceed the budget (timeouts `[20, 20, 5]` in the worst-case sequence), the budget is below 50 ms, a fresh budget, and a budget without a connection does nothing.
6. **`PIPE_REJECT_REMOTE_CLIENTS` (fixed).** `crates/rpy-broker/src/server.rs` `create_instance`: the flag is in `dwPipeMode`, so it applies to the first instance and every later one (both go through `create_instance`). No unit test: it is a pipe-mode flag, covered by the broker acceptance runs (see the flagged list).
7. **`SECURITY_IDENTIFICATION` on the client open (fixed).** `crates/rpy-core/src/ipc.rs` `connect_windows`: `.security_qos_flags(windows::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION.0)` through `std::os::windows::fs::OpenOptionsExt`. No unit test (see the flagged list).
8. **`Diag.code` sanitised (fixed).** `crates/rpy-broker/src/rules.rs` `loggable_code`: only `E-` plus exactly two digits in E-01..E-30 is logged, anything else as `invalid`. `service.rs` `Request::Diag` logs `code={loggable_code} count=...`. The reply stays `Response::Ok`. Tests: `rules.rs` (`a11_ids_are_logged_as_they_are`, `ids_outside_the_taxonomy_are_logged_as_invalid` with 14 bad cases, `free_text_with_a_newline_is_never_passed_through`); `service_tests.rs` (`a_diag_code_with_free_text_and_a_newline_is_logged_as_invalid`: the canary and `forged` are absent and exactly one new line is added with `code=invalid count=2`; `a_diag_with_an_a11_id_is_logged_with_the_id`).

**Recommended items:**
- `crates/rpy-ctl/src/main.rs`: `LoadLibraryW("input.dll")` is now `LoadLibraryExW(..., None, LOAD_LIBRARY_SEARCH_SYSTEM32)`. Done.
- `section.rs` size truncation: done (see item 3).
- `section.rs` SDDL `OW` ACE: done (see item 3).
- `window.rs` `show` DPI context: **not done**. Running the geometry and present calls in the per-monitor-v2 thread context needs a DPI-unaware host on a scaled monitor to verify. This environment has none. It stays a Phase 4 manual check, as the Auditor allowed.

**Verification (final, after the last edit):**
- `cargo fmt --all --check`: exit 0.
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: exit 0, no warnings.
- `cargo check --locked --offline --workspace`: exit 0.
- Unit tests, `cargo test --workspace --exclude rpy-acceptance --exclude rpy-smoke --offline`: 260 passed, 0 failed (rpy-broker 27, rpy-core 64, rpy-ctl 4, rpy-dict 40, rpy-dictc 14, rpy-engine 47, rpy-tip 64).
- Acceptance, debug, not elevated, default parallelism, five runs in a row: 305 passed, 0 failed, 1 ignored (C-24, release only) in each run.
- Broker binary, `cargo test -p rpy-acceptance --offline --test broker`, debug, ten runs in a row: 32 passed, 0 failed in every run.
- Broker binary, `--release` with `RPY_SYSTEM_LEXICON` and `RPY_S2T_CONVERTER` set, ten runs in a row: 32 passed, 0 failed in every run.
- Acceptance, release, real data, full suite: 306 passed, 0 failed, 0 ignored.
- `cargo test -p rpy-smoke --no-run --offline`: builds. The smoke suite was not run.
- `git status --short tests/acceptance`: empty. `git diff cbf1144 -- tests/acceptance`: empty.
- Not run elevated.

**Assumptions made:**
- `CreateFileMappingW` failing with `ERROR_ACCESS_DENIED` is a name collision, not a permissions defect. The name is always generated by the broker, so the only way to reach this error is a name already taken by another object.
- A session that the host accepts but whose `DoEditSession` panics (caught by `com_guard`, which returns E_FAIL) reaches `read_scopes` as an `Err`. It is treated as refused: the policy stays stale, and the next key tries again.
- `IpcBudget` relies on the B.7a premise that `Client::connect` and `Client::request` do not block beyond their timeouts.

**Deviations from plan:**
- `section::create` returns `CreateError`, and `section::name_for` takes `(pid, generation)`. Both are internal to `rpy-broker`, and the public surface is unchanged.
- `SetKernelObjectSecurity` is removed (item 3). The acceptance runs show no ACCESS_DENIED failure without it.
- `read_scopes` returns `Option<Vec<ScopeKind>>` (item 2). It is internal to `rpy-tip`.
- The budget is also created at the script-toggle and compartment-sink entry points (item 5). Each is its own key press.

**Flagged for Auditor:**
1. **Items 6 and 7 have no unit test.** Both are a flag on a Win32 open or pipe mode, and neither is observable from Rust without a live pipe. Please check them by reading `server.rs` `create_instance` and `ipc.rs` `connect_windows`.
2. **Item 7 relies on std's `security_qos_flags` behaviour.** I expect std to set `SECURITY_SQOS_PRESENT` itself when the flags are non-zero. I could not confirm this here, because `rust-src` is not installed in the toolchain. Please confirm it against the std source for 1.100.1 (`sys/fs/windows.rs`). If std does not set it, the flag has no effect.
3. **Item 4: the click path is tested through `guard`, not through `on_click` itself.** `on_click` needs a live session and context to reach a panic. Its panic path is the same `guard` code that the tests cover.
4. **Item 4: the `wnd_proc` fallback does not poison the instance.** `window.rs` has no access to `Core`. A panic in a paint or UIA message is contained and the default procedure runs, but the instance is not reset. The click path, the one the Auditor named, does poison.
5. **Item 5: two blocking points remain outside the budget.** `poll_notification` calls `read_frame(None)`, which returns at once with fewer than 4 bytes but then reads the rest of a frame untimed. This is safe only while the broker writes whole frames in one `WriteFile`. `ConnectOrLaunch` spawns the broker process on the UI thread. That is a process launch, not IPC, so it is outside C-65, and it was not changed here.
6. **Item 3: the read-only DACL is set at creation, with no restrict step after it.** Both collision paths (`ERROR_ALREADY_EXISTS` and `ERROR_ACCESS_DENIED`) are covered by the unit tests. The broker acceptance binary passed 20 of 20 runs (10 debug, 10 release with real data) with the new code. Please check the security reasoning in the `section.rs` comments.
7. **Recommended DPI item not done** (see the recommended list). Phase 4 manual check.
8. **No new dependency was added.** The C-93 underspecification from iteration 3 (Flagged item 1) is unchanged, and the Coder did not decide it.

**Files created:** none.

**Files modified:** `crates/rpy-tip/src/input_scope.rs`, `crates/rpy-tip/src/service.rs`, `crates/rpy-tip/src/window.rs`, `crates/rpy-tip/src/broker_link.rs`, `crates/rpy-broker/src/section.rs`, `crates/rpy-broker/src/service.rs`, `crates/rpy-broker/src/service_tests.rs`, `crates/rpy-broker/src/rules.rs`, `crates/rpy-broker/src/server.rs`, `crates/rpy-core/src/ipc.rs`, `crates/rpy-ctl/src/main.rs`, `task.md`. Formatting changes from `cargo fmt --all` are inside these files only.

**Files deleted:** `coder_feedback.md` (the Auditor's rejection file, deleted once its blocking items 1 to 8 were resolved, as the Coder rules require. The Recommended DPI item is recorded above as not done).

### Iteration 5 — 2026-12-06 10:41
**Triggered by:** CI failure on PR #1 (rejection 2 of 3): the `installer` job, step "Build the MSI (WiX 7.0.1, dotnet tool)", `wix build` error WIX0230 at `installer/RustPinyin.wxs(45)` (`InstallFolderAcl`, `Guid="*"` with a CreateFolder keypath). Checkpoint `701251b` is recorded in Coder checkpoints. No `coder_feedback.md` existed. No WiX toolset, .NET package cache or network is available here, so nothing was built. Every item below was found by reading the sources against WiX 4+ conventions (the `v4/wxs` namespace used by WiX 7), not by running WiX.

**Problems found and fixed (`installer/RustPinyin.wxs` unless noted):**
1. **WIX0230 (the reported error).** `InstallFolderAcl` had `Guid="*"` with a CreateFolder keypath. Fixed GUID `9999210B-ACEC-49FE-8E1A-A3A970B5C1AC`.
2. **Other automatic GUIDs.** The file-keyed and registry-keyed components also had `Guid="*"`. WiX 7 accepts those, but a build-time GUID changes on every build. All 16 components now have fixed GUIDs (checked: 16 unique, none is `*`).
3. **`Permission User="S-1-15-2-1"`.** The core `Permission` element writes LockPermissions, which takes account names, not SIDs. Replaced with `util:PermissionEx Sddl="D:(A;OICI;GRGX;;;S-1-15-2-1)(A;OICI;GRGX;;;S-1-15-2-2)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464)"`. C-85 meaning: Read and Execute for the two AppContainer SIDs, inherited by files and folders (OICI). The SDDL is not protected (no `P`), so the Program Files inherited ACEs still apply. The explicit SYSTEM, Administrators and TrustedInstaller Full Control ACEs repeat what is inherited, so the result is the same whether Windows Installer merges the entries or replaces the DACL.
4. **`[SystemFolder64]` is not a standard MSI property.** It is now `[System64Folder]` in `RegisterTipCmd` and `UnregisterTipCmd`. Without this, the regsvr32 path would expand to an empty string.
5. **SetProperty Ids did not match their custom actions.** `RegisterTipCmd`, `UnregisterTipCmd` and `EnableImeCmd` fed `RegisterTip`, `UnregisterTip` and `EnableIme`. Windows Installer takes the data of a deferred custom action from the property with the same name, so the actions would have run with empty data. Each SetProperty Id now equals the Id of the custom action it feeds.
6. **Duplicate Ids.** `RpyTipDll`, `SystemLexicon`, `S2TConverter`, `LicMit`, `LicApache`, `LicNotice`, `LicGpl`, `RimeLgpl`, `RimeYaml`, `RimeEssay`, `RimeSources` and `OpenCCLicence` were used for both a Component and its File. The File Ids now have a `File` suffix.
7. **`ComponentGroup/@Directory` relied on.** Each Component now names its own `Directory`.
8. **Util namespace and extension.** `util:PermissionEx` and the `Wix4UtilCA_X64` binary come from the Util extension. Added `xmlns:util="http://wixtoolset.org/schemas/v4/wxs/util"`. `installer/build-msi.ps1` now passes `-ext "WixToolset.Util.wixext/7.0.1"` (same version as the pinned toolset).
9. **Preprocessor guards.** `BinDir`, `DataDir` and `RepoDir` have `<?ifndef?>`/`<?error?>` guards like `Version`.
10. **`installer/build-msi.ps1`:** `Resolve-Path` returned a PathInfo object. It is now `(Resolve-Path ...).Path`.

**Checked and left unchanged:** `Launch` with `VersionNT64 AND WindowsBuild >= 22000`; `MajorUpgrade` with `Schedule="afterInstallInitialize"`; `Package` attributes (`Scope`, `InstallerVersion="500"`, `Language="2052"`, `UpgradeCode` format); `StandardDirectory Id="ProgramFiles64Folder"`; the Run key `RegistryValue` (the value is the KeyPath); the `InstallExecuteSequence` order (UnregisterTip before RemoveFiles only when REMOVE=ALL and not an upgrade; RegisterTip after InstallFiles; EnableIme after RegisterTip). Every bracketed property (`INSTALLFOLDER`, `TipVersionFolder`, `System64Folder`) is defined. Every source file the `.wxs` names exists on disk. `rpy-ctl` has the `enable` subcommand that `EnableIme` runs. `Cargo.toml` `version = "0.1.0"` is a valid MSI version.

**Unsure whether WiX 7 accepts (read these against the next CI log):**
- `util:PermissionEx` with `Sddl` under `CreateFolder`. I believe the element is in the Util extension (namespace `v4/wxs/util`), but I could not check it. If the next error is "unexpected element PermissionEx", WiX 7 has it in the core namespace and the prefix must change.
- The `Launch` element name for a package launch condition (WiX 4+ uses `Launch`).
- A SetProperty with the same Id as a CustomAction (`RegisterTip`, `UnregisterTip`, `EnableIme`). It is the usual pattern for deferred data. If WiX reports a duplicate identifier, the data property needs another name.
- `-ext WixToolset.Util.wixext/7.0.1`: assumes the extension version matches the toolset version. If the restore fails, the error names the package.
- `dotnet tool run wix -- eula accept wix7` and the `--` before `build`. Both are unchanged from iteration 3. A non-zero EULA exit only prints a warning; `--` could be passed to WiX as an argument.
- Runtime, not build: `EnableIme` is deferred with `Impersonate="yes"`, which I read as running as the installing user. The Windows Installer rule for deferred actions and impersonation is not verified here. If the profile is not enabled after install, look here first.
- Runtime, not build: whether `LockPermissionsEx` merges or replaces the DACL. The explicit SY, BA and TrustedInstaller ACEs make both cases give the C-85 result.

**Flagged for Auditor:**
- Content gap, not changed. C-84 lists "the OpenCC Apache-2.0 text and NOTICE". The repository has `licenses/opencc/LICENSE-APACHE-2.0` (installed) and `data/sources/opencc/LICENSE` (the same text), but no OpenCC NOTICE file. The installer does not invent one.
- The SDDL includes the TrustedInstaller SID `S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464` (`NT SERVICE\TrustedInstaller`). I wrote it from memory and could not check it offline.
- Dependency note: the Util extension (`WixToolset.Util.wixext`) is new in the build command. It is a WiX extension of the pinned toolset, not a separate tool. The earlier draft already used `Wix4UtilCA_X64`, which comes from that extension, so the design already depends on it. The orchestrator should confirm this reading of the "no new dependencies" rule.
- `.config/dotnet-tools.json` and the `installer` job in `.github/workflows/sdlc-ci.yml` did not change.

**Verification:**
- XML is well-formed (parsed). 16 components, 0 automatic GUIDs, 0 duplicate GUIDs. The Id scan shows only intended repeats (ComponentGroupRef and ComponentRef reuse the group and component Ids; SetProperty and CustomAction share the Id of each deferred action).
- `cargo fmt --all --check`: exit 0. `cargo clippy --workspace --all-targets --offline -- -D warnings`: exit 0. No Rust was changed, so the unit and acceptance suites were not rerun.
- `git status`: only `installer/RustPinyin.wxs`, `installer/build-msi.ps1` and `task.md` changed. Nothing under `tests/acceptance/`.

**Confidence that `wix build` passes on the next CI run:** low to moderate (about 40%). WIX0230 is fixed and the structure is cleaner. The most likely remaining failures are the PermissionEx namespace and the SetProperty/CustomAction Id pattern. Either would show as one error at the first CI run, naming the element.

**Files created:** none. **Files modified:** `installer/RustPinyin.wxs`, `installer/build-msi.ps1`, `task.md` (this block only). **Files deleted:** none.

### Iteration 6 — 2026-12-06 10:47
**Triggered by:** `coder_feedback.md` from the Auditor (rejection 3 of 3, the last full round; checkpoint `03b7494`, recorded in Coder checkpoints). The single blocking item is resolved. The non-blocking item (the OpenCC NOTICE wording) needs no action this round and was not touched. No NOTICE file was created.

**Resolution of each feedback item:**
1. **Blocking, `installer/RustPinyin.wxs`: `util:PermissionEx` has no `Sddl` attribute (fixed).** The element in `InstallFolderAcl`/`CreateFolder` is now the core `<PermissionEx Sddl="...">` in the default `http://wixtoolset.org/schemas/v4/wxs` namespace. It writes the `MsiLockPermissionsEx` table (Windows Installer 5.0; the package already has `InstallerVersion="500"`). It has no `Id`, because WiX did not ask for one. The SDDL string is unchanged: a grep for the full string finds exactly one match, and the string is byte-identical to the Iteration 5 value.
2. **`xmlns:util` (fixed).** It had no other use: the only `util:` element was the one replaced. The `Wix4UtilCA_X64` references are `BinaryRef` strings, not namespace uses, so the namespace declaration is removed. The root element is `<Wix xmlns="http://wixtoolset.org/schemas/v4/wxs">`.
3. **`-ext "WixToolset.Util.wixext/7.0.1"` (kept).** `installer/build-msi.ps1` line 53 is unchanged. The extension is still needed for the `Wix4UtilCA_X64` binary used by `RegisterTip`, `UnregisterTip` and `EnableIme`.
4. **Comments (fixed).** `RustPinyin.wxs` line 5 no longer says the Util extension provides PermissionEx. The C-85 comment above `InstallFolderAcl` now says that the core `PermissionEx` takes the SDDL and that Windows Installer writes it to `MsiLockPermissionsEx`. `build-msi.ps1` line 50 no longer names `util:PermissionEx`. The SDDL meaning (C-85) is unchanged, and the new sentence is a comment only.
5. **Iteration 6 block (this block) and deletion of `coder_feedback.md`.** The feedback file was deleted once its blocking item was resolved. It existed before this invocation and it names itself, so the deletion is allowed. It is recorded here as required.

**Deviations from plan:** none. The only addition beyond the feedback list is the one-sentence comment in the C-85 block, which the feedback asked for under item 3 ("the header comments ... so they no longer say the extension provides PermissionEx" and "the ACE is written by Windows Installer's `MsiLockPermissionsEx`").

**Verification:**
- The `.wxs` is well-formed XML. It was parsed with the .NET `XmlDocument` (`[xml]`). The root is `Wix` in the `http://wixtoolset.org/schemas/v4/wxs` namespace, and the document contains one `PermissionEx` element.
- `git status` shows only `installer/RustPinyin.wxs`, `installer/build-msi.ps1` and `task.md` changed, plus the deleted `coder_feedback.md`. No `*.rs`, `*.toml` or `Cargo.lock` file changed, and nothing under `tests/acceptance/` or `.github/` changed.
- `cargo fmt --all -- --check`: exit 0.
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: exit 0, no warnings. No Rust was changed, so the unit and acceptance suites were not rerun.
- WiX was not run. No WiX toolchain is available offline, and the MSI is built in CI only (B.8, revision 4).

**Assumptions made:**
- The core `PermissionEx` element is a valid child of `CreateFolder` in the WiX 7.0.1 v4 schema. I believe it is (the core `CreateFolder` takes `Permission` and `PermissionEx` children), but I could not check the schema offline.
- A `PermissionEx` with no `Id` is valid, because the feedback said to add an `Id` only if WiX asks for one.

**Flagged for Auditor:**
1. **The core `PermissionEx` under `CreateFolder` is not yet built.** If the next `installer` job fails on this element, the first thing to check is the parent element, `CreateFolder`, and the namespace of `PermissionEx`. The change itself is small: one element name and one namespace prefix.
2. **The Iteration 5 notes still say `util:PermissionEx`.** They are the audit trail and stay as written. This block supersedes them for the element.
3. **Unchanged open items from Iteration 5.** The TrustedInstaller SID in the SDDL is still written from memory and could not be checked offline. Whether `MsiLockPermissionsEx` merges or replaces the DACL at install time is a runtime question. The explicit SY, BA and TrustedInstaller ACEs make both cases give the C-85 result.

**Files created:** none. **Files modified:** `installer/RustPinyin.wxs`, `installer/build-msi.ps1`, `task.md` (this block only). **Files deleted:** `coder_feedback.md` (the Auditor's rejection file, deleted once its single blocking item was resolved, as the Coder rules require).

### Iteration 7 — 2026-12-06 12:05
**Triggered by:** the orchestrator, invocation 7 (no `coder_feedback.md` existed). It followed CI failure WIX0144 on PR #1 (`wix.exe : error WIX0144: The extension 'WixToolset.Util.wixext/7.0.1' could not be found`). The user approved this round past the rejection limit, accepted the WiX 7 OSMF EULA for this non-commercial open-source project, and asked for a local MSI build with the same script CI runs. Checkpoint `af2a45f` (recorded in Coder checkpoints). Unlike Iterations 5 and 6, WiX ran on this PC, so every item below was checked by building and reading the MSI tables.

**Environment:** .NET SDK 11.0.100 at `C:\Program Files\dotnet\dotnet.exe` (put on PATH for the session). WiX 7.0.1 restored by `dotnet tool restore`. Runtimes: Microsoft.NETCore.App 10.0.12 and 11.0.0. The WiX tool targets `net8.0` with `rollForward: Major` (read from the NuGet package `wix/7.0.1` runtimeconfig), so it runs on the .NET 8 or 10 runtime that `sdlc-ci.yml` installs. No network was used.

**Commands and output summary (all run from the worktree root):**
1. `dotnet tool restore` → `Tool 'wix' (version '7.0.1') was restored`, `Restore was successful.`
2. `dotnet tool run wix -- --version` → `7.0.1+642f1a0`.
3. `dotnet tool run wix -- eula accept wix7` → exit 0, no output.
4. `dotnet tool run wix -- extension add -g WixToolset.Util.wixext/7.0.1` → exit 0 (already in the global cache, so idempotent). `dotnet tool run wix -- extension list -g` → `WixToolset.Util.wixext 7.0.1`.
5. `cargo build --release --workspace` → `Finished release profile` (no rebuild needed; cached).
6. `cargo run --release -p rpy-dictc -- rime --dict data/sources/rime-luna-pinyin/luna_pinyin.dict.yaml --essay data/sources/rime-essay/essay.txt --out target/rpy-data/system.rpylex --source "rime-luna-pinyin@84685a7 + rime-essay@d95eeae"` → `wrote 278913 entries to target/rpy-data/system.rpylex; skipped 44 dict lines with a syllable outside the inventory; dropped 193065 essay-only words whose reading is not settled`. Exit 0. (The skip and drop counts are the converter's documented behaviour; they were not changed.)
7. `cargo run --release -p rpy-dictc -- opencc --phrases data/sources/opencc/STPhrases.txt --chars data/sources/opencc/STCharacters.txt --out target/rpy-data/s2t.rpyconv --source "OpenCC@f850085"` → `wrote 49285 phrases and 4012 characters to target/rpy-data/s2t.rpyconv`. Exit 0.
8. `powershell.exe -NoProfile -ExecutionPolicy Bypass -File installer\build-msi.ps1` (Windows PowerShell 5.1; `pwsh` is not installed here):
   - Run 1: the `wix extension add` step passed, the EULA step passed, and `wix build` failed with `RustPinyin.wxs(64) : error WIX0267: Found orphaned Component 'InstallFolderAcl'`. Fixed (item 2 below).
   - Run 2: `No signing certificate configured: the MSI stays unsigned (C-88).` / `Built ...\target\installer\RustPinyin-0.1.0-x64.msi`. Exit 0, no WiX warnings.
   - Run 3 (final, same script, used for the hash below): same output, exit 0. This confirms the extension and EULA steps are idempotent.
9. `dotnet tool run wix -- msi decompile -o <scratchpad>\decompiled.wxs target\installer\RustPinyin-0.1.0-x64.msi` → exit 0; 108 lines.
10. Read-only inspection with the `WindowsInstaller.Installer` COM object, `OpenDatabase(path, 0)` (read-only mode, nothing installed).

**Result:**
- MSI: `target\installer\RustPinyin-0.1.0-x64.msi`, **8,933,376 bytes**, **SHA-256 `4f74125a408199b57d96297557bfbb9522dd209dcd4feb355adfa190889d6aa1`** (final build; `RustPinyin-0.1.0-x64.msi.sha256` contains the same hash and name). The `.wixpdb` is also in `target\installer` and is not part of the CI upload.
- The MSI is not signed (C-88). It was not installed on this machine.

**Changes this iteration:**
1. **`installer/build-msi.ps1` (CI fix).** Added `dotnet tool run wix -- extension add -g "WixToolset.Util.wixext/7.0.1"` before `wix build`, with a `throw` on a non-zero exit. The comment explains that WiX 4+ resolves `-ext Name/version` only from the global cache. The EULA step is unchanged (`wix eula accept wix7`; a failure is still a warning). The `--` separator works as written: `dotnet tool run` consumes it (`dotnet tool run wix --version` and `dotnet tool run wix -- --version` both print the version, and `dotnet tool run wix -- build --help` shows the build help). It was kept, not changed.
2. **`installer/RustPinyin.wxs` (WIX0267).** `InstallFolderAcl` had no parent feature. Added `<ComponentRef Id="InstallFolderAcl" />` to `Feature Id="Main"`. No other source change except the header comment at the top, which said the MSI was not built offline; it now says it is built by CI and locally with the same script. The SDDL, the install layout and every GUID are unchanged.
3. **`.github/workflows/sdlc-ci.yml`: not changed.** The extension step lives in `build-msi.ps1`, which the `installer` job already runs, so the job needs no new step. The `.NET` setup (8.0.x and 10.0.x) covers the runtime WiX needs. No action SHA was touched.
4. **No Rust changed.** `cargo fmt --all --check` → exit 0. `cargo clippy --workspace --all-targets -- -D warnings` → exit 0, no warnings. The unit and acceptance suites were not rerun, because no Rust changed and the instruction was to rerun them only if Rust changed. The smoke suite was not run.
5. **Files created:** none in the repository. Scratchpad only: the build logs, `inspect-msi.ps1` (a read-only COM inspection script), `msi-tables.txt` and `decompiled.wxs`. **Files deleted:** none. **Files modified:** `installer/build-msi.ps1`, `installer/RustPinyin.wxs`, `task.md` (this block only).

**MSI tables and structure (read-only, from the COM inspection and the decompile):**
- **LockPermissionsEx.** `MsiLockPermissionsEx` has one row: `LockObject` `INSTALLFOLDER`, `Table` `CreateFolder`, component `InstallFolderAcl`, and the SDDL `D:(A;OICI;GRGX;;;S-1-15-2-1)(A;OICI;GRGX;;;S-1-15-2-2)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464)`. This is the string in the `.wxs`. The TrustedInstaller SID was checked on this PC with a local `NTAccount.Translate` (no network): `NT SERVICE\TrustedInstaller` = `S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464`. That closes the Iteration 5 and 6 "from memory" flag for the TrustedInstaller SID. The AppContainer SIDs `S-1-15-2-1` and `S-1-15-2-2` are the documented well-known values and were not translated.
- **Custom actions (type bits from the CustomAction table):**
  - `SetRegisterTip` (type 51, property set) → `RegisterTip` = `"[System64Folder]regsvr32.exe" /s "[TipVersionFolder]rpy_tip.dll"`. `RegisterTip` (type 3073: DLL in Binary, deferred, no impersonate, Return check) → `Wix4UtilCA_X64` / `WixQuietExec64`.
  - `SetUnregisterTip` → `UnregisterTip` = `"[System64Folder]regsvr32.exe" /s /u "[TipVersionFolder]rpy_tip.dll"`. `UnregisterTip` (type 3137: deferred, no impersonate, Return ignore).
  - `SetEnableIme` → `EnableIme` = `"[INSTALLFOLDER]rpy-ctl.exe" enable`. `EnableIme` (type 1089: deferred, impersonation allowed, which is the default bit, Return ignore).
- **InstallExecuteSequence.** `SetUnregisterTip` 3498 → `UnregisterTip` 3499 (condition `REMOVE="ALL" AND NOT UPGRADINGPRODUCTCODE`) → `RemoveFiles` 3500. `SetRegisterTip` 4001 → `RegisterTip` 4002 (condition `NOT REMOVE`), after `InstallFiles` 4000 and before `InstallFinalize` 6600. `SetEnableIme` 4003 → `EnableIme` 4004 (condition `NOT REMOVE AND ENABLE_FOR_USER = 1`). `RemoveExistingProducts` is at 1501, after `InstallInitialize` 1500.
- **Run key.** `BrokerRunKey`: HKLM, `Software\Microsoft\Windows\CurrentVersion\Run`, name `RustPinyinBroker`, value `"[INSTALLFOLDER]rpy-broker.exe"` (quoted), KeyPath.
- **Licence files (all present, in `FeatureComponents` of `Main`).** `licenses\LICENSE-MIT`, `licenses\LICENSE-APACHE`, `licenses\NOTICE`, `licenses\GPL-3.0.txt`, `licenses\rime\LICENSE-LGPL-3.0`, `licenses\opencc\LICENSE-APACHE-2.0`, plus the Rime sources `licenses\rime\luna_pinyin.dict.yaml`, `licenses\rime\essay.txt` and `licenses\rime\SOURCES.toml`.
- **Versioned TIP folder.** `TipVersionFolder` = `bin\0.1.0`, so `rpy_tip.dll` (2,756,608 bytes) is installed at `INSTALLFOLDER\bin\0.1.0\rpy_tip.dll` (C-87).
- **Other files.** `rpy-broker.exe` (2,534,400 bytes) and `rpy-ctl.exe` (2,340,864 bytes) in `INSTALLFOLDER`; `data\system.rpylex` (8,214,250 bytes) and `data\s2t.rpyconv` (1,192,709 bytes). The `Binary` table holds `Wix4UtilCA_X64`. The `LaunchCondition` rows are `VersionNT64 AND WindowsBuild >= 22000` and the downgrade check. The `Upgrade` table has the `UpgradeCode` `{88C338F3-1FAF-4733-BD88-34636F91EAF2}`.

**Deviations from plan:** none in the design. The `ProductCode` is generated for each build (WiX default `Package Id="*"`; this build is `{4670AB5A-8114-468B-A870-3E7B51294235}`, the earlier local build `{18D5A46F-E55F-44E0-86C4-804AAEBFA0BB}`). That is normal for a MajorUpgrade package, which is keyed on the `UpgradeCode`. It also means the MSI bytes and the SHA-256 change on every build, so the release SHA is only meaningful for the build that is uploaded. I did not pin the ProductCode, because the design does not specify it and pinning would be a product decision.

**Assumptions made:**
- The decompile reports `MajorUpgrade Schedule="afterInstallFinalize"`, but the source says `afterInstallInitialize`. The MSI table is the authority: `RemoveExistingProducts` is at sequence 1501 (after `InstallInitialize`), which is what `afterInstallInitialize` produces. I read the decompile label as a decompiler quirk.
- The `WindowsInstaller` COM inspection, the decompile and the Windows PowerShell 5.1 run are enough to show the tables. They do not show runtime behaviour.

**Could not verify without installing (not done, as instructed):**
- That `regsvr32` registration and unregistration run successfully, and that the COM registration points to `bin\0.1.0\rpy_tip.dll`.
- That `EnableIme` runs as the installing user and that `rpy-ctl enable` succeeds there. The `Impersonate` default is set in the table, but the runtime behaviour is not checked.
- That `InstallFolderAcl` is applied to `INSTALLFOLDER` at install time, and that the files inherit it (`icacls` after install). That also covers the merge-or-replace question from Iteration 5.
- The upgrade path (`RemoveExistingProducts`, `UnregisterTip` being skipped on upgrade, the old DLL folder removal, C-87) and uninstall (C-86).
- The package in a Windows 11 VM with a non-admin AppContainer host.
- The `pwsh` (PowerShell 7) run used by the CI runner. Only Windows PowerShell 5.1 was run here.

**Flagged for Auditor:**
1. `installer/build-msi.ps1` now runs `extension add -g` on every build. On this PC it is a no-op. On CI it downloads the Util extension from NuGet, so the CI job needs network access to NuGet. That is already true for `dotnet tool restore`.
2. The `ProductCode` changes on each build (see Deviations). The SHA-256 is per build.
3. The `.wixpdb` is written to `target\installer` beside the MSI. The CI upload (`target/installer/*.msi` and `*.msi.sha256`) does not include it.
4. The `EULA` step only warns on failure. The `extension add` and `wix build` steps throw.

**Confidence that the CI `installer` job now passes:** high for the WiX steps, because the same script ran here to a complete build with the same WiX version and the same extension version. The CI-only differences are the PowerShell version (7 on the runner, 5.1 here), the NuGet download for the extension, and the EULA acceptance on a fresh profile.

### Iteration 8 — 2026-12-06 12:30
**Triggered by:** `coder_feedback.md` from the Auditor (re-check of invocation 7, checkpoint `af2a45f`; verdict FAIL, one blocking finding). Checkpoint `de36820` is recorded in Coder checkpoints. The user approved round 8 past the rejection limit ("Approve round 8"), and asked to stay with WiX.

**Resolution of the blocking finding (C-84, E-28):** `msiexec` reports `WindowsBuild` = 9600 on Windows 10 and 11, so `WindowsBuild >= 22000` was always false. The Auditor's probe (`probe.log`, Iteration 7 feedback) shows this.
1. **`installer/RustPinyin.wxs`: the build number comes from the registry.** A `Property Id="RPY_OSBUILD" Secure="yes"` holds a `RegistrySearch` (`RPY_OSBUILD_Search`): `Root="HKLM"`, `Key="SOFTWARE\Microsoft\Windows NT\CurrentVersion"`, `Name="CurrentBuildNumber"`, `Type="raw"`, `Bitness="always64"`. The raw REG_SZ value is a string.
2. **The launch condition is `VersionNT64 AND RPY_OSBUILD >= 22000`.** The literal 22000, `VersionNT64` and the E-28 message are kept. The smoke test (`smoke.rs:549`) still finds "22000" and "VersionNT64" in the LaunchCondition table.
3. **Numeric comparison (checked by probe, not assumed).** The string `"9600"` is false against 22000, so the comparison is numeric and not lexical. Windows Installer compares it as a number here.
4. **Advisory (optional, done):** `ENABLE_FOR_USER` is `Secure="yes"`. The SecureCustomProperties row is now `ENABLE_FOR_USER;RPY_OSBUILD;WIX_DOWNGRADE_DETECTED;WIX_UPGRADE_DETECTED`.

**Build (`installer/build-msi.ps1`, WiX 7.0.1, run from the worktree with `C:\Program Files\dotnet` first on PATH):** exit 0, no warnings or errors in the log (0 matches for warning/error). Built `target\installer\RustPinyin-0.1.0-x64.msi`, 8,933,376 bytes. The MSI was built twice: once before a comment-only edit, and once more from the final source. The final MSI is the one reported.
- Tables (read-only COM `OpenDatabase`, nothing installed): `AppSearch` row `RPY_OSBUILD | RPY_OSBUILD_Search` (sequence 50 in `InstallExecuteSequence` and `InstallUISequence`). `LaunchConditions` is at sequence 100 in both. `RegLocator`: `RPY_OSBUILD_Search | 2 | SOFTWARE\Microsoft\Windows NT\CurrentVersion | CurrentBuildNumber | 18` (2 = HKLM, 18 = raw value with the 64-bit flag). `LaunchCondition`: `VersionNT64 AND RPY_OSBUILD >= 22000`, with the E-28 message.

**Probe evidence (throwaway MSIs in `C:\Users\hebe1\AppData\Local\Temp\claude\s\617783499962\scratchpad\probe8\`; nothing installed; the real RustPinyin MSI was never run):**
- Probe design. The LaunchCondition table is stored sorted by condition text, so a stopper row `0` always fires first and hides the real condition. Two rows were therefore used, A = the real condition and B = `NOT (VersionNT64 AND RPY_OSBUILD >= 22000)`. Exactly one of them fails whatever the order. A failing means the condition is false, and B failing means it is true. The first two probe attempts, with a `0` stopper, were discarded for this reason.
- `probe_real.msi` (same RegistrySearch as the real package) under `msiexec /i ... /qn /l*v`, log `v2_real.log`: `AppSearch` logs `PROPERTY CHANGE: Adding RPY_OSBUILD property. Its value is '26300'`. The log then shows `PROBE RESULT: real condition TRUE (row B), LaunchConditions passed, stopping deliberately. RPY_OSBUILD=26300 VersionNT64=603 WindowsBuild=9600` and `Action ended ... LaunchConditions. Return value 3`. Result: the condition is TRUE on this PC (Windows 11 build 26300). `msiexec` returned 1603, which is the expected result of the deliberate stop.
- `probe_fake.msi` (same condition; `RPY_OSBUILD` given on the command line, no RegistrySearch), logs `v2_fake_<value>.log`:
  - 19045: row A FALSE (`PROBE RESULT: real condition FALSE (row A)`), LaunchConditions return 3.
  - 9600: FALSE (a lexical comparison would give TRUE).
  - 21999: FALSE.
  - 22000: TRUE (row B).
- Probe product check (`check-products.ps1`, COM `ProductInfo` and the Uninstall keys in HKLM, WOW6432Node and HKCU): NONE. No probe product and no RustPinyin product is registered.

**Verification:**
- `cargo fmt --all --check`: exit 0.
- `cargo clippy --workspace --all-targets --offline -- -D warnings`: exit 0, no warnings.
- No Rust was changed, so the unit and acceptance suites were not rerun. `tests/acceptance` is unchanged (`git status` shows only `installer/RustPinyin.wxs`, `task.md` and the deleted `coder_feedback.md`).
- MSI SHA-256 (`certutil -hashfile`, same as `RustPinyin-0.1.0-x64.msi.sha256`): `9c4fe8bc9f4f418ce73198855f5deffe4347e66ed4333caf2ca092ec7b88333a`.

**Assumptions made:**
- The Windows Installer rule for comparing a string with an integer literal is numeric when both sides are integers. The probes confirm it for the values tested (19045, 9600, 21999, 22000, 26300).
- The `NOT (...)` complement row is an accurate stand-in for the real condition's truth value. Row A is the real condition verbatim.

**Deviations from plan:**
- No probe stopper with a fixed row order (see the probe design above). The first two probe builds were not used as evidence.

**Flagged for Auditor:**
1. The probes test the same expression as the real package, but not a real Windows 10 host. The Windows 10 and 11 build numbers are 19045 (Windows 10 22H2) and 22000 and above (Windows 11). Only the build 26300 read was taken from this PC. The fake values stand in for Windows 10.
2. The MSI bytes and SHA-256 change on every build (per-build ProductCode, Iteration 7). The SHA above is for the MSI built at 12:24 from the final source.
3. The real MSI was not run, and nothing was installed. Installing it on a Windows 10 or 11 VM is still a Phase 4 check.
4. `coder_feedback.md` existed before this invocation and names itself, so deleting it is allowed. It is deleted at the end of this round.

**Files created:** none in the repository. Scratchpad only: the probe WXS and MSI files, the logs, `run-probe.ps1`, `inspect8*.ps1`, `check-products.ps1`. **Files modified:** `installer/RustPinyin.wxs`, `task.md` (this block only). **Files deleted:** `coder_feedback.md` (the Auditor's feedback file, deleted once resolved).

### Iteration 9 — 2026-12-08 18:10
**Triggered by:** initial invocation of the Fix path (Coder step), not a `coder_feedback.md`. The fix note was approved by the user ("Approve fix note"). Checkpoint `0fb536d`, fix baseline `3337bd4`. No `coder_feedback.md` existed at the start of this invocation.

**Red before the change:** `cargo test -p rpy-acceptance --test install_acl` at the checkpoint. `c85_c84_install_folder_sddl_grants_users_read` FAILED with "no inherited (OI CI) Allow Read & Execute ACE for BUILTIN\Users (BU)". `c85_sddl_rule_accepts_fix_note_sddl_and_rejects_reported_one` passed (it tests the rule itself). `c85_built_msi_lock_permissions_grant_users_read` is ignored unless `RPY_SMOKE_MSI` is set.

**Changes:**
1. `installer/RustPinyin.wxs`, `InstallFolderAcl`: the SDDL is now `D:(A;OICI;GRGX;;;BU)(A;OICI;GRGX;;;S-1-15-2-1)(A;OICI;GRGX;;;S-1-15-2-2)(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464)`, as fix_note.md §3. The only new ACE is BU, and the other five are unchanged and in the same order. The comment above the component is corrected: Windows Installer replaces the DACL (it does not merge), so every grant must be listed, and BU is the grant lost unless it is listed. The old "merge or replace gives the same result" claim is removed.
2. `.github/workflows/sdlc-ci.yml`, `installer` job: one new step, "Check the built MSI's install folder ACL (C-85, CI only)", placed after "Build the MSI" and before "Upload the MSI". It is `shell: pwsh`. It requires exactly one `target/installer/RustPinyin-*.msi`, sets `RPY_SMOKE_MSI` to its full path, runs `cargo test -p rpy-acceptance --test install_acl -- --ignored`, and throws if the exit code is non-zero. No action SHA changed and no other step changed. The file keeps its CRLF line endings (all 181 lines).
3. No files were created or deleted in the repository.

**Build:** `installer/build-msi.ps1` was run from the worktree with `C:\Program Files\dotnet` prepended to PATH. It ran under Windows PowerShell 5.1 because pwsh 7 is not installed on this PC (CI uses pwsh 7). Exit 0, with "Built ...\target\installer\RustPinyin-0.1.0-x64.msi". The log is `C:\Users\hebe1\AppData\Local\Temp\claude\s\617783499962\scratchpad\build-msi-fix.log`. No Rust source changed in this iteration. `cargo build --release --workspace` was run first and was up to date. The `target/rpy-data` files were reused from the 2026-12-06 build, since the vendored sources are unchanged.

**New MSI:** `E:\Project\RustPinyin\.claude\worktrees\m1-pinyin-ime\target\installer\RustPinyin-0.1.0-x64.msi`, 8,933,376 bytes. SHA-256 `2fca80258fdfa0dd1a6bfd07af831cc04422b4a1caa381b448edfd21700f6168` (certutil, matches the `.sha256` file written by the script).

**Test results (nothing installed; no msiexec; smoke suite not run):**
- `install_acl` portable: 2 passed, 0 failed, 1 ignored (the CI-only test). The rule test and `c85_c84_install_folder_sddl_grants_users_read` both pass.
- `install_acl` CI-only with `RPY_SMOKE_MSI` set to the new MSI: `c85_built_msi_lock_permissions_grant_users_read` passes.
- Full debug acceptance, `cargo test -p rpy-acceptance`: 307 passed, 0 failed, 2 ignored (`engine_latency` C-24, release only; the CI-only MSI test).
- Unit tests, `cargo test --workspace --exclude rpy-acceptance --exclude rpy-smoke`: every crate passes, 0 failed.
- `cargo fmt --all --check`: exit 0.
- `cargo clippy --workspace --all-targets -- -D warnings`: exit 0, zero warning or error lines in the log.

**Assumptions made:**
- The `installer` job already has a Rust toolchain. Its `cargo build --release` step runs before the new step, and rustup installs the toolchain pinned in `rust-toolchain.toml` on first use, as in the other jobs.
- `build-msi.ps1` behaves the same under Windows PowerShell 5.1 and pwsh 7. It uses only basic cmdlets, and the build succeeded under 5.1.

**Deviations from plan:**
- The task's scope item ("the diff stays within `installer/RustPinyin.wxs`") is not met as written. The CI step was requested in the orchestrator's instructions, and it is what fix_note.md §6 test 2 needs. fix_note.md §4 said the CI workflow does not change. I followed the orchestrator's instruction, left that scope item unticked, and left the decision to the Auditor.

**Flagged for Auditor:**
1. Scope (see Deviations). The diff touches `.github/workflows/sdlc-ci.yml` (one step) and `task.md`. The Auditor should decide whether to accept the step or ask for the fix note to be amended.
2. The CI step has not run on GitHub Actions. It was run locally with the same command and the same `RPY_SMOKE_MSI` value. The YAML was checked by reading it, not parsed by a tool, because PyYAML is not installed here. Check the first CI run of the `installer` job.
3. The MSI was built locally under Windows PowerShell 5.1. The CI build (pwsh 7) will produce a different MSI and SHA-256, since WiX gives each build its own ProductCode. The SHA above is for the local build only.
4. The MSI keeps ProductVersion 0.1.0, as fix_note.md §3 requires. A same-version install over the broken 0.1.0 is blocked by MajorUpgrade, so the user must uninstall 0.1.0 first. That is an installer behaviour check for Phase 4 and was not tested here.
5. The non-elevated smoke test `c84_j01_standard_user_can_use_install` and the rest of the smoke suite were not run, as instructed. They are Phase 4 items.

**Files created:** none in the repository. Scratchpad only: `build-msi-fix.log` and `clippy-fix.log`.
**Files modified:** `installer/RustPinyin.wxs` (SDDL and comment), `.github/workflows/sdlc-ci.yml` (one step), `task.md` (ticks in the Fix section and this block).
**Files deleted:** none.

### Iteration 10 — 2026-12-09 17:03
**Triggered by:** initial invocation of the Fix path (Coder step) for "candidate window after a DLL reload", not a `coder_feedback.md`. Checkpoint `c173e4f`; fix baseline `913ad5b`; fix note approved by the user ("Approve fix note"). The session was interrupted by a network drop; it was resumed after a check of the working tree, and the edits were intact.

**Done (fix_note.md §4 items 1 to 4, §6 seam):**
- Item 1 (class name and window creation): `window.rs` `wide()` now appends the NUL (fix_note.md §11). The class name is held in a `LazyLock`, and the name stays `RustPinyin.CandidateWindow`.
- Item 2 (class removed on unload): `lib.rs` adds the module entry point `DllMain`. On `DLL_PROCESS_DETACH` with a null `lpReserved` it calls `window::unregister_class`, which removes the class. The class is also removed before each registration in a load (fix §3.2), so a stale class at the same base cannot block a reload.
- Item 3 (`DllCanUnloadNow` tells the truth): `register.rs` adds an `Alive` guard. Every COM object type holds one: `TextService` (its manual counter is replaced), `ClassFactory`, `KeySink`, `ThreadSink`, `CompSink`, `CompartmentSink`, `CandidateList`, `Info`, `Enumerator` (and its `Clone` copy), `EditSession`, `ListProvider`, `ItemProvider`. `LockServer(TRUE/FALSE)` is counted, saturating at zero. Candidate windows are counted at WM_NCCREATE and uncounted at WM_NCDESTROY, so a window that cannot be destroyed keeps the DLL loaded. `DllCanUnloadNow` returns S_FALSE when any of these is non-zero (`register::in_use`).
- UIA (fix §4 item 3, "no UIA provider held on its behalf"): the window keeps one root provider (`Shared.uia_root`, made on the first WM_GETOBJECT and reused). `CandidateWindow::drop` calls `UiaDisconnectProvider` on it before `DestroyWindow`.
- Item 4 (retry): `register_class` is no longer a `Once`. It runs per attempt under a mutex, and a failed attempt is retried on the next `show`, which already recreates the window. E-25 is unchanged.
- Seam (fix §6): `seam.rs` (feature `test-seam` only) exports `RpyTestShowCandidateWindow` and `RpyTestDestroyCandidateWindow` with the pinned signatures. Shown windows are owned by a per-thread list; destroying one drops its `CandidateWindow`, the same path as deactivation. `Cargo.toml` adds the feature. `build.rs` lists the two seam names in the DEF file only when `CARGO_FEATURE_TEST_SEAM` is set. The release DLL keeps exactly the four A.6 exports (test `a6_release_dll_has_no_test_seam` passes).
- No CI edit by me: the seam step from the Reviewer (fix §11) is already in `sdlc-ci.yml`.

**Files:** modified `crates/rpy-tip/Cargo.toml`, `build.rs`, `src/display.rs`, `src/edit.rs`, `src/factory.rs`, `src/lib.rs`, `src/register.rs`, `src/service.rs`, `src/ui_element.rs`, `src/uia.rs`, `src/window.rs`; created `crates/rpy-tip/src/seam.rs`; `task.md` (this block and the five fix ticks). Deleted: none. No file under `tests/acceptance` was touched. Nothing was committed, installed, registered or elevated.

**Assumptions made:**
- A window of this DLL counts from WM_NCCREATE to WM_NCDESTROY, and the system sends NCDESTROY once for every window whose NCCREATE succeeded, so the count balances even when creation fails.
- `UiaDisconnectProvider` on the stored root is enough for "no provider held on the window's behalf". Item providers that a UIA client keeps are not disconnected (see Flagged item 2).
- Unit tests that touch the process-wide window class share one test lock (`window::CLASS_TESTS`), so they do not race.

**Deviations from plan:**
- The fix §3.4 counting was done in full (every COM type listed there), not cut back. This is the recommended scope in fix §9 point 2; the user approved it with the note.
- The reproducing tests were not run red by me before the change. The Reviewer's §11 records the red state (test 1 and the same-base reload failed; test 2 failed at DllCanUnloadNow), and I checked the green state after the change only.
- `TextService` lost its manual `object_created`/`object_dropped` calls and its `Drop` impl, in favour of the `Alive` field. The behaviour is the same.

**Verification (final tree, 2026-12-09 17:00 to 17:20):**
- `cargo fmt --all --check`: exit 0.
- `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`: exit 0.
- `cargo clippy -p rpy-tip --features test-seam --all-targets --offline --locked -- -D warnings`: exit 0.
- Seam DLL: `cargo build -p rpy-tip --release --features test-seam --target-dir target/seam --offline --locked`: exit 0.
- `RPY_SEAM_DLL=<worktree>/target/seam/release/rpy_tip.dll cargo test -p rpy-acceptance --release --test tip_unload -- --ignored`: `c71_c68_candidate_window_after_dll_reload` and `c68_dllcanunloadnow_false_while_a_window_exists` pass. Run 13 times in total: 12 pass, 1 is inconclusive (see Flagged item 1).
- Release acceptance, CI form (`cargo test -p rpy-acceptance --release`, with `RPY_SEAM_DLL`, `RPY_SYSTEM_LEXICON`, `RPY_S2T_CONVERTER`): 310 passed, 0 failed, 2 ignored (the seam tests, run above).
- Debug acceptance (`cargo test -p rpy-acceptance`): 309 passed, 0 failed.
- Unit tests, `cargo test --workspace --exclude rpy-acceptance --exclude rpy-smoke --offline --locked`: 264 passed, 0 failed. `cargo test -p rpy-tip` with and without `--features test-seam`: 68 and 71 passed, 0 failed, repeated three times.
- New unit tests: `register.rs` (`an_alive_guard_counts_while_it_lives`, `a_server_lock_is_counted_and_a_release_without_a_lock_does_nothing`); `window.rs` (`the_class_name_is_nul_terminated_utf16`, `the_window_class_is_registered_once_per_load_and_is_removed_on_unload`); `seam.rs`, with the seam feature only (`the_sample_model_has_two_candidates_with_the_first_highlighted`, `destroying_an_unknown_handle_fails_with_invalid_argument`, `a_shown_window_is_destroyed_once_and_the_second_destroy_fails`).
- Release acceptance run without `--include-ignored` is the CI form. A run with `--include-ignored` also runs `install_acl`'s C-85 MSI test, which needs a built MSI (CI only). It failed locally for that reason, as expected; that is not part of this fix.
- The smoke suite was not run (staging only, per the Coder rules).

**Flagged for Auditor:**
1. Locked test `c71_c68_candidate_window_after_dll_reload` has a probabilistic precondition. It retries the reload 10 times and reports "inconclusive" if the base never repeats. In 1 of 13 runs the base did not repeat, so the test failed with `C-71: inconclusive ... the reload never mapped at the same base`. No product assertion failed in that run, and the other 12 runs passed. I did not edit the test; the Reviewer may want more retries or a different strategy.
2. UIA item providers (`ListProvider`, `ItemProvider`) that a client keeps after the window is destroyed are counted, so they keep the DLL loaded (safe, S_FALSE). Only the window's root provider is disconnected. Manual test §6 test 6 covers the UIA behaviour; I could not observe provider lifetime in a test.
3. `DllMain` calls `UnregisterClassW` under the loader lock. It is not expected to load a library. If a window of the class still exists on another thread, the class stays registered; `DllCanUnloadNow` is meant to keep the DLL loaded in that case (§3.3).
4. `window.rs` `wide()` now has the NUL. Every `PCWSTR` for the class is built from the one static `CLASS_NAME`.
5. The seam's `windows_alive() == 0` check in one seam unit test reads a process-wide count. It is serialised with the class tests, but other tests that create windows would affect it.

## Coder checkpoints after the history rewrite
- **Checkpoint SHA:** `701251b` — 2026-12-06 — invocation 5 — rejected by CI on PR #1 (rejection 2 of 3): installer job, `wix build` error WIX0230 at installer/RustPinyin.wxs:45
- **Checkpoint SHA:** `03b7494` — 2026-12-06 — invocation 6 — rejected by Auditor (rejection 3 of 3; last full round): util:PermissionEx has no Sddl attribute
- **Checkpoint SHA:** `e4e9393` — 2026-12-06 — invocation 7 — rejected by CI on PR #1 (WIX0144: Util extension not found) — round 7 approved by the user past the rejection limit, who chose "Install .NET SDK here" (installed .NET SDK 11.0.100, the user asked for the latest) and accepted the WiX v7 OSMF EULA for this non-commercial open-source project ("use the option 1 first, If I need, I will switch to Inno setup"). The Util extension 7.0.1 is pre-cached locally.
- **Checkpoint SHA:** `de36820` — 2026-12-06 — invocation 8 — rejected by Auditor (the LaunchCondition is always false under msiexec) — round 8 approved by the user ("Approve round 8", then "OK"; stay with WiX, no Inno Setup)
- **Checkpoint SHA:** `0fb536d` — 2026-12-08 — invocation 9 — Fix path (C-85 install-folder ACL; fix note approved by the user "Approve fix note"; fix baseline 3337bd4)
- **Checkpoint SHA:** `c173e4f` — 2026-12-09 — invocation 10 — Fix path (candidate window after a DLL reload, plus the missing NUL in the class name found by the Reviewer, fix note §11; fix note approved by the user "Approve fix note"; fix baseline 913ad5b)
- **Checkpoint SHA:** `6d09645` — 2026-12-28 — Fix path (C-47 subscribe before Welcome; fix note 0004; fix baseline 040ab8c)
- **Checkpoint SHA:** the commit that adds this line — 2026-12-09 — invocation 11 — rejected by Auditor (rejection 1 of 3 for this fix): the release DLL exports DllMain (five exports; A.6 allows four); see coder_feedback.md

## History rewrite (orchestrator, 2026-12-06)
Before the first push, the author/committer email on every commit was changed to the GitHub noreply address (user's choice). Trees are unchanged; SHAs recorded above refer to the pre-rewrite commits. Map (old → new):
- a8927d9 → 6459127 (Phase 1.5 baseline)
- bf94da6 → 9409dc0 (baseline SHA record; `main` starts here)
- efea4ca → 3a4b55c (checkpoint, invocation 1)
- ccfb990 → 96e5e55 (re-baseline, defects A/B)
- 0f6d680 → 3a29741 (checkpoint, invocation 2)
- 61d5ba9 → ed7583e (round 2 + revision 4)
- cbf1144 → c90beb2 (re-baseline, revision 4); current acceptance baseline
- b8e5b03 → a2650c9 (checkpoint, invocation 3)
- 4550518 → d84aa84 (checkpoint, invocation 4)
- 4c817c5 → 4f296cd (round 4, Phase 3 re-audit PASS)

### Iteration 11 — 2026-12-09 17:16
**Triggered by:** coder_feedback.md from the Auditor (Standard Fix path, rejection 1 of 3 for "candidate window after a DLL reload"). Checkpoint `ec00330`; fix baseline `913ad5b`. Blocking finding 1: the release `rpy_tip.dll` exported `DllMain` (five exports; A.6 allows four). Both advisories were also taken (`UiaReturnRawElementProvider` on WM_DESTROY, and the `LazyLock` under the loader lock). Both are small and inside `crates/rpy-tip`.

**Export table before this iteration (checkpoint `ec00330`, read with `python -I` on the scratchpad `exports.py`):**
- `target/release/rpy_tip.dll`: DllCanUnloadNow, DllGetClassObject, DllMain, DllRegisterServer, DllUnregisterServer
- `target/seam/release/rpy_tip.dll`: the same five, plus RpyTestDestroyCandidateWindow, RpyTestShowCandidateWindow

**Change (how):**
- `src/lib.rs`: the body of `DllMain` is now a private `extern "system" fn dll_main`. It is not `no_mangle`, so rustc does not export it. The symbol `DllMain` that the CRT entry calls is a `global_asm!` trampoline (`.globl DllMain`, then `jmp dll_main` on x86_64 or `b dll_main` on aarch64; a `compile_error!` on any other Windows architecture). The trampoline is a plain global symbol that no export list names, so the CRT still finds it by name at link time. The linker entry point is unchanged: build.rs passes no `/ENTRY`, so `_DllMainCRTStartup` still runs the CRT initialisation and teardown and calls `DllMain`. No dependency added.
- `src/window.rs`: `CLASS_NAME` is a compile-time `static [u16; 27]` (`class_name_units`, a `const fn`), not a `LazyLock`, so `DllMain` allocates nothing under the loader lock. `wide()` is `#[cfg(test)]`, because only the unit tests use it now. New unit test `the_compile_time_class_name_matches_the_runtime_encoding`.
- `src/window.rs` advisory: `WM_DESTROY` calls `UiaReturnRawElementProvider(hwnd, 0, 0, None)` before `DefWindowProcW`. `CandidateWindow::drop` already disconnects the root provider, so this only releases any provider UIA still holds for the window.
- `rustfmt` was applied to `crates/rpy-tip` only (`cargo fmt -p rpy-tip`). No other file was touched.
- `coder_feedback.md` deleted, because every item in it is resolved.

**Export table after this iteration (read with `python -I` on the freshly built DLLs):**
- `target/release/rpy_tip.dll` (`cargo build --release --workspace --offline --locked`):
  ```
  DllCanUnloadNow
  DllGetClassObject
  DllRegisterServer
  DllUnregisterServer
  ```
- `target/seam/release/rpy_tip.dll` (`cargo build -p rpy-tip --release --features test-seam --target-dir target/seam --offline --locked`):
  ```
  DllCanUnloadNow
  DllGetClassObject
  DllRegisterServer
  DllUnregisterServer
  RpyTestDestroyCandidateWindow
  RpyTestShowCandidateWindow
  ```

**Verification (final tree, 2026-12-09 17:05 to 17:16):**
- `cargo fmt --all -- --check`: exit 0.
- `cargo clippy --workspace --all-targets --offline --locked -- -D warnings`: exit 0.
- `cargo clippy -p rpy-tip --features test-seam --all-targets --offline --locked -- -D warnings`: exit 0.
- Unit tests, `cargo test --workspace --exclude rpy-acceptance --exclude rpy-smoke --offline --locked`: 265 passed, 0 failed (264 before, plus the one new test).
- Unit tests, `cargo test -p rpy-tip --features test-seam --offline --locked`: 72 passed, 0 failed.
- Debug acceptance, `cargo test -p rpy-acceptance --offline --locked`: 309 passed, 0 failed (the same as before).
- Release acceptance, CI form (`RPY_SYSTEM_LEXICON` and `RPY_S2T_CONVERTER` set to `target/rpy-data`, `cargo test -p rpy-acceptance --release --offline --locked`): 310 passed, 0 failed, 3 ignored. The release-DLL tests `a6_release_dll_has_no_test_seam` and `c68_dllcanunloadnow_counts_factory_and_locks` are among them.
- Seam, `RPY_SEAM_DLL=<worktree>/target/seam/release/rpy_tip.dll cargo test -p rpy-acceptance --release --test tip_unload --offline --locked -- --ignored`, 6 runs: each run 2 passed, 0 failed (`c68_dllcanunloadnow_false_while_a_window_exists`, `c71_c68_candidate_window_after_dll_reload`). The class-gone assertion after `FreeLibrary` passed in every run, which shows `DllMain` still runs on `DLL_PROCESS_DETACH` through the trampoline.
- The acceptance directory compared with the fix baseline `913ad5b` (diff stat and porcelain status): both empty.

**Assumptions made:**
- A non-exported global symbol named `DllMain` is enough, because the CRT entry is the only thing that names it.
- The Windows x64 and ARM64 calling conventions pass the three `DllMain` arguments in registers, so a tail jump passes them unchanged, and the stack is untouched.
- A `UiaReturnRawElementProvider` call with a null provider and zero arguments is the documented way to release a window's providers. The code uses no value it returns.

**Deviations from plan:**
- None against `coder_feedback.md`. The `/ENTRY` option the Auditor mentioned was not used: it would move the entry point off the CRT, so the CRT would not initialise. The trampoline keeps the CRT entry.

**Flagged for Auditor:**
1. The export proof is the reader script output above. No `dumpbin` is installed on this PC, so the export tables were not read with it.
2. The Auditor's earlier note "`tip_unload -- --ignored`: 25/25" does not match this file. `tests/acceptance/tests/tip_unload.rs` has 4 tests, 2 of them `#[ignore]`, and the `--ignored` run executes 2. The 25 probably came from a different count. The 2 ignored tests passed in 6 of 6 runs here.
3. `DllMain` is now only a symbol the CRT finds by name. The unregister still runs on `DLL_PROCESS_DETACH` (the class-gone assertion in the locked test passes). `DllMain` is not in either DLL's export table.
4. The `global_asm!` trampoline is per architecture (x86_64 and aarch64). Any other Windows target is a `compile_error!`. The workspace builds on x86_64 only.
5. The pre-existing §3.3 issue (a window destroyed on a foreign thread) is not touched, as the Auditor asked.

### Iteration 12 — 2026-12-28 15:55
**Triggered by:** initial invocation of the Fix path step 3 for "major upgrade from v0.1.0" (C-87). No `coder_feedback.md` was present. Checkpoint `e0bef34` (task.md, Coder Checkpoints; the checkpoint line is uncommitted and kept). Times are in the checkpoint line's clock.

**Done (fix note §3, `installer/RustPinyin.wxs` only):**
- `MajorUpgrade` now has `IgnoreLanguage="yes"`. The other attributes (`DowngradeErrorMessage`, `Schedule="afterInstallInitialize"`) are unchanged, and there is no `AllowDowngrades`.
- The comment above it is extended by two lines: v0.1.0 shipped as language 2052, this package is 1028, so without the attribute the old product is not found. It contains no `--`, so it is a valid XML comment.
- `Package/@Language` stays 1028. No custom action, condition, feature or component was touched.

**Verification (Linux, this invocation):**
- Red, before the edit: `cargo test -p rpy-acceptance --test major_upgrade --locked`: 1 passed (`c87_source_helpers_read_attributes`), 1 failed (`c87_major_upgrade_ignores_language`: `IgnoreLanguage` is absent).
- Green, after the edit: the same command, 2 passed, 0 failed.
- `cargo fmt --all --check`: exit 0.
- `cargo test -p rpy-acceptance --locked --no-fail-fast`: 265 passed, 0 failed, 1 ignored (`engine_latency`, release-only and ignored by default). `smoke/` is a separate package and was not run.
- `cargo test -p rpy-engine -p rpy-dict --all-features -p rpy-core --locked`: 159 passed, 0 failed, across 9 test binaries.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: exit 101. All 17 errors are `dead_code` in `crates/rpy-broker/src/rules.rs` and `crates/rpy-broker/src/log.rs`. Those files are untouched (`git diff HEAD -- crates` is empty), so this is a pre-existing Linux-only result from Windows-gated code. It was not fixed, because the scope excludes crates. The XML-only change cannot affect Rust lint results.

**Not run here (CI or Windows only, said plainly):**
- `c87_built_msi_upgrade_rows_detect_any_language` (`#[ignore]`, `#[cfg(windows)]`, needs `RPY_SMOKE_MSI`). It has not run. The MSI was not built, because WiX runs on Windows only.
- The `IgnoreLanguage` attribute has not been validated by the WiX 7.0.1 compiler here. The fix note cites the WiX source for it; the CI `installer` job is the first real build.
- The manual check on the user's PC (fix note §6 item 3).

**Not done, deliberately:**
- The CI step in the `installer` job of `.github/workflows/sdlc-ci.yml` (fix note §6 test 2 wiring) is not added. The instruction excluded the workflow. Until it is added, the built-MSI Upgrade-table test does not run in CI. This is open under the fix path scope item.
- Checkboxes: item 1 is ticked, qualified as source-level verified. Items 2 and 3 are left open with the reason beside each. Nothing was committed.

**Deviations from plan:** none to the fix note. The Coder ran clippy in addition to the four commands, as the Coder's lint rule requires. Its result is recorded above.

**Flagged for Auditor:**
1. The `IgnoreLanguage` change is a single attribute. The source-level test is green, but the outcome it protects (the Upgrade rows have a null Language) has been derived from the MSI and WiX documentation, not from a built MSI. Check test 2 in CI.
2. The CI wiring is missing (see above). Without it, the fix note's test 2 never runs in CI.
3. The clippy `dead_code` failures in `rpy-broker` predate this change and were not touched.
4. `tests/acceptance` is unchanged (`git diff HEAD -- tests/acceptance` is empty), and `design.md`, `fix_note.md`, the workflow and the crates are untouched.

---

## Phase 4 Publisher record (v0.1.0, 2026-12-13)

- **Branch:** `release/v0.1.0`, from `origin/main` (7775589, merge of PR #1). Not pushed; no PR; no GitHub release, draft or tag created.
- **CI:** run 49112031239 on main 7775589: all six jobs passed (inv17-portability, secrets, lint-test, sast, dependencies, installer).
- **CVE scan:** the `dependencies` (osv-scanner) job passed. `cargo audit` is not installed here and was not installed; not run. The serde_json 1.0.157 bump (0bc362c) cleared RUSTSEC-2026-0649, -0650, -0659.
- **MSI:** `RustPinyin-0.1.0-x64.msi`, 8,945,664 bytes, SHA-256 `b0dd2751756af63d46a6d09bb63f325a5a11c063802d13da97f857f338c55b45`. It matches the `.sha256` CI uploaded. The MSI was not run or installed.
- **Staging:** none exists (GitHub Release product). Forward/backward migration check: manual checklist, all pass on the user's PC. The staging-VM smoke run is waived by the user ("I think I can test it myself", 2026-12-13; `release_checklist.md` Results). The release is therefore a pre-release.
- **Docs:** `CHANGELOG.md`, `walkthrough.md`, `README.md` written.
- **Pending user approval:** push of `release/v0.1.0` and its PR; creating the draft pre-release `v0.1.0` on 777558962624095edb079c67ff60948c8c6cdabb with the MSI and `.sha256`; publishing the draft; the later smoke run on a VM. Phase 7 observation starts after publishing.

## Fix: C-47 Tip client subscribed before its Welcome generation
<!-- Fix path (standard_sdlc.md, Fix Path). APPROVED by the user on 2026-12-28. Source: fix_notes/0004-c47-subscribe-before-welcome.md. -->
<!-- Violated clause: C-47. Must stay true: C-48 (Welcome is the first frame). -->
- [x] **Broker connection (`rpy-broker`, `server.rs` `run_connection`; `service.rs` subscription methods if needed)** — every generation published after a Tip client's Welcome generation is pushed to it; Welcome stays the first frame; the subscription ends on every exit path; Ctl and refused clients never subscribe (fix note §3, R1–R5)
- [x] The reproducing tests locked by the Reviewer (fix note §6) pass, and so do the full acceptance suite (excluding `smoke/`) and every unit test (Fix path regression check)
- [x] The diff stays within `crates/rpy-broker/src/server.rs`, `crates/rpy-broker/src/service.rs` and `crates/rpy-broker/src/service_tests.rs` (Fix path scope check)

**Reproducing tests (Reviewer, Fix path step 2, 2026-12-28):** `tests/acceptance/tests/broker_c47_load.rs` (its own test binary, so the publish load never overlaps the 1 s bounds in `broker.rs`; the three tests share a lock and run one at a time). `c47_tip_client_gets_every_publish_after_its_welcome` (C-47, R1; expected red before the fix), `c48_c47_welcome_is_first_frame_under_publish_load` (C-48, R2; guard, green), `c47_ctl_client_gets_no_user_layer_changed` (C-47, R5; guard, green). No existing test changed; no product code or test seam.

Acceptance baseline: `040ab8c3d45b343071fa40857d3d9490c80824f2` (2026-12-28). Red confirmed on windows-2025, CI run 52253358836 (debug): `c47_tip_client_gets_every_publish_after_its_welcome` failed with 93 of 408 probes missing a generation (173 publishes/s); the two guard tests and all 32 tests in `broker.rs` passed. The later test binaries did not run because cargo stops at the first failing binary.

Coder checkpoint: the commit that adds this line, 2026-12-28, trigger: first Coder round.

**Coder Notes (fix 0004, C-47):**

### Iteration 1 — 2026-12-28 08:14
- **Triggered by:** initial invocation (fix path step 3; no `coder_feedback.md`). Baseline 040ab8c, checkpoint 6d09645.
- **Assumptions made:** the subscription is registered before the Welcome write, in the same locked step that reads the generation (fix note R1). Pushes queue in the channel and the existing loop writes them only after Welcome, so R2 holds without a change to the loop. A small RAII guard ends the subscription (R4). Ctl, refused and no-Hello clients still never reach `subscribe` (R5), because the order of the identity, Hello and kind checks is unchanged.
- **Deviations from plan:** `Service::subscribe` now returns a `Subscription<'_>` guard (it used to return a `u64` id) and carries the generation read under the lock, so `subscribe` and the generation read are one step. `Service::unsubscribe` is now private and called only from `Drop`. `Service::generation()` is kept for Ctl clients. `service_tests.rs` changed the existing publish test from `unsubscribe(sub)` to `drop(sub)`, and gained two tests: `subscribe_reads_the_current_generation_and_queues_the_next_publish` and `dropping_a_subscription_stops_its_pushes_and_leaves_others_running`. No public interface, protocol, dependency or CI change. The `service` and `server` modules are `cfg(windows)` and private to the crate.
- **Flagged for Auditor:**
  - R4 (no leak): the guard is held to the end of `run_connection`, so the failed-Welcome return and every later `break` or `return` drop it. The unit test covers the guard's Drop, not the early return itself; the early return is only checked by reading the code.
  - The subscription now exists while the Welcome write is in progress. Up to `NOTIFY_QUEUE_CAP` (64) pushes may queue before the first write. This is the existing drop-when-full policy (fix note §8). The first queued push is still at most `g+1`.
  - Windows tests are not run here. Pending: `windows-2025` CI for `rpy-broker` unit tests and the reproducing test `c47_tip_client_gets_every_publish_after_its_welcome`, plus the guard tests `c48_*` and `c47_ctl_*`. Task item "reproducing tests pass, full acceptance suite pass" is left unchecked until CI runs.
  - Linux `clippy -D warnings` fails with 17 dead-code errors in `rules.rs` and `log.rs`. Those files are not changed here. Their callers are `cfg(windows)`-only, so Linux cannot see them. No error points into `service.rs`, `server.rs` or `service_tests.rs`. I did not run a baseline comparison, because git writes are not allowed in this session.
- **Self-check:** `cargo fmt --all --check` pass. Windows cross-target clippy (`x86_64-pc-windows-gnu`, `--all-targets`, `-D warnings`) pass. Linux clippy as above. `cargo test -p rpy-engine -p rpy-dict --all-features -p rpy-core --locked` pass (all suites). Broker unit tests and acceptance suite: pending Windows CI.

**Audit record (Auditor, Fix path step 4, 2026-12-28): PASS.** Acceptance lock, boundary and scope clean against `6d09645`; R1 to R5 traced; no blocking findings. **Regression:** CI run 52254766253 on `13ad50c` (windows-2025), all six jobs passed, 0 failed tests; the three `broker_c47_load` tests passed in debug and release.

**Harness re-baseline (Reviewer, 2026-12-28, not committed yet):** CI job 161685985307 on `cd1e8fc` (release acceptance step) failed `c47_ctl_client_gets_no_user_layer_changed` at the "test harness" assertion: two of four Ctl clients got no Status reply within 2 s, with 0 pushes and no publisher errors, on a runner about 3.5 times slower than usual. No design.md clause bounds the Status reply time (C-53), and a broker that drops a connection shows as "disconnected", not as a missing reply, so this is a harness wait, not a product defect. `broker_c47_load.rs` now has a separate `CTL_STATUS_WAIT` (10 s) for the Ctl clients only. The probes' `STATUS_WAIT` (2 s) is unchanged. Pushes during the wait are still counted and no assertion changed.

## Fix: C-47 TIP cannot read the user-layer section (owner check without READ_CONTROL)
<!-- Fix path (standard_sdlc.md, Fix Path). APPROVED by the user 2026-12-28 (D-2 B, D-3 R6). Source: fix_notes/0005-c47-user-layer-read-control.md. -->
<!-- Violated clauses: C-47 (1st and 4th bullets); INV-07 as a consequence in a new host process; R-04 traceability. Must stay true: TB-5, C-65, C-66. -->
<!-- Decided: D-2 B, D-3 included. -->
- [x] **User-layer section (`rpy-broker`, `section.rs` `create`)**: the owning user (Medium or higher, not AppContainer) can open the section with map-read plus READ_CONTROL; the DACL stays owner-only and grants nothing else to clients (no write, extend, WRITE_DAC, WRITE_OWNER or DELETE); the OWNER RIGHTS restriction and the Medium NO_READ_UP/NO_WRITE_UP label stay (fix note §3 R1, R3, R4)
- [x] **(D-3) Section owner (`rpy-broker`, `section.rs` `create`)**: the section's owner is the broker's user SID whatever the token's default owner is; the section unit tests are adapted (fix note §3 R6, §5)
- [x] **TIP section read (`rpy-tip`, `broker_link.rs` `read_section`)**: opens with map-read plus READ_CONTROL only, keeps the owner check fail-closed (every failure gives E-03, no layer), maps read-only; `BrokerLink::user_layer` returns the published layer (fix note §3 R1, R2, R5)
- [x] **(D-2 B) Test seam (`rpy-tip`, `seam.rs`, `build.rs`, feature `test-seam` only)**: one export that reads a section by name and size through the same function `BrokerLink::user_layer` uses, as pinned by the Reviewer in step 2; absent from the release DLL (fix note §6 test 2)
- [x] The reproducing tests and guards locked by the Reviewer (fix note §6) pass, and so do the full acceptance suite (excluding `smoke/`) and every unit test (Fix path regression check)
- [x] The diff stays within `crates/rpy-broker/src/section.rs`, `crates/rpy-tip/src/broker_link.rs` and, only if needed and still fail-closed, `crates/rpy-core/src/win.rs` `section_owner_matches_self`; plus, with D-2 B, `crates/rpy-tip/src/seam.rs` and `crates/rpy-tip/build.rs` (Fix path scope check)
- **Manual check (user's PC, Phase 4):** fix note §1 / §6. A word learned in one Notepad is candidate 1 in a new Notepad; `broker.log` shows no new `diag code=E-03`.

**Reproducing tests (Reviewer, Fix path step 2, 2026-12-28):** `tests/acceptance/tests/broker_c47_read.rs` (its own test binary; in-process `TestBroker`, so the test process is the section's owning user). Every failure message names the step that failed (open denied, owner query failed, owner mismatch, map, decode), the Win32 error and `is_elevated()`. Guards first check that the section exists and opens with `FILE_MAP_READ`, and require `ERROR_ACCESS_DENIED` (not just any error) for each denial.
- Default suite (debug and release steps):
  - `c47_owner_can_open_with_read_control_and_owner_check_passes` (C-47, R1, R3; fix note §6 test 1; expected red: open denied)
  - `c47_published_section_owner_is_the_user` (C-47, R6, D-3; added owner guard; expected red: open denied; after a fix without R6 it stays red when the test process is elevated, owner BUILTIN\Administrators)
  - `c47_owner_check_fails_closed_without_read_control` (C-47, R2; test 3; guard, expected green)
  - `c47_section_denies_write_and_security_changes` (C-47, R3; test 4; guard, expected green). Refused: `FILE_MAP_WRITE`, read plus write, `SECTION_EXTEND_SIZE`, `WRITE_DAC`, `WRITE_OWNER`, `DELETE`; `mapping_writable` false. (The first baseline also listed `SECTION_QUERY` and `SECTION_MAP_EXECUTE`; removed in the re-baseline, see below)
  - `c47_low_integrity_cannot_open_section` (C-47, C-48, R4; test 5; guard, expected green). New helper subcommand `rpy-acc-helper section <name>`, run at Low integrity; exit code = three base-4 digits (0 denied, 1 opened, 2 not found, 3 other) for `FILE_MAP_READ`, `READ_CONTROL`, both
  - `c47_owner_check_rejects_foreign_owner` (C-47, R2; test 6; guard, expected green when elevated). A user-owned control section first shows `section_owner_matches_self` can return `Ok(true)`; then an Administrators-owned `Local\rpy-acc-…` section gives `Ok(false)`. Not elevated: INCONCLUSIVE, fails
- Seam step only (`#[ignore]`, `RPY_SEAM_DLL`, `--ignored --test-threads=1`):
  - `c47_tip_reads_published_user_layer` (C-47, INV-07, R-04, R1, R2, R5; test 2; expected red: seam absent today, and E-03 once the export exists without the fix)
  - `c47_tip_read_needs_only_map_read_and_read_control` (C-47, R5; test 2: a user-owned section granting exactly `FILE_MAP_READ | READ_CONTROL`, owner and OWNER RIGHTS included, is read with 0 and the same bytes; expected red)
  - `c47_tip_read_rejects_foreign_owner` (C-47, R2; test 6 seam part; guard: E-03 and no bytes for an Administrators-owned section; elevated only, INCONCLUSIVE otherwise)
- **Seam export, pinned (D-2 B; also in the module docs of `broker_c47_read.rs`):** `extern "system" fn RpyTestReadUserLayer(name: *const u16, size: u64, out: *mut u8, out_cap: usize, out_len: *mut usize) -> i32`, `#[unsafe(no_mangle)]`, feature `test-seam` only, listed in the `build.rs` DEF file only with the feature. `name` is the NUL-terminated UTF-16 section name and `size` the size from `Response::UserLayer`. It reads them through the same function `BrokerLink::user_layer` uses for that reply (in 0.1.1 `read_section(&mapping, size)` then `data::user_layer`): same open and access rights, same owner check, same read-only map, copy and decode; nothing of its own, no broker connection, no `BrokerLink` state. Returns 0 when read and decode succeed, with exactly `size` copied bytes in `out` and `*out_len == size`; otherwise the number of the E-code (3 for E-03, 5 for E-05, ...) with `*out_len = 0`. E_INVALIDARG (`0x80070057`) before any read for a null `name` or `out_len`, a null `out` with `out_cap > 0`, or `out_cap < size`; E_FAIL (`0x80004005`) on a panic.
- `a6_release_dll_has_no_test_seam` (`tip_unload.rs`) now also checks `RpyTestReadUserLayer` is absent from the release DLL (the seam-name list only; no assertion weakened).
- **CI wiring (part of this baseline, not of the Coder's diff):** one `cargo test -p rpy-acceptance --release --locked --test broker_c47_read -- --ignored --test-threads=1` line, its `$LASTEXITCODE` check and a comment in the seam step of `.github/workflows/sdlc-ci.yml`, after the `tip_unload` line. The Coder does not edit the workflow.
- No product code, no dependency; `Cargo.lock` unchanged; `tip_tsf_host.rs` and the fix 0006 records untouched.

Acceptance baseline: `dc8b2439db75feb51705e02ff69a80e88f6a9023` (2026-12-28), candidate, red to be confirmed on Windows CI (windows-2025). Expected: `c47_owner_can_open_with_read_control_and_owner_check_passes` and `c47_published_section_owner_is_the_user` red (open denied), the four default-suite guards green; in the seam step `c47_tip_reads_published_user_layer` and `c47_tip_read_needs_only_map_read_and_read_control` red (seam missing at this baseline), `c47_tip_read_rejects_foreign_owner` red at this baseline only because the seam is missing. Record `is_elevated()` from the messages. Note: the two red tests fail the "Acceptance tests (debug)" step, so the seam step does not run in the same job unless it is run separately.

**Re-baseline (Reviewer, 2026-12-28):** CI on `de6dc20` (windows-2025, lint-test job 161659547144) confirmed red for `c47_owner_can_open_with_read_control_and_owner_check_passes` and `c47_published_section_owner_is_the_user` (open denied, Win32 5, `is_elevated()=true`); guards `c47_owner_check_fails_closed_without_read_control`, `c47_low_integrity_cannot_open_section` and `c47_owner_check_rejects_foreign_owner` green. `c47_section_denies_write_and_security_changes` failed on "SECTION_QUERY (0x1) was granted": a test defect, because `OpenFileMappingW` turns an access of exactly 0x1 (FILE_MAP_COPY) into SECTION_MAP_READ. `SECTION_QUERY` and `SECTION_MAP_EXECUTE` (kernel32 also remaps execute bits) were dropped from that guard; every fix note §6 denial stays. Seam-step tests not yet run.

Acceptance baseline: `af1177f738d8129739a7e31d3b4954db2cf99bfe` (2026-12-28), candidate; supersedes `dc8b2439db75feb51705e02ff69a80e88f6a9023`. Red confirmed for tests 1 and R6 on the CI run above; the corrected guard and the seam-step tests are still to be confirmed on Windows CI.

**Regression (fix 0005), added by the orchestrator:** CI job 161665931784 on `29790d1` (windows-2025): unit tests, acceptance debug and release all pass; the three `c47_tip_*` seam tests pass with `--ignored`. The job fails only on the five fix 0006 tests, which are red by design. Audit verdict: PASS.

Coder checkpoint (fix 0005): the commit that adds this line, 2026-12-28, trigger: first Coder round.

### Iteration 1 — 2026-12-28 10:31
- **Triggered by:** initial invocation (fix path step 3; no `coder_feedback.md`). Baseline `af1177f`, checkpoint `e6b33aa`. Decisions: D-2 option B, D-3 R6 included (fix note 0005, approved).
- **Assumptions made:** the TIP's `read_section` is the one function the seam calls, so `read_section` became `pub(crate)` (it stays private to the crate; the seam module is `test-seam` only). The seam reads the name as NUL-terminated UTF-16 bounded to 256 units; a longer or unterminated string gives E_INVALIDARG (the contract does not give a bound). `READ_CONTROL` is a local `const` (0x00020000) in both crates, to avoid adding a `windows` feature to `rpy-tip`. The owner SID passed to `section::create` is already the user SID (`service.rs` `own_identity().user_sid`), so R6 needed only the SDDL `O:` field, no caller change.
- **Deviations from plan:**
  - `section.rs` `create`: SDDL is now `O:<user SID>D:(A;;0x00020004;;;<user SID>)(A;;0x00020004;;;OW)` plus `S:(ML;;NRNW;;;ME)` at Medium or higher, as the fix note asks. `win.rs` is not changed.
  - `section.rs` unit tests: `S-1-5-18` replaced by the user SID (`own_sid()`), because a non-token SID as owner is refused. Added `the_owner_is_the_user_and_the_owner_can_read_its_owner` (owner check `Ok(true)` on a `FILE_MAP_READ | READ_CONTROL` handle) and `clients_cannot_open_the_section_for_writing_or_changing_it` (FILE_MAP_WRITE, SECTION_EXTEND_SIZE, WRITE_DAC, WRITE_OWNER and DELETE each denied with ERROR_ACCESS_DENIED). `section_owner_matches_self` returns `Result<bool, IpcError>`, and `IpcError` has no `PartialEq`, so the test uses `matches!`.
  - `broker_link.rs` `read_section`: opens with `FILE_MAP_READ | READ_CONTROL`. The owner check and every E-03 / E-05 path are unchanged. Added `read_section_fails_closed_when_the_section_cannot_be_opened`.
  - `seam.rs`: `RpyTestReadUserLayer` with the pinned signature. Argument checks run before any read, and `*out_len` is set to 0 first. Unit tests cover the null `out_len`, null name, `out_cap < size`, the E-03 name, the E-code number and the unterminated name.
  - `build.rs`: `RpyTestReadUserLayer` is added to the DEF list under `CARGO_FEATURE_TEST_SEAM` only.
- **Flagged for Auditor:**
  - **SDDL owner syntax, unverified on Windows.** The owner is written as a raw SID followed directly by `D:` (`O:S-1-5-21-…D:(…)`). Linux cannot run `ConvertStringSecurityDescriptorToSecurityDescriptorW`. If the parse fails, `create` returns `CreateError::Failed` and the broker cannot publish any layer (E-06). The first Windows CI run of the `rpy-broker` unit tests and `c47_*` tests will show it. If it fails, the fix is in `section.rs` only (a different owner encoding or `SetSecurityDescriptorOwner`), not a design change.
  - **Positive TIP read path has no unit test in `rpy-tip`.** The crate has no security `windows` features, and a default-DACL section's owner depends on the token (Administrators when elevated), so a unit test would be environment-dependent. The positive path, the R5 DACL and the foreign-owner refusal are covered only by the locked seam tests in CI (`c47_tip_*`, `--ignored`, `RPY_SEAM_DLL`).
  - **Linux `cargo test --workspace --exclude rpy-smoke --locked --no-fail-fast`:** all test binaries pass except one, `rpy-broker` lib `rules::tests::paths_must_be_absolute_local_files` (`rules.rs:265`, `"/\\.\\PIPE\\x" must be rejected`). `rules.rs` is not changed here, and `section.rs` is `cfg(windows)`, so my edits are not in the Linux build of `rpy-broker`. This failure is therefore not caused by this fix. I could not compare against a baseline, because git writes are not allowed. It will need a Windows-path check in CI or a Linux-only exclusion as its own item.
  - **Linux dead-code warnings** from `rpy-broker` (`rotate`, `Log`, `kind_allows` and others) are Windows-only callers seen from Linux, as in the earlier fix. None points into the files changed here.
  - **Windows tests not run here.** Pending `windows-2025` CI: `section.rs` unit tests, `broker_link.rs` unit test, `seam.rs` unit tests (with `--features test-seam`), and the locked `broker_c47_read.rs` default and seam steps. The reproducing tests (test 1, `c47_published_section_owner_is_the_user`, the seam tests) were red at the last CI run recorded above (de6dc20 and re-baseline); I did not re-run them. The item "reproducing tests and guards pass, full acceptance suite and unit tests pass" stays unchecked.
  - **Manual check (user's PC)** is Phase 4 and stays unchecked.
  - Acceptance tests, `win.rs`, `service.rs`, the fix notes, `design.md`, the workflow and `Cargo.toml`/`Cargo.lock` are unchanged. No dependency was added. No file was deleted. `coder_feedback.md` did not exist.
- **Self-check:**
  - `cargo fmt --all --check`: pass (rustfmt applied to `section.rs` only).
  - `cargo test --workspace --exclude rpy-smoke --locked --no-fail-fast`: all binaries pass except the `rules.rs` test above.
  - `RC_EXE=/bin/true CC_x86_64_pc_windows_gnu=true AR_x86_64_pc_windows_gnu=true cargo clippy --target x86_64-pc-windows-gnu --locked -p rpy-core -p rpy-broker -p rpy-tip --all-targets -- -D warnings`: pass. `rpy-tip` was also checked on its own, and with `--features test-seam` (`-D warnings`): pass. The bundled C build did not block either crate.
  - Windows unit tests and the acceptance suite: pending CI, as above.

### Audit — fix 0005, Auditor (Fix path step 4), 2026-12-28
- **Verdict:** PASS on everything checkable on Linux; **regression: pending CI** (windows-2025 run for `29790d1`, result to be added by the orchestrator). Not complete until that run is green.
- **Acceptance lock:** `git diff --stat af1177f..29790d1 -- tests .github` and `git status --porcelain -- tests` print nothing.
- **Boundary:** HEAD = `29790d1` (fix commit made by the orchestrator on top of checkpoint `e6b33aa`); stash empty; reflog has only the checkpoint and fix commits after `af1177f`; worktree clean. `git diff --name-status e6b33aa..29790d1`: `crates/rpy-broker/src/section.rs`, `crates/rpy-tip/build.rs`, `crates/rpy-tip/src/broker_link.rs`, `crates/rpy-tip/src/seam.rs`, `task.md` (all M). No deletion, no `.env*`/credential file, no manifest or lockfile change.
- **Scope / qualification:** within fix note §5 (with D-2 B). No wire, `Request`/`Response`, Section A, error-code, schema or dependency change; `win.rs` and `service.rs` untouched. `read_section` became `pub(crate)` (not public). `RpyTestReadUserLayer` is `test-seam` only and listed in the DEF only with the feature; the release DLL check is `a6_release_dll_has_no_test_seam` (locked).
- **R1–R6 review:** R1/R3 SDDL `O:<user>D:(A;;0x00020004;;;<user>)(A;;0x00020004;;;OW)` grants map-read + READ_CONTROL only, OW ACE kept (no WRITE_DAC). R2 owner check kept, `unwrap_or(false)`, every failure E-03, handles closed on every path. R4 `S:(ML;;NRNW;;;ME)` unchanged at Medium or higher. R5 TIP opens with `FILE_MAP_READ | READ_CONTROL` only, view mapped `FILE_MAP_READ`. R6 owner set explicitly to the broker's user SID (caller already passes `own_identity().user_sid`). Seam matches the pinned contract (signature, `no_mangle`, E_INVALIDARG checks before any read, `*out_len = 0` first, E-code number, E_FAIL on panic, same `read_section` + `data::user_layer` path as `BrokerLink::user_layer`). The 256-unit name bound is an addition outside the pinned text; it only refuses unterminated input and no locked test is affected.
- **Trace:** C-47 / INV-07 / R-04 → `section.rs` `create`, `broker_link.rs` `read_section`, `seam.rs` → `broker_c47_read.rs` (6 default + 3 seam tests, each naming C-47) and `tip_unload.rs` A.6 seam list. No undocumented public behaviour added.
- **Lint:** `cargo fmt --all --check` pass. Windows-target clippy (`-p rpy-core -p rpy-broker -p rpy-tip --all-targets -D warnings`) pass, and `-p rpy-tip --features test-seam` pass. Linux `cargo clippy --workspace -D warnings` fails on `rpy-broker` dead code (`rotate`, `kind_allows`, `script_name`, …: Windows-only callers); the same errors occur at `0bd88d9`, so pre-existing and not the CI gate (CI clippy runs on windows-2025).
- **SAST:** no SAST tool configured for this path; AI review of the diff: no critical/high finding. No leaked handles or views; seam raw-pointer writes bounded by `out_cap >= size`.
- **Linux tests:** `cargo test --workspace --exclude rpy-smoke --locked --no-fail-fast`: every binary passes except `rpy-broker` lib `rules::tests::paths_must_be_absolute_local_files` (`rules.rs:265`). Confirmed pre-existing: same failure at `0bd88d9` in a temporary worktree (removed), and `rules.rs` is identical there. Track separately (not this fix).
- **Open (not blocking this audit, blocking the release):** Windows CI regression incl. the SDDL `O:` parse, the `c47_*` default and seam steps, and the Low-integrity READ_CONTROL guard; manual check on the user's PC (fix note §1/§6).

## Fix: C-59 keys not eaten while composing (the TIP's own write marks the policy stale)
<!-- Fix path (standard_sdlc.md, Fix Path). APPROVED by the user 2026-12-28 (option A; D-3 i; D-4 confirmed). Source: fix_notes/0006-c59-keys-dropped-while-composing.md. Not reproduced on Windows yet. -->
<!-- Violated clauses: C-59 (Eating keys), C-61, C-60; C-15 via C-59; INV-16 (partly: re-read during a composition). Must stay true: INV-16, C-58, C-93, E-26, INV-02, C-62, C-68, SEC-01 single-context protection. -->
<!-- Decided: D-2 A, D-3 (i), D-4 confirmed. Separate baseline and Coder round from fix 0005. -->
- [x] **Edit notifications (`rpy-tip`, `service.rs` `ContextSink::OnEndEdit`)**: an edit session the TIP itself performed does not mark the policy stale; a session it did not perform still does, in idle and composing states (fix note §3 R1, R2)
- [x] **Key decisions (`rpy-tip`, `service.rs` `key_down`, `toggle_script`, `feed_shift`, `test_key`)**: a stale policy is re-read before the eat decision at OnKeyDown, OnPreservedKey and a Shift tap, idle or composing; idle keys still always re-read (fix note §3 R3, R6)
- [x] **Policy off or refused read during a composition (`rpy-tip`, `service.rs`)**: the key is not eaten; the engine resets without learning, the window hides, the UI element ends, inline text stays (fix note §3 R4, R5; D-4)
- [x] **(D-3 i) CI wiring (`.github/workflows/sdlc-ci.yml`, seam step only)**: runs the Reviewer's `tip_tsf_host` tests with `--ignored`; test wiring only (fix note §6, §9). Done by the Reviewer in the baseline commit (one `cargo test … --test tip_tsf_host -- --ignored --test-threads=1 --nocapture` line, its `$LASTEXITCODE` check and a comment). The Coder does not edit the workflow
- [x] The reproducing tests and guards locked by the Reviewer (fix note §6) pass, and so do the full acceptance suite (excluding `smoke/`) and every unit test (Fix path regression check)
- [x] The diff stays within `crates/rpy-tip/src/service.rs`, and only if needed `crates/rpy-tip/src/edit.rs` without behaviour change for its callers (Fix path scope check). The seam-step lines in `.github/workflows/sdlc-ci.yml` and the `windows` features added to `tests/acceptance/Cargo.toml` are part of the Reviewer's baseline, not of the Coder's diff
- **Manual check (user's PC, Phase 4):** fix note §6. In the app that failed and in Notepad: `nihao`+Space gives `你好`; J-03; Ctrl+Shift+F after a commit toggles (J-05); a password field receives raw keys.

**Reproducing tests (Reviewer, Fix path step 2, 2026-12-28):** `tests/acceptance/tests/tip_tsf_host.rs` (fix note §6 option A). An in-process TSF host: a temp copy of the release `rpy_tip.dll` (install layout, no `rpy-broker.exe`, real data copied when present), activated through its own `DllGetClassObject` on a TSF thread manager in secure mode with `TF_TMAE_NOACTIVATETIP` (C-44 gives `broker = None`, so no broker is launched or contacted), and a minimal `ITextStoreACP` written in the test. Since the re-baseline (fix note §6 amendment), the TIP is activated with a test-owned proxy thread manager. The proxy keeps the TIP's key sink and preserved keys and forwards every other call to the real thread manager. The harness calls `OnTestKeyDown`/`OnKeyDown`/`OnPreservedKey` on the captured sink with the real context, so real `ITfKeystrokeMgr` routing is no longer exercised. One STA thread per test, tests serialised. All `#[ignore]`; CI runs them with `--ignored` in the seam step. Setup failure, no key routing, or no foreign-change notification fails the test as INCONCLUSIVE, never passes. Every failure message carries the step log (HRESULTs, eaten flags, store text, composition events, lock requests, OnEndEdit with `InWriteSession`, proxied calls).
- `c59_c61_control_test_then_keydown_composes_ni` (C-59, C-61; control, expected green before the fix: proves routing)
- `c59_c61_keydown_without_testkeydown_composes_ni` (C-59, C-61, R1; fix note §6 test 1; expected red)
- `c59_c61_foreign_change_between_testkeydown_and_keydown` (C-59, C-61, R2, R3; test 2; expected red)
- `c60_ctrl_shift_f_after_a_commit_toggles_the_script` (C-60, R3; test 3; expected red). The script is checked inside one composition (`fazhan`, Ctrl+Shift+F, Space), because the TIP reloads `state.toml` at composition start and nothing persists a toggle under `broker = None`; the idle toggle after a commit is asserted as eaten only
- `inv16_password_scope_before_typing_eats_no_key` (INV-16; test 4; guard, expected green)
- `inv16_sec01_idle_switch_to_password_without_focus_change` (INV-16, SEC-01, R2; test 5; guard, expected green)
- `inv16_c62_switch_to_password_while_composing_ends_the_composition` (INV-16, C-59, C-62, R4; test 6; expected red on the reset part)
- `e26_c61_refused_reread_while_composing_resets_the_engine` (E-26, C-61, C-93, R3, R5; test 7; expected red)

Not covered by these tests: C-15 (Ctrl+Delete) via C-59, and the re-read at a Shift tap (R3). They are left to the Coder's unit tests and the manual check. No existing test or assertion changed; no product code or test seam. `tests/acceptance/Cargo.toml` gains the `windows` features `Win32_System_Com`, `Win32_System_Ole` and `Win32_System_Variant` (same pinned crate; `Cargo.lock` unchanged).

Acceptance baseline (superseded): `e3e91947d943f04150a47b9709a05c7c2b5c103f` (2026-12-28). CI run 52272889263: all 8 tests INCONCLUSIVE at setup. The TIP's `ActivateEx` returned E_INVALIDARG with both client ids (real `AdviseKeyEventSink` refuses a text service TSF did not activate, most likely). Re-baselined with the proxy thread manager.

Acceptance baseline: `771d31d7f5f39617befabb92a01603d5898c31b1` (2026-12-28), candidate, red to be confirmed on Windows CI (windows-2025, seam step). Expected: the control and the two INV-16 guards green; the other five red; any INCONCLUSIVE sends the fix back to D-2.

**Red confirmed (fix 0006):** same job 161665931784 on `29790d1`. Control and both INV-16 guards green; the five reproducing tests red for the predicted reasons. OnEndEdit after the TIP's own write reports `InWriteSession(TIP tid) = true`, and `KeyDown('i')` without a refresh returns eaten=FALSE with text still `n`.

Coder checkpoint (fix 0006): the commit that adds this line, 2026-12-28, trigger: first Coder round.

**Coder Notes (fix 0006, C-59):**

### Iteration 1 — 2026-12-28 10:46
- **Triggered by:** initial invocation (fix path step 3; no `coder_feedback.md`). Baseline `771d31d`, checkpoint `53bf3e3`. Decisions: D-2 A, D-3 (i), D-4 (R4 and R5 confirmed). Fix note `fix_notes/0006-c59-keys-dropped-while-composing.md`, §3 R1 to R6.
- **Implemented:** `crates/rpy-tip/src/service.rs` only. `edit.rs`, the workflow, `design.md`, the fix note, the acceptance tests and `Cargo.toml`/`Cargo.lock` are unchanged.
  - R1, R2: `ContextSink::OnEndEdit` asks `ITfContext::InWriteSession(tid)` on the context it was given (`ended_own_write`). Only a TRUE answer leaves the policy fresh (`marks_stale`). Any other answer, and any failure to ask (including an unborrowable state), marks it stale. No `core.state` borrow is held across the COM call.
  - R2 (no silent loss): when `core.state` is borrowed during OnEndEdit, the foreign change is recorded in a new `Core::foreign_edit: Cell<bool>` (`mark_stale`). `fold_foreign_edit` moves it into `policy_stale` before each key or shift decision reads the staleness, and clears the flag only when the state could be borrowed.
  - R3: `key_down` re-reads a stale policy while composing (idle keeps its unconditional refresh). `toggle_script` re-reads a stale policy in both states. The Shift tap (`feed_shift`) re-reads a stale policy in both states. `test_key` keeps its refresh and gains only the fold.
  - R4, R5: a private `Gate` (`gate`, `gate_now`) decides once the policy is fresh: `Decide`, `Pass` (idle, not allowed), or `PassAndEnd` (composing, not allowed, or stale after a refused read). `PassAndEnd` calls the existing `composition_terminated` (engine reset without learning, composition and context refs dropped, window hidden, UI element ended, inline text left). The key is not eaten.
- **Assumptions made:**
  - The red CI log (`29790d1`, `/tmp/j3.log`) shows `InWriteSession(TIP tid) = TRUE` in OnEndEdit after the TIP's own write, so the test is reliable for TIP-owned sessions.
  - `ShiftTapDetector::feed` returns a tap only on a key-up, so the tap path is never reached from `OnTestKeyDown`. `OnTestKeyDown` therefore has no composition side effect, as INV-02 requires.
  - On R4/R5 the TSF composition object is not ended with `EndComposition`. It is dropped, as `focus_lost` does today (the precedent the task names). The fix note's "inline text stays" holds.
- **Deviations from plan:**
  - `toggle_script` re-reads only a stale policy when idle (the task's wording for OnPreservedKey). `key_down` keeps its unconditional idle refresh (SEC-01).
  - The original `key_down` idle check is now the shared `gate`. The defensive check inside the decision block is kept.
- **Flagged for Auditor:**
  - `OnTestKeyDown` does not end a composition, per INV-02. A strict host that calls only `OnTestKeyDown` (no `OnKeyDown`) after a password switch leaves the composition open until the next key decision, preserving the pre-fix behaviour for that case.
  - `OnTestKeyUp` can reach the Shift-tap path, which can now end a composition (R4). INV-02 names only `OnTestKeyDown`, so this is noted rather than changed.
  - A key that `keymap` does not map returns before the gate, so no re-read or end happens for it (no eat decision is taken for it).
  - A dropped `ITfComposition` (R4/R5, like `focus_lost`) is never ended by the TIP. A later host `OnCompositionTerminated` for it runs `composition_terminated` (pre-existing precedent).
  - Read-only sessions may themselves raise OnEndEdit (not verified on Windows). If so, a composing key after a read re-reads once. Only a cost, not a correctness issue.
  - **Not run here:** Linux cannot link the Windows test binary (`x86_64-w64-mingw32-dlltool` missing), so the new unit tests are type-checked by `clippy --all-targets` only. The unit tests and the eight `tip_tsf_host` tests are pending Windows CI (seam step, `--ignored`). The test-pass items in this section stay unchecked until CI.
- **Self-check:**
  - `cargo fmt --all --check`: pass.
  - `RC_EXE=/bin/true CC_x86_64_pc_windows_gnu=true AR_x86_64_pc_windows_gnu=true cargo clippy --target x86_64-pc-windows-gnu --locked -p rpy-tip --all-targets -- -D warnings`: pass. Same with `--features test-seam`: pass.
  - `cargo test -p rpy-acceptance --locked`: pass on Linux. The `tip_tsf_host` tests are Windows-only and `#[ignore]`, so none run here.
  - rpy-tip unit tests and the eight host tests: pending Windows CI.

### Audit — fix 0006, Auditor (Fix path step 4), 2026-12-28
- **Verdict:** PASS on the Coder's diff (no `coder_feedback.md`). **Regression: pending CI** (windows-2025 run for `ac2b902`: rpy-tip unit tests and the eight `tip_tsf_host` tests with `--ignored`). Not complete until that run is green. One open item for the Architect and the user (below), not for the Coder.
- **Acceptance lock:** `git diff --stat 53bf3e3..ac2b902 -- tests .github`, `git diff --stat 771d31d..ac2b902 -- tests/acceptance/tests/tip_tsf_host.rs` and `git status --porcelain -- tests` print nothing.
- **Boundary:** HEAD = `ac2b902` (fix commit made by the orchestrator on checkpoint `53bf3e3`); stash empty; reflog after the checkpoint has only that commit; worktree clean before this record. `git diff --name-status 53bf3e3..ac2b902`: `crates/rpy-tip/src/service.rs`, `task.md` (both M). No deletion, no `.env*`/credential file, no manifest or lockfile change.
- **Scope / qualification:** within fix note §5 (`service.rs` only; `edit.rs` untouched). New items are private (`Core::foreign_edit` is a field of the crate-private `Core`; `marks_stale`, `ended_own_write`, `mark_stale`, `fold_foreign_edit`, `Gate`, `gate`, `gate_now` are private). No Section A, error-code, schema, dependency or trust-boundary change.
- **R1–R6 review:** R1/R2 `OnEndEdit` asks `InWriteSession(tid)`; only `Ok(TRUE)` leaves the policy fresh; any error or an unborrowable state counts as foreign. No `core.state` borrow is held across the COM call. A foreign change that arrives while the state is borrowed is kept in `foreign_edit` and folded in before every key, tap and preserved-key decision, so it is not lost (the pre-fix code dropped it). R3 re-read before the decision in `key_down` (composing + stale), `toggle_script`, `feed_shift`; idle `key_down` still re-reads every time (SEC-01, M-09); `test_key` keeps its refresh. R4/R5 `PassAndEnd` → `composition_terminated` (reset without learning, window hidden, UI element ended, inline text kept), key not eaten, so C-93/E-26 still fail closed. R6: `reload_settings_at_start`/`prepare_broker` still run only at composition start; `click`, `set_chinese`, `set_open`, `host_policy` and scope mapping unchanged. Re-entrancy: `composition_terminated` and `refresh_policy` borrow briefly, and the scope read is read-only, so no borrow is held across an edit session. **Password fields:** no new path eats keys. A composing key is eaten under a fresh policy only if no foreign session, focus change or refused read has happened since the last successful read in that field. The only gap is the §3 residual already accepted (a host change merged into the TIP's own session).
- **Open item (Architect + user; not a Coder defect).** In a strict host, which calls OnKeyDown only when OnTestKeyDown returned TRUE, the Password or refused re-read during a composition happens in `test_key`. `test_key` returns FALSE and leaves the engine composing and the window up, so R4/R5 never run there. Keys still reach the app and nothing is learned from the password field (the refreshed policy turns learning off; after a refused read no key is eaten). What is left is a candidate window still showing the pre-switch candidates, which a click can still commit (`click` does not check the policy, unchanged by R6). This lasts until the host ends the composition (C-62) or focus moves. The gap is in the note, not the code: R3 says "OnTestKeyDown keeps its current refresh", and §2 lists INV-02, read as "no side effects apart from the policy refresh", as something that must stay true. Ending the composition in `test_key` would break that reading. The Coder followed the stricter constraint and flagged it. The locked tests 6 and 7 use `Route::DownOnly` and do not cover this host order. This is not a regression against v0.1.0 or `53bf3e3` (same behaviour), but D-4 confirmed R4/R5 without limiting them to some hosts, so the Auditor cannot accept it as a residual. **Severity:** Low for privacy, Medium for conformance, because real TSF key routing (the message-hook path) is likely this strict order. **Options:** (a) the Architect amends the fix note so that R4/R5 also apply at OnTestKeyDown. INV-02 in `design.md` concerns the engine's `would_handle`, and `OnTestKeyUp` already has Shift-tap effects. This needs a locked test with a TestKeyDown-only route, a re-baseline, then a Coder round. (b) The user explicitly accepts it as a residual, recorded in the fix note.
- **Trace:** C-59, C-60, C-61, C-62, INV-16, E-26, C-93 → `service.rs` `OnEndEdit`/`marks_stale`/`ended_own_write` (R1, R2), `key_down`/`toggle_script`/`feed_shift`/`test_key` (R3), `gate`/`composition_terminated` (R4, R5) → `tip_tsf_host.rs` (8 tests, each naming its clause IDs) plus 6 private unit tests. No undocumented public behaviour added.
- **Lint:** `cargo fmt --all --check` passes. Windows-target clippy `-p rpy-tip --all-targets -D warnings` passes, with and without `--features test-seam`.
- **SAST:** no SAST tool is configured for this path. AI review of the diff found no critical or high issue. No new handles, listeners or retained COM references (`ended_own_write` keeps only the borrowed `ITfContext`).
- **Linux tests:** `cargo test -p rpy-acceptance --locked` passes (every binary 0 failed; `tip_tsf_host` is Windows-only and `#[ignore]`).
- **Open (blocking the release, not this audit):** Windows CI regression for `ac2b902`; the open item above; the manual check on the user's PC (fix note §6).

**Amendment items (fix note 0006 §10, 2026-12-28; within the approved D-4; re-baseline, then Coder round 2):**
- [x] **Reviewer, re-baseline:** add locked tests 6b, 7b, 8 and 9 to `tip_tsf_host.rs` (TestKeyDown-only password and refused-read routes; refused-at-test, granted-at-KeyDown; fresh-policy TestKeyDown guard); confirm red on windows-2025; record the new baseline SHA here
- [x] **TestKeyDown re-read during a composition (`rpy-tip`, `service.rs` `test_key`)**: a re-read that disallows composition or is refused returns FALSE and ends the composition as R4/R5 (reset without learning, window hidden, UI element ended, inline text kept); a fresh or allowed policy has no composition effect (fix note §10)
- [x] **One keystroke, one answer (`rpy-tip`, `service.rs` `key_down`)**: the OnKeyDown for the same keystroke after an OnTestKeyDown that ended a composition under R4/R5 is not eaten and starts no composition; the next keystroke follows the idle rule (fix note §10 R7)
- [x] The new and existing `tip_tsf_host` tests, the full acceptance suite (excluding `smoke/`) and every unit test pass; the diff stays within `crates/rpy-tip/src/service.rs`

**Re-baseline (Reviewer, 2026-12-28):** `tip_tsf_host.rs` gains `inv16_c62_password_while_composing_ends_it_at_testkeydown` (6b), `e26_c61_refused_reread_at_testkeydown_resets_the_engine` (7b), `c59_r7_refused_at_test_granted_at_keydown_is_not_eaten` (8) and `c59_fresh_testkeydown_has_no_composition_effect` (9, guard). 6b and 7b use a TestKeyDown-only route. The C-60 test fix: the isolated `data\` folder now gets a synthetic lexicon (发展/你/你好/好, Simplified text) and converter (发展→發展, 发→發) built with `rpy-dict`, instead of `target/rpy-data`. The real lexicon stores Traditional text (发展 is absent), so the script check could not tell the scripts apart. The check is now strict: a first commit without 发展/發展 fails. That the shipped lexicon may break C-19 is a separate issue, raised with the user. The assertions of the other 8 tests are unchanged.

Acceptance baseline (superseded): `771d31d7f5f39617befabb92a01603d5898c31b1`. Red confirmed on windows-2025, job 161665931784 (all 5 reproducing tests red for the predicted reasons, on 29790d1). With the first fix (`ac2b902`), 7 of 8 passed. The C-60 failure was the test-data defect fixed above. Superseded because of fix note §10.

Acceptance baseline: `d63320f3c63326f4a82a0b23f9789063c63a9ee2` (2026-12-28), candidate, red to be confirmed on Windows CI (windows-2025, seam step). Expected against `ac2b902`: 6b, 7b and 8 red; 9 and the original 8 tests green, including C-60 with the synthetic data.

Coder checkpoint (fix 0006, round 2): the commit that adds this line, 2026-12-28, trigger: amendment §10 (R4/R5 at OnTestKeyDown, R7).

### Iteration 2 — 2026-12-28 11:30
- **Triggered by:** amendment fix note §10 (R4/R5 at OnTestKeyDown; fresh OnTestKeyDown has no effect; R7 one keystroke one answer), after the audit of `ac2b902`. Baseline `d63320f`, checkpoint `cb9dbc8`. Round 1 is committed as `ac2b902`.
- **Implemented:** `crates/rpy-tip/src/service.rs` only.
  - `test_key` (OnTestKeyDown): a stale policy re-read during a composition that disallows composition, or is refused, calls `composition_terminated`, records the keystroke, and returns FALSE. Fresh or allowed policy: no composition effect.
  - R7: `Session::ended_at_test` holds the (vk, lparam) of that keystroke. `key_down` takes it first, before and independently of the Shift dedupe, and returns FALSE with no re-read and no composition start. It is cleared by any other OnTestKeyDown or OnKeyDown, by key up (`OnKeyUp` and `OnTestKeyUp`, since strict hosts send key up to the latter), by focus loss and by deactivation. Auto-repeat has a different lparam and is not refused.
  - `gate(...)` takes a `reread` flag. A composition ends only when a stale policy was re-read in that decision and the result disallows it or is refused. A closed IME is not in that set; `set_open` already ends the composition (C-64).
- **Assumptions made:** strict hosts deliver key up to OnTestKeyUp, so clearing there is what stops a stale record. A record is cleared by any key up, not only the matching one.
- **Deviations from plan:** none to §10. `toggle_script` and the Shift tap take the same `reread` flag. The round 1 Flagged item about OnTestKeyDown not ending a composition is withdrawn, as §10 requires.
- **Flagged for Auditor:**
  - R7 is by (vk, lparam). A host that sends a key up of another key between OnTestKeyDown and OnKeyDown clears the record, and the OnKeyDown then composes normally. This is intended (a key up ends the keystroke).
  - An unmapped key returns before any re-read or end, as in round 1.
  - Tests 6b, 7b, 8, 9 and the rest run only on Windows CI.
- **Self-check:**
  - `cargo fmt --all --check`: pass.
  - Windows clippy `-p rpy-tip --all-targets -D warnings`: pass, and with `--features test-seam`: pass.
  - `cargo test -p rpy-acceptance --locked`: pass (265 passed, 0 failed, exit 0). The `tip_tsf_host` tests are Windows-only and `#[ignore]`.
  - rpy-tip unit tests (7 new bookkeeping and gate tests) and tests 6b, 7b, 8, 9: pending Windows CI.

### Audit — fix 0006 round 2, Auditor (Fix path step 4), 2026-12-28
- **Verdict:** PASS on `4334ab4` (no `coder_feedback.md`). **Regression: pending CI** (windows-2025: rpy-tip unit tests, all 12 `tip_tsf_host` tests with `--ignored`). Supersedes the round 1 open item, which §10 resolves.
- **Lock / boundary / scope:** `git diff --stat d63320f..4334ab4 -- tests .github` and `git status --porcelain -- tests` print nothing. HEAD = `4334ab4`; stash empty; reflog after `cb9dbc8` has only the fix commit; `git diff --name-status cb9dbc8..4334ab4`: `service.rs`, `task.md` (M). No dependency, manifest or lockfile change; new items private.
- **§10 / R1–R7 review:**
  - `test_key` ends the composition only when it re-read a stale policy while composing, and the read disallowed composition or was refused. A fresh policy, or one that re-reads as allowed, has no effect on the composition.
  - **R7 record lifetime:** `ended_at_test` is set only on that path. It is cleared by any other OnTestKeyDown, any OnKeyDown, OnKeyUp and OnTestKeyUp, focus loss and deactivation.
  - **Fast typing and rollover:** normal typing never sets the record, so there is no effect. Each message's test/down pair is handled before the next message.
  - **Auto-repeat:** lparam differs, so it is not refused.
  - **Shift taps:** the detector is still fed before the R7 return.
  - **Closed IME:** `Pass` while composing, since `set_open` already ends the composition (C-64).
  - **Password fields:** every new branch returns FALSE, and no path eats more keys than before.
  - **Borrows:** short, and none held across `refresh_policy`, `composition_terminated` or `end_list`.
- **Non-blocking (Low):** a host that calls OnTestKeyDown twice for one keystroke (refused, then granted) gets FALSE, then TRUE from the second call, while that keystroke's OnKeyDown returns FALSE (R7). The key reaches the app once; no double character, no eaten password key. Suggest that `test_key` answer FALSE while a record for the same keystroke is pending; not covered by the locked tests. Also a record survives a key up only if the host delivers none (not realistic).
- **Trace:** §10 R4/R5 at OnTestKeyDown, R7, C-59, C-62, INV-16, E-26 → `test_key`, `gate`, `ended_at_test` helpers, `key_down` → tests 6b, 7b, 8, 9 (lines 2528–2674) plus 7 unit tests.
- **Lint / SAST:** `cargo fmt --all --check` pass; Windows-target clippy `-p rpy-tip --all-targets -D warnings` pass, plain and `--features test-seam`. No SAST tool configured; AI review found no critical or high issue.
- **Linux:** `cargo test -p rpy-acceptance --locked`: 265 passed, 0 failed.
- **Out of scope (recorded by the orchestrator):** the shipped lexicon stores Traditional text (C-19, since v0.1.0).

**Re-baseline (Reviewer, 2026-12-28, user report: after a window switch full pinyin cannot be typed, any program; uncommitted, the orchestrator commits it):** `tip_tsf_host.rs` gains four locked tests. The harness now supports several documents (`Options::extra_docs`, `Host::switch_to` with the key sink's OnSetFocus FALSE/TRUE of a window switch), activating the TIP in an already focused document (`Options::activate_after_focus`), and the application's `OnLayoutChange(TS_LC_CHANGE)` plus a late `OnSelectionChange`. The assertions of the existing 16 tests are unchanged.
- `c59_c61_c62_two_documents_compose_after_each_focus_change`: green expected now; red before the fix (`af1177f`) on the KeyDown-only route.
- `c62_c59_focus_change_while_composing_then_compose_in_the_new_document`: green expected now; red before the fix on the KeyDown-only words (the C-62 part was green).
- `c58_c59_tip_activated_in_a_focused_document_composes_before_and_after_a_switch`, the user's sequence: green expected now. Before the fix it was green before the switch (`activate` advises no edit sink) and red after it on the KeyDown-only route.
- `c59_c61_late_layout_and_selection_notifications_keep_composing`: green expected now; red before the fix on both routes, provided TSF reports the late `OnSelectionChange` as an edit.
- New baseline SHA: `751d73e9d1edad3dcc7589afc7af5d19dd7ccf4b`; green on windows-2025 (CI run 52284836124).

### Regression and manual check closed: fixes 0005 and 0006 (orchestrator, 2026-12-29)
- **Windows CI:** run 52284836124 on `751d73e` is green in every job, including the unit tests, the acceptance suite (debug and release) and the seam step with `broker_c47_read` and `tip_tsf_host`. This closes the "pending CI" entries above for `29790d1`, `ac2b902` and `4334ab4`; `crates/` has not changed since `4334ab4`.
- **Manual check (user's PC):** all required items of `release_checklist.md` pass, reported by the user on 2026-12-29. Optional items C3 and D1-D3: not run.
- **Not done:** the smoke suite on a staging VM, and publishing v0.1.1.

---

# Release 0.1.2

> **Workflow:** Standard SDLC, full workflow for batch 1; Fix path for batch 2 (after batch 1)
> **Source of truth:** batch 1: `design.md` revision 5. Batch 2: `fix_notes/0007-c58-context-sinks-and-focus.md`
> **Status:** both approved by the user on 2026-12-31 ("計劃核準"), with Q-14, Q-15 defaults and fix note D-2
> **Revision 6 of `design.md`** (low memory use, three Reviewer findings) extends batch 1 and was **approved by the user on 2026-12-31** ("approved"). It is the source of truth for batch 1
> **Branch:** `claude/project-thread-2ldnaq`, based on main `2329338` (v0.1.1)

## 0.1.2 Acceptance Baseline (filled by the Reviewer)
<!-- Read-only for the Coder. On re-baselining, add a new line; never delete earlier lines. The SHAs at the top of this file belong to earlier releases. -->
- **Directory:** `tests/acceptance/`
- **Baseline:** `1878ca14976de422c8c6a68a2dd30e032a6e9b64` (2026-12-31, design.md revision 6, batch 1; red as expected before coding)
- **Re-baseline:** `033884fdafe091ab75a7850746957479cbef3b52` (2026-12-31, `engine_script.rs` INV-07/INV-18 property: a commit with a Literal segment learns nothing (C-15); defect reported by the Coder)
- **Baseline (batch 2, fix 0007):** `cf1ed5806c5fd52fcacbd7deb873b086c98ccddf` (2026-12-31, `tip_tsf_host.rs` fix_notes/0007 §6: A1, A2, B1, B2, B3 push/pop and pop elsewhere red before the fix; the C-62 push guard green; Windows CI seam step, `--ignored`)
- **Phase 1.5 notes (Reviewer, design.md revision 6, 2026-12-31):**
  - New test binaries: `dict_rev6.rs` (C-27 revision 6, INV-23 portable), `tip_data_share.rs` (C-102 through `rpy_tip::data::load_system`, portable, one data directory per test), `memory_c101.rs` and `memory_c102.rs` (release-only, real data, one test each with the counting allocator in `src/counting.rs`). Changed: `dictc_rev5.rs` and its Rime fixtures (C-96 revision 6), `real_data.rs` (INV-21 closed list of five, INV-23 on `system.rpylex`). `rpy-tip` is now a dev-dependency of `rpy-acceptance` on every target.
  - Stub: `rpy_tip::data::SystemData.simplifier` (always `None` today).
  - CI: the Windows `lint-test` step "Acceptance tests (release, real data)" already runs `memory_c101`, `memory_c102` and `tip_data_share` once it builds `t2s.rpyconv` and sets `RPY_T2S_CONVERTER` (Build pipeline item). C-101 on Linux (B.7) is not wired yet: the Coder adds a Linux job step that builds the three data files with `rpy-dictc` and runs `cargo test -p rpy-acceptance --release --locked --test memory_c101` with the three variables (see the Build pipeline item). `memory_c102` and `tip_data_share` also run on Linux.
  - Today's code, measured by `memory_c101` (Linux, release, data built by today's `rpy-dictc`; `t2s` is a 51,813 B stand-in built from the vendored TS files, because `--direction t2s` does not exist yet): `system.rpylex` 8,208,525 B, kept 18.67 MiB, peak 38.89 MiB; `s2t.rpyconv` 1,192,709 B, kept +4.00 MiB, peak +7.09 MiB over what was loaded before it; `t2s` +0.13 MiB kept, +0.22 MiB peak. All three: kept 22.79 MiB (limit 16), peak 38.89 MiB (limit 40), after drop 750 to 806 B over two runs (limit 64 KiB).

## 0.1.2 Coder Checkpoints (filled by the orchestrator, before each Coder invocation)
<!-- Read-only for the Coder. Trigger: initial | rejected by <phase> | re-baseline | Phase 1 revision. The fourth "rejected by" needs the user's decision. -->
- **Checkpoint SHA:** `7488e4456bdfe6a3d4bc53f2c1de8b650b025a7d` — 2026-12-31 — batch 1, invocation 1 — initial. Run on branch `claude/project-thread-2ldnaq` in an isolated cloud container, which stands in for the dedicated worktree
- **Checkpoint SHA:** `f9434aa8f0e56b534598c2541a2713198f586d63` — 2026-12-31 — batch 1, invocation 2 — re-baseline (033884f) + incomplete handoff from invocation 1: the C-97 霉 row (not a rejection)
- **CI red run, batch 2 (2026-12-31, eb549d4, run 52971957171):** the six fix 0007 defect tests fail for the expected reasons, none INCONCLUSIVE; the guard and the 18 earlier TSF host tests pass
- **Checkpoint SHA:** `0d96588e300eb09018f37d14d1314f889696734d` — 2026-12-31 — batch 2 (fix 0007), invocation 1 — initial
- **Checkpoint SHA:** `13af51c7114d67b9ec93de258b8c58a1cd2cd51e` — 2026-12-31 — batch 2 (fix 0007), invocation 2 — rejection 1: Windows CI on 83bfb0a, 6 TSF host tests failed (coder_feedback.md)

## 0.1.2 Batch 1: Simplified output and multi-reading words (design.md revision 5)

**Prerequisite (orchestrator, before Phase 1.5)**
- [x] Vendor OpenCC `data/dictionary/TSCharacters.txt` and `TSPhrases.txt` into `data/sources/opencc/`, from the pinned commit `f850085cf06f08a0a952336b60eccd9d182ab082`. Add path, upstream and sha256 to `SOURCES.toml`, and extend its `use` line (B.1a)

**Notes for the Reviewer (Phase 1.5)**
- `LexiconSet` gains the field `simplifier`, so test code that builds it field by field must be updated (for example `engine_latency.rs`, `rpy_acceptance::set`).
- `tip_tsf_host.rs` writes its synthetic converter with the id `tip-tsf-host-s2t`. C-66 now needs `s2t`, or the TIP rejects the file (E-04).
- C-24, C-98 and the real-data parts of C-19, C-94 to C-97, INV-21 and INV-22 need `RPY_T2S_CONVERTER` in CI, besides the two existing variables. Add multi-reading inputs to the C-24 test.
- Measured limits (C-24, C-98) and the 1,000-word checks (C-96, INV-22) have not been run yet. If one cannot be met, return to Phase 1. Do not loosen the test.
- Revision 6, change: the INV-21 test allows exactly the five listed texts, each with its listed output. New C-96 cases: a weight without `%`, and a character whose kept readings all have share 0.
- Revision 6, add: C-101 (own test binary, counting allocator, Linux and Windows), C-102 (Windows, `rpy_tip::data::load_system`), INV-23 (portable property test, plus a release run on real data), and C-27 (a changed body makes `from_bytes` itself return E-05).
- Revision 6, stub: `SystemData` gains the field `simplifier`. The C-101 test needs the three data variables in every CI job that runs it.
- Expected result before coding: the C-101 and C-102 memory tests are red. INV-23 can be red for long abbreviations, because today's reader stops at 1,024 partial matches per step; parts of it may already pass.

**Core implementation**
- [x] Ran the acceptance suite before writing code: the new tests are red
- [x] **Compact data (`rpy-dict`, revision 6)**: C-27, C-101, INV-23, INV-08. Lexicon and converters, user layer included; no `unsafe`, no new dependency; C-24 and C-98 still hold
- [x] **Shared data (`rpy-tip`, revision 6)**: C-102, C-66. One copy per process, released on `Deactivate`
- [x] **Engine (`rpy-engine`)**: C-09 to C-11, C-14, C-15, C-18, C-19, C-25, C-94, INV-07, INV-18, INV-22. Both converter directions, source text for learning, 著 by reading, duplicates removed by displayed text
- [x] **Dictionary (`rpy-dict`)**: C-25, C-27, C-95, INV-08. `CompiledConverter` in both directions, `meta()`, `is_simplified`; file format version stays 1. No change to the user store (C-29, C-100)
- [x] **Dict compiler (`rpy-dictc`)**: C-28 (`--direction`, `--t2s-phrases`, `--t2s-chars`), C-96, C-97
- [x] **TIP (`rpy-tip`)**: C-66. Loads `t2s.rpyconv`, checks each converter's id, reports each failure; the script switch still re-renders at once (C-18)
- [x] **Build pipeline (`sdlc-ci.yml`, `installer/build-msi.ps1`)**: both CI jobs build `t2s.rpyconv` and pass the new `rime` flags; `t2s.rpyconv` is a required installer input; the checksum file has LF (C-99)
- [x] **CI, C-101 on Linux (B.7, revision 6)**: a Linux job builds `system.rpylex`, `s2t.rpyconv` and `t2s.rpyconv` with `rpy-dictc` and runs `cargo test -p rpy-acceptance --release --locked --test memory_c101` with `RPY_SYSTEM_LEXICON`, `RPY_S2T_CONVERTER` and `RPY_T2S_CONVERTER` (Reviewer note in the 0.1.2 Acceptance Baseline)
- [x] **Installer (`installer/RustPinyin.wxs`)**: C-84, a component with its own fixed GUID for `data\t2s.rpyconv`; `s2t.rpyconv` stays
- [x] All acceptance tests pass (debug and release): debug 339 pass, 19 ignored (CI-only); release 356 pass, 2 ignored (CI-only, need `RPY_SMOKE_MSI` or Windows)

**Unit tests**
- [x] Engine: display in both scripts, 著 by reading, mixed runs, duplicates, learning and forgetting the survivor
- [x] Dictionary: `is_simplified`, `to_simplified`, `meta()`
- [x] Dict compiler: common readings, all readings rare, equal shares, weights, the bound of 8, the tie rule, normalised keys
- [x] TIP: a missing, corrupt or wrong-direction converter
- [x] Revision 6: compact reader (empty, unsorted and duplicate entries, long texts, first and last entry); sharing, release and retry after a failure
- [ ] All unit tests pass (not checked: `rpy-broker` `rules::tests::paths_must_be_absolute_local_files` fails on Linux; pre-existing, Windows-only crate, not modified in this batch; its unit tests run on the Windows CI and were not run on Windows here. All other unit tests pass)

**Checklist before handoff to the Auditor**
- [ ] All items above checked off; linter clean; full acceptance suite passes
- [x] Nothing in the acceptance directory created, modified or deleted
- [x] Component boundaries match `design.md` Section B; no new dependency
- [x] No store, protocol or file-format version changed (C-100)
- [x] Recorded here: entry count, file sizes, load time (C-98), C-24 p99 in both scripts, and the memory kept and the peak while loading (C-101), each next to the 0.1.1 value
- [x] No hardcoded secrets, debug output or typed text in logs; new files listed in the summary

### Audit — 0.1.2 batch 1, Auditor (Standard Phase 3), 2026-12-31 13:05
- **Verdict:** PASS on `f9434aa` plus the uncommitted round 2 (`rpy-dictc/src/main.rs`, `rpy-engine/src/engine.rs`, `task.md`). No `coder_feedback.md`. **One open decision before the Publisher (A-1 below, routes to Phase 1 if it is made blocking).** Windows-only parts are pending CI (list at the end).
- **Lock:** `git diff --stat 033884f -- tests/acceptance` and `git status --porcelain -- tests/acceptance` print nothing.
- **Boundary:** HEAD = `f9434aa` = the latest checkpoint; stash empty; reflog has nothing after the checkpoint commit (12:52:58). `git diff --name-status f9434aa`: `crates/rpy-dictc/src/main.rs`, `crates/rpy-engine/src/engine.rs`, `task.md` (M). No untracked files, no deletion, no `.env*` or credential file. `Cargo.toml`, every crate manifest and `Cargo.lock` are unchanged since `7488e44`, so no new dependency. `crates/rpy-broker` is unchanged since `origin/main`, so its failing Linux unit test (`rules::tests::paths_must_be_absolute_local_files`) is pre-existing. The Auditor cannot see damage outside the worktree.
- **Lint:** `cargo fmt --all -- --check` passes. `cargo clippy --workspace --exclude rpy-broker --all-targets --locked -D warnings` passes (only the `rpy-ctl` manifest warning, which was already there). Windows-target clippy (`-p rpy-tip -p rpy-dict -p rpy-engine -p rpy-dictc --all-targets -D warnings`) passes.
- **Tests (Linux, real data in `target/rpy-data`):** acceptance debug 339 passed, 19 ignored; release 356 passed, 2 ignored. Unit tests for `rpy-dict --all-features`, `rpy-engine`, `rpy-dictc`, `rpy-tip` and `rpy-core`: all pass.
- **SAST:** semgrep could not run (the proxy blocks `semgrep.dev`). AI review of the diff found no critical or high issue. There is no `unsafe` in `rpy-dict`, `rpy-engine` or `rpy-dictc`, and no unchecked index or `unwrap` in the new reader code that hostile input can reach. Varints stop at 64 bits and reads past the end give `None`. Offsets use `u32::try_from`, the record count is bounded by the file size, and the `u16` count and syllable reads are bounds-checked.
- **C-102 review (B.7a):** activation gets the data only through `load_system`. The lock covers only the file reads and the parsing: no COM, window or TSF call, and no `DllMain` path takes it. A poisoned lock is still used, and the map is updated only after a load succeeds, so a failed or panicked load is not remembered. `Deactivate` clears `engine`, `system`, `converter` and `simplifier`, and no other clone exists (`service.rs` 344-347, 436-438, 857-860, 569-575). An activation that fails after loading drops its local copy. The shared map is a `OnceLock<Mutex<…>>` of `Weak` entries and does not touch `register::Alive`, so `DllCanUnloadNow` is unaffected. When the DLL unloads, only the map's own small allocation leaks. Files are read whole and closed at once.
- **C-19/C-94/C-95 review:** `render` converts runs of consecutive lexicon pieces and passes literal pieces through unchanged. In Traditional, only words where `is_simplified` is true join a run. 著 becomes 着 per piece, by its own syllables, before `to_simplified`. Duplicates are removed by (source text, syllables) before rendering and by displayed text afterwards. Learning uses the source text, and any literal part (from a segment or from the candidate) blocks learning (C-15). Forgetting keeps the survivor's source.
- **C-96/C-97 against the design.md text:** steps 1 to 6 match: the 5% threshold, a weight without `%`, a line with no weight counting as 100%, the highest share when all readings are rare, the 著/着 split, rounding down per character, a highest share of 0, a minimum of 1 unless the weight is 0, the beam of 8 ordered by (weight, syllables), and no reading derived for a single character. The six Taiwan rows, normalised `s2t` values, `t2s` keys with their normalised form added, and the tie rule (V must have the same essay weight; the raise saturates and comes before step 4) all match. The CLI usage errors for `--t2s-*` and `--direction` match.
- **Real-data sample (dump by the Auditor):** see the table in the Auditor report. Simplified and Traditional show 学习/學習, 国家/國家, 没有/沒有, 嘟嘟, 重要, 银行/銀行, 看着/看著, 著作, 使得, and 了解 (with 瞭解 second in Traditional). 於是, 老闆 and 製作 rank first in Traditional and are merged in Simplified. 着急, 著名, 倒霉 (in both scripts), 頭髮, 發展, 證明了 and 傢伙 are as C-19 and C-94 say. The rankings that look odd (時的 ahead of 是的, 鐘腰 third for zhongyao) follow the upstream essay weights (是的 776, 時的 19476, 鐘腰 121). They are not a code defect.
- **Installer/CI:** the `T2SConverter` component has its own new fixed GUID (unique in the repo) and is in `DataFiles`. `build-msi.ps1` requires `t2s.rpyconv` and writes the checksum with `[IO.File]::WriteAllText(…, "…`n", ASCII)`: an absolute path, LF, no BOM on both Windows PowerShell and pwsh. `sdlc-ci.yml`: both Windows jobs build `t2s.rpyconv` and pass both `--t2s-*` flags, and the release acceptance step gets `RPY_T2S_CONVERTER`. The new `c101-linux` job uses the same SHA-pinned checkout with `persist-credentials: false` and `--locked`. No check is weakened.
- **Trace:** every revision 5 and 6 clause (C-09, C-14, C-15, C-18, C-19, C-23 to C-25, C-27, C-28, C-66, C-84, C-94 to C-102, INV-07, INV-08, INV-18, INV-21 to INV-23, E-04, E-05) has code and at least one acceptance test that names it. C-84 (the MSI part), C-98 (MSI size) and C-99 are CI-only. Backward: every new public item maps to a clause (`data::SIMPLIFIER` → C-66; `CompiledLexicon::is_empty` is an allowed helper). `with_mei_last` → C-97 霉.
- **Advisory (not blocking Phase 3):**
  - **A-1 (Medium, decision needed before the Publisher).** Per-lookup work in `lexicon.rs` `Store::descend` (≈389-440) now grows with the size of the user layer: the 0.1.1 1,024-node frontier guard (SEC-19) is gone. Measured with a crafted user layer of 200,000 entries (the C-30 store maximum, which `Import` can fill), 16 syllables each from the z-initial syllables, with abbreviation on: one keystroke of `zzzz…` takes 5 ms at 4 keys, 50 ms at 7, 180 ms at 10 and 0.9 s at 16. 0.1.1 (`7488e44`) takes at most 16 ms for the same input. The fuzzy and full-pinyin variants stay under 3 ms. No clause is broken: C-24 covers only the system data, and C-23's 10,000 limit is on returned entries. Bounding the work, however, conflicts with INV-23's "exactly the entries" for any accepted entries, so a fix needs Phase 1 (a work bound, or a C-24 variant with a maximum-size user layer), then Phase 1.5.
  - **A-2 (Low).** `lexicon.rs` `Store::build` checks `count > file.len()`, but its comment says that every record takes at least 9 bytes (it is 20). A crafted header can therefore make `Vec::with_capacity(count)` reserve 4 × file size (up to 128 MiB for a 32 MiB section) before parsing fails. Suggested: `count > (file.len() - body_start) / 20`.
  - **A-3 (design wording).** design.md line 408 describes the pinned `s2t` 霉 row as if upstream already lists 霉 as a value. Upstream does not. The Coder makes the statement true with a build rule (`with_mei_last`, s2t only). The Architect should reword it as a rule in the next revision.
  - **A-4 (Publisher item, as listed).** `NOTICE` and `licenses/NOTICE` name only the ST files and `s2t.rpyconv`. `t2s.rpyconv` (from `TSPhrases.txt`/`TSCharacters.txt`) needs its attribution line before any MSI is released. The Apache-2.0 text is already shipped, so this is not needed for Phase 3.
  - **A-5 (informational).** The 193 dropped words are higher than the design note's "about 100" (162 contain `·`). The note is not contractual.
- **Only Windows CI can prove:** all `rpy-broker` unit tests; `tip_tsf_host` with the `t2s` converter; `tip_unload`/`DllCanUnloadNow`; `install_acl`; `major_upgrade`; `broker_c47_read`; the MSI build with the new component (C-84); C-98 MSI ≤ 20 MiB; C-99 `.sha256` on the built MSI; C-24 p99 and C-98 load time on the reference runner; the first run of the `c101-linux` job.

**Release (Publisher, after both batches)**
- [x] Version 0.1.2; `CHANGELOG.md` (remove the two "Planned for 0.1.2" limitations), `README.md` build commands, `walkthrough.md`, licence attribution for the new OpenCC files (Publisher preparation, 2026-12-31; CHANGELOG entry still dated "Unreleased")
- [ ] Upgrade and downgrade check with words learned under 0.1.1 (B.4)
- [ ] `sha256sum -c` accepts the released `.sha256` file (C-99)
- [ ] Smoke or manual check: J-05, J-10, and 看着 / 著作 in Simplified
- **Release 0.1.2, Publisher preparation (2026-12-31):** version, CHANGELOG, README, walkthrough, NOTICE and `release_checklist.md` (rewritten for v0.1.2) are done as files. Nothing is committed, merged, tagged or deployed. CVE scan: `osv-scanner` runs in CI (`dependencies` job passed on `83bfb0a`); no tool was installed here. The three open items above need the user's PC (`release_checklist.md`) and the CI-built MSI.
- **User decisions (2026-12-31):**
  - **A-1 accepted as a known limitation** ("維持現狀,列為已知限制"): with abbreviation on and a user dictionary of about 200,000 unusual entries, a key press can take up to about 0.9 s. No work bound is added; it is listed in the CHANGELOG.
  - **No clean VM** ("先不建立虛擬機"): the user chose not to set up a Windows 11 VM. The smoke suite is not run on a clean VM, and the manual checklist stands in for it. Listed in the CHANGELOG.

## 0.1.2 Batch 2: Fix 0007, context sinks and focus (Fix path)
<!-- Violated clauses: C-58, C-72, INV-16, C-61, C-62. Must stay true: C-59, C-60, C-63, C-68, C-93, E-26, INV-15, fix 0006. -->
- [x] **Reproducing tests (Reviewer):** fix note §6, red on Windows CI, committed as a new baseline
- [x] **Activation (`rpy-tip`, `service.rs`)**: the focused context's edit and layout sinks are advised from activation on (R1, R2)
- [x] **Context push and pop (`rpy-tip`, `service.rs`)**: no effect for a document without focus; a context change for the focused one; unknown focus fails closed (R3 to R5; pop subject to D-2)
- [ ] The new tests, the full acceptance suite (excluding `smoke/`) and every unit test pass (regression check)
- [x] The diff stays within `crates/rpy-tip/src/service.rs` (scope check)
- [ ] **Manual check (user's PC):** right after Win+Space in Notepad and in a browser, the candidate window follows scrolling

### Audit — fix 0007, Auditor (Fix path step 4), 2026-12-31
- **Verdict:** PASS on `83bfb0a` (HEAD, the Coder's work committed unchanged on checkpoint `0d96588`). No `coder_feedback.md`. **Regression: pending CI** (conditions below).
- **Lock / boundary / scope:**
  - `git diff --stat cf1ed58 -- tests/acceptance` and `git status --porcelain -- tests/acceptance` print nothing.
  - The working tree is clean and the stash is empty. The reflog after `0d96588` holds only the commit `83bfb0a`.
  - `git diff --name-status 0d96588..HEAD`: `crates/rpy-tip/src/service.rs` and `task.md` (M).
  - Every new item is private, so no public interface, error code or protocol changes. There is no manifest or lockfile change, and no file from fix note §4 is touched.
- **R1–R6 review:**
  - **R1:** `advise_focused_sinks` runs as the last step of `activate`, after the engine, the policy (stale) and the state are set and the borrow is dropped. Nothing after it can fail, so a failed activation never leaves sinks behind. A failed advise is ignored. With no focus, or an error, nothing is advised, and `OnSetFocus` advises as before. The policy stays stale, so the first key reads the scope (INV-16).
  - **R2:** `advise_context_sinks` and `unadvise_context_sinks` are unchanged. Taking the cookies ensures each cookie is unadvised once. Every advise site is the top context of the focused document. `deactivate` unadvises first.
  - **R3 to R5:**
    - `change_of` is pure. Documents are compared by IUnknown identity.
    - `Elsewhere` (focus on another document, or no focus while the owner is known) touches nothing: composition, engine, window, policy, Shift detector, the fix 0006 `ended_at_test` record and the sinks all stay.
    - `Focused` gives `follow_top`: `focus_lost` (C-62), then the sinks and the policy from the new top.
    - Any `Failed`, an `Absent` owner, or a null `pic` gives `fail_closed`: reset without learning, sinks removed, `policy_stale = true`, so the next key re-reads the policy before eating (R5, INV-16).
  - **Null vs error:** checked against windows-core 0.101.0. `from_abi` on null gives `Error::empty()` (code S_OK). The wrapper's `.and_then` passes S_FALSE through. So `answer()` maps S_OK or S_FALSE with null to `Absent` and a failing HRESULT to `Failed`, and the unit test covers both.
  - **Pop:** `pick_top` skips a popped context that `GetTop` still reports, by identity. It then reads `EnumContexts`, bounded to 64 entries, with any error giving `Failed`. Exactly one remaining context is the top, zero means `Absent` (behaves as losing focus), and more than one fails closed.
  - **R6:** `test_key`, `key_down` and the 0006 rules R1–R7 are unchanged. `focus_lost` clears the same fields as before.
- **Borrows / re-entrancy:** `context_changed` clones the thread manager out before any COM call. `GetFocus`, `GetDocumentMgr`, `GetTop`, `EnumContexts`, `AdviseSink` and `UnadviseSink` run with no `RefCell` borrow held. `refresh_policy` keeps its existing borrow pattern. Both sinks still run under `guard`, with the poisoned check first (C-68).
- **Non-blocking (Low):**
  - After `fail_closed`, no sinks are on any context until the next focus change. R5 accepts this (the policy is stale, so no key is eaten), but layout changes are missed until then.
  - Whether `ITfContext::GetDocumentMgr` still names the owner inside `OnPopContext` is TSF behaviour that cannot be read from the code. If it answers null, every pop fails closed, and the two B3 tests stay red. CI decides this.
- **Lint:** `cargo fmt --all -- --check` passes. Windows-target clippy `-p rpy-tip --all-targets -D warnings` passes, both plain and with `--features test-seam`. Portable suites: the Coder's run stands (`service.rs` is `cfg(windows)`). No SAST tool reachable; AI review found no critical or high issue.
- **CI conditions (windows-2025, on `83bfb0a`):**
  - The six fix 0007 tests in `tip_tsf_host.rs` pass with `--ignored`: `c58_c72_fix0007_a1_activated_in_a_focused_document_window_follows_layout`, `c61_c62_fix0007_b1_push_on_a_document_without_focus_keeps_the_composition`, `c58_c72_fix0007_b2_push_on_a_document_without_focus_keeps_the_sinks`, `c58_c72_fix0007_b3_push_and_pop_on_the_focused_document_then_layout`, `c61_c62_fix0007_b3_pop_on_a_document_without_focus_keeps_the_composition` and `c62_fix0007_guard_push_on_the_focused_document_ends_the_composition`.
  - The other `tip_tsf_host` tests pass, the fix 0006 tests and `c58_c59_tip_activated_in_a_focused_document_composes_before_and_after_a_switch` among them.
  - The full acceptance suite passes (debug and release, excluding `smoke/`), and so do all unit tests, `rpy-tip` and `rpy-broker` included.
  - The seam step (`broker_c47_read`, `tip_unload`) passes.
  - An INCONCLUSIVE result does not count as a pass.
- **Manual check (user's PC):** still open, as listed above.

### Audit — fix 0007, rejection 1 re-audit, Auditor (Fix path step 4), 2026-12-31
- **Verdict:** PASS on `2a58c4d` (HEAD, the Coder's work committed unchanged on checkpoint `13af51c`). No `coder_feedback.md`. **Regression: pending CI** (conditions below).
- **Lock / boundary / scope:**
  - `git diff --stat cf1ed58 -- tests/acceptance`, the same against `eb549d4`, and `git status --porcelain -- tests/acceptance` print nothing.
  - The working tree is clean and the stash is empty. The reflog after `13af51c` (13:47:07) holds only the commit `2a58c4d` (13:53:35).
  - `git diff --name-status 13af51c..2a58c4d`: `crates/rpy-tip/src/service.rs` (M), `task.md` (M), `coder_feedback.md` (D, allowed). Every new item is private; `test_key` now takes `&Rc<Core>` (private). No manifest, lockfile, `design.md` or fix note §4 file is touched. `test_key` and `key_down` are in scope per fix note §9.
  - `13af51c` (orchestrator): release files only (CHANGELOG, README, NOTICE x2, release_checklist, walkthrough, task.md, fix note §9, coder_feedback.md) plus the version bump. `Cargo.toml` is 0.1.2 and all nine workspace packages in `Cargo.lock` are 0.1.2; no dependency changes. No test file changed.
- **Review of `service.rs`:**
  - **Feedback items 1 to 5:** all addressed. `follow_key_context` runs in `test_key` (after the poisoned check and R7 clear, before the fold and the decision; only when `pic` is non-null) and in `key_down` (before `take_ended_at_test`, the Shift detector and the decision).
  - **Borrows / re-entrancy:** `follow_key_context` clones `sink_ctx` out under a short shared borrow. `QueryInterface`, `IUnknown::eq` (windows-core 0.101.0: pointer compare, then QI for the canonical IUnknown), `UnadviseSink` and `AdviseSink` all run with no borrow held. `advise_context_sinks` records the cookies and `sink_ctx` in one `borrow_mut` after the COM calls. A sink callback during the advise goes through `mark_stale`, which defers with `try_borrow_mut`.
  - **COM lifetime:** `sink_ctx` holds one IUnknown reference while sinks are advised. It is cleared in the same borrow that takes the cookies, so it goes on every unadvise: `deactivate` (first step), `fail_closed`, `follow_top` Absent, `OnSetFocus`, and every re-advise. Because the reference is held, the object cannot be freed and its address cannot be reused, so there is no false "same context" match.
  - **Identity:** canonical IUnknown on both sides, compared by identity. An unknown identity on either side counts as a move (fail closed).
  - **Stale marking in a normal composition:** a move happens only when the record is missing or different. Every normal advise site (activation R1, `OnSetFocus`, `follow_top`) records the context when both advises succeed. So keys in a normal composition are "keep": no stale flag, no re-read, and a fresh OnTestKeyDown still has no effect (C-59, fix 0006 §10). After a move during a composition, a granted re-read keeps the composition and a refused one ends it (E-26, C-61, INV-16 fail closed).
  - **No key lost:** the move only adds a stale flag, which by design can only lead to "not eaten" (passed to the app). The R7 record is untouched. OnTestKeyDown and OnKeyDown on the same context move at most once.
  - **R3 retained:** `OnPushContext`, `OnPopContext`, `context_changed` and `change_of` are unchanged. A push or pop elsewhere still touches nothing, and no unconditional advise came back.
  - **Retry when an advise fails:** a partial or failed advise is not recorded (`advised_context`). The next key unadvises the half-advised cookie and tries again, and the policy is stale, so it is re-read first. Cookies are taken once, so there is no leak or double unadvise. The cost is a re-read on every key while composing, only on hosts that refuse a sink (Coder flag 2). Acceptable.
- **Coder doubt 1 (key on another context than the composition's):** does not block. It is pre-existing: `deliver` already wrote to the key's context in 0.1.1 and after fix 0006, and fix 0007 does not ask for, change or widen it. The new code makes this case safer: the policy is marked stale and re-read before the key is eaten. Ending the composition here would be new C-62 behaviour on a signal the contract does not name. That is a `design.md` question for a later full change (Phase 1), not a Fix path item. Recommend recording it as a follow-up.
- **Non-blocking (Low):**
  - `IUnknown::eq` in windows-core calls `cast().unwrap()` when the pointers differ. It panics only if a COM object refuses QI for IUnknown, which breaks COM rules. The same compare already exists in `Named`/`change_of`.
  - `OnPreservedKey` and the key-up path do not run the follow step. The feedback did not ask for them, and the next key-down runs the follow step before any composition key is eaten.
  - TSF behaviour (AdviseSink from inside a key event sink callback, and whether the key's `pic` is the focused context) cannot be checked here. CI decides.
- **Lint:** `cargo fmt --all -- --check` passes. Windows-target clippy `-p rpy-tip --all-targets --locked -D warnings` passes, both plain and with `--features test-seam` (re-checked after a `touch` so it ran on the new code). The Linux `cargo clippy --workspace` fails only on dead-code warnings in `rpy-broker/src/log.rs` (`cfg(windows)` users, not changed here); CI lints on windows-2025. Unit and acceptance results on Linux: the Coder's run on this same code stands (rpy-tip 31 pass, acceptance 339 pass). No SAST tool reachable; AI review found no critical or high issue.
- **CI conditions (windows-2025, on `2a58c4d`):**
  - `tip_tsf_host` with `--ignored`: all 25 tests pass. That includes the six from rejection 1 (`c58_c72_fix0007_b2_push_on_a_document_without_focus_keeps_the_sinks`, `c59_r7_refused_at_test_granted_at_keydown_is_not_eaten`, `e26_c61_refused_reread_at_testkeydown_resets_the_engine`, `e26_c61_refused_reread_while_composing_resets_the_engine`, `inv16_c62_password_while_composing_ends_it_at_testkeydown`, `inv16_c62_switch_to_password_while_composing_ends_the_composition`), plus `c59_fresh_testkeydown_has_no_composition_effect` and `c59_c61_late_layout_and_selection_notifications_keep_composing`.
  - The full acceptance suite (debug and release, excluding `smoke/`) and all unit tests pass, the three new `fix0007_r2_*` Windows unit tests among them.
  - The seam step passes. An INCONCLUSIVE result does not count as a pass.
- **Manual check (user's PC):** still open.

## 0.1.2 Coder Notes
<!-- Append-only: each invocation adds a new Iteration block. -->

### Iteration 1 — 2026-12-31 12:49

**Triggered by:** initial invocation (no `coder_feedback.md`)

**Red before coding:** the locked suite was run before any code change in debug mode. Failures: dict_converters (4), dict_rev6 (1), dictc_rev5 (15), engine_script (19), release_artifacts (2), tip_data_share (6). Release-only tests were ignored in the debug run.

**What was built:** compact read-only lexicon store (`rpy-dict` `lexicon.rs`), compiled converters in both directions (`converter.rs`), engine rendering per script with C-94 and C-95, `rpy-dictc` C-96 and C-97 derivation with `--direction`, `--t2s-phrases`, `--t2s-chars`, TIP shared data with Weak entries keyed by path (C-102), WiX `t2s` component (new fixed GUID `BCDEA9DD-412E-495A-8072-9499EE288AE8`), `build-msi.ps1` required input and LF checksum, `sdlc-ci.yml` t2s build and flags, a new `c101-linux` job.

**Measured (release, real data; the 0.1.1 values were not measured in this iteration):**
- Entries in `system.rpylex`: 497,745. Essay-only words dropped: 193 (the design note says about 100; informational). Dict lines skipped: 44.
- File sizes: `system.rpylex` 15,548,174 B; `s2t.rpyconv` 1,192,709 B; `t2s.rpyconv` 52,267 B.
- Load time (C-98, median of 5 `CompiledLexicon::open` of `system.rpylex`): 289 to 292 ms over three runs (limit 500 ms). Before the fix made in this iteration it was 795 ms.
- C-24 p99 of `handle_key` (acceptance workload: 4 configs, 5 rounds, 4,550 samples per script): Simplified 13.5 ms; Traditional 14.5 ms (limit 20 ms). Before the fix it was 42.2 ms combined.
- C-101 (live heap, counting allocator): kept 13.00 MiB (13,632,081 B; limit 16 MiB); peak 28.02 MiB (29,385,496 B; limit 40 MiB); after drop 774 B (limit 64 KiB). Kept per file: system +11.30 MiB, s2t +1.63 MiB, t2s +0.08 MiB.

**Fixes made in this iteration (performance):**
- C-98: the sort comparator re-ran the full validating parse on every comparison. It now reads the bytes that `read_file_rec` has already checked, without re-checking them.
- C-24: lookups decoded varints at every binary-search step. The in-memory record now stores its syllable count as a fixed `u16`, so `count` and `syl` are direct reads (in memory only; the file format is unchanged). `Store` also keeps a first-syllable range table (`firsts`), so depth-0 searches skip the whole-store binary search. The table is built from the sorted data, so it returns the same ranges in the same order. New unit test `the_first_syllable_fast_path_finds_what_a_full_scan_finds`.
- Clippy: `chunks_exact(2)` replaced with `as_chunks::<2>()`; `rpy-dictc` return type aliases `PhraseRows` and `CharRows`.

**New unit tests this iteration:** 11 in `rpy-dictc` (`derivation_tests.rs`: C-96 threshold, equal shares, zhu/zhe, dropped word, share scaling, bound of 8, zero weight, C-97 tie rule both ways, normalised keys); 5 in `rpy-tip` (`data.rs`: wrong-direction E-04, missing E-03, sharing while held and reload after release, failed load not remembered); 1 in `rpy-engine` (mixed runs in both scripts); 1 in `rpy-dict` (first-syllable fast path).

**Assumptions made:**
- The 0.1.1 values for load time, C-24 p99 and memory were not in this iteration's inputs, so no before/after comparison beyond the failing measurements above.
- Linux clippy excludes `rpy-broker`: its dead-code errors appear only without Windows `cfg` (the crate is unmodified in this iteration).
- Windows type check: `RC_EXE=/bin/true cargo clippy --target x86_64-pc-windows-msvc -D warnings` passes for `rpy-tip`, `rpy-dict`, `rpy-engine`, `rpy-dictc`. `rpy-broker`, `rpy-ctl` and `rpy-core` were not checked for Windows here.

**Deviations from plan:**
- In-memory compact record layout (`u16` count, fixed syllable position) and the `firsts` table: internal to `rpy-dict`, no interface or on-disk change. Chosen to meet C-24 measured on the real data.
- The engine's `learn` rule is unchanged from HEAD (`!cand.literal`, C-15).
- Engine unit tests for duplicates, learning and forgetting were not added. They are covered by the acceptance suite, so the Engine unit-test box stays unchecked.
- `cargo fmt --all` was run; it changed only the crates' sources and tests in `crates/`. `tests/acceptance` was not changed (`git status` shows no change there).

**Deletions (recorded per the Boundaries rules):** `target/rpy-data/t2s-standin.rpyconv` (an unused stand-in I created in an earlier invocation, inside `target/`). Temporary probe examples under `crates/rpy-dict/examples/` (created and removed in this iteration), and `target/prof`. Scratch files I wrote under `/tmp` for patching and logs have been removed. Nothing that existed before this invocation was deleted.

**Flagged for Auditor:**
1. **Acceptance defect, C-95 and C-97 (route to Phase 1 for the design note, then Phase 2).** `tests/acceptance/tests/dictc_rev5.rs` line 487 (`c97_s2t_values_are_normalised_and_c95_holds_for_the_built_converter`) and `tests/acceptance/tests/real_data.rs` line 153 (`c95_shipped_s2t_simplified_only_chars`) assert that 倒霉 is not Simplified-only. The pinned OpenCC row is `霉	黴` (`data/sources/opencc/STCharacters.txt`, the locked fixture `opencc_STCharacters_rev5.txt` line 9). 霉 is not one of its own values, so C-95 makes 霉, and therefore 倒霉, Simplified-only. The `design.md` C-97 note (line 408) says the row lists 霉 as its last value, which the pinned data does not. I did not edit the test or the data. The assertions after line 487 in that test (粽, 唇, 核, 干, 后, 里, 于 and 发, 说, 没) did not run.
2. **Acceptance defect, C-15 versus INV-07/INV-18 (route to Phase 2 re-baseline).** `tests/acceptance/tests/engine_script.rs` 616 to 657, `inv07_inv18_source_text_learned_and_shown_first`, is a random property. It failed in 4 of the 5 full suite runs in this iteration. The minimal case is input `jiahuo` with picks `[1]`: candidate 1 is 急 (covers only `ji`), and the remaining `ahuo` becomes a literal piece (the fixture lexicon has no syllable `a`). The commit `急ahuo` has a literal part, so C-15 forbids learning, and the property asserts that it learns. The `!cand.literal` rule is the same at HEAD. The engine does what C-15 says; the property's assumption is wrong for this fixture.
3. **C-24 and C-98 are met, with the numbers above.** The fixes are in `lexicon.rs` (store and comparator) and in no test.
4. **Not run here (CI only or Windows only):** `release_artifacts` `c98_built_msi_at_most_20_mib` and `c99_checksum_file_beside_the_msi` (need `RPY_SMOKE_MSI`; they fail with the variable unset); `c84_built_msi_*` if present; `install_acl`, `major_upgrade`, `tip_tsf_host`, `tip_unload`, `broker_c47_read` (Windows and built MSI); `smoke/` (Phase 4). The debug run had 19 ignored tests, and the release run had 2.
5. **Pre-existing, not changed by me:** `rpy-broker` unit test `rules::tests::paths_must_be_absolute_local_files` fails on Linux (Windows path rules), and `rpy-broker` clippy on Linux reports dead code (Windows-only crate). Neither was run on Windows here. `rpy-ctl` has a manifest warning (`unused dependency rpy-tip`), which is not an error.
6. The CI `c101-linux` job and the `sdlc-ci.yml` changes have not run on GitHub. The YAML parses, and the commands match the ones run locally.
7. The `build-msi.ps1` checksum now uses `[System.IO.File]::WriteAllText` with an LF, not `Set-Content` (which writes CRLF on Windows PowerShell). It has not been run on Windows here.

### Iteration 2 — 2026-12-31 12:56

**Triggered by:** coordinator message for batch 1, invocation 2 (not a rejection). Checkpoint `f9434aa` (round 1 work). Re-baseline `033884f` (INV-07/INV-18 property) is in HEAD.

**C-97 霉 (done):** `rpy-dictc` `with_mei_last` appends 霉 as the last value of the 霉 row in the **s2t** character table only, unless the row already lists 霉. The first value (黴) is kept. The vendored data is unchanged. Unit test `mei_row_gets_mei_as_its_last_value_once` (rpy-dictc). The data was rebuilt with the CI commands: `system.rpylex` 15,548,174 B (497,745 entries); `s2t.rpyconv` 1,192,713 B (was 1,192,709 B; one extra value); `t2s.rpyconv` 52,267 B. Both 霉 tests now pass, including the assertions after the line 487 check: `c97_s2t_values_are_normalised_and_c95_holds_for_the_built_converter` (dictc_rev5) and `c95_shipped_s2t_simplified_only_chars` (real_data).

**Engine unit tests (done):** `duplicate_entries_of_one_word_give_one_candidate` (duplicates removed, C-09), `a_committed_word_is_learned_and_comes_first_next_time` (C-15 learn, overlay shown as user source), `forgetting_a_learned_word_leaves_the_system_entry_as_the_survivor` (Ctrl+Delete forgets the learned word; the system entry remains as the survivor). Engine unit tests: 27 pass.

**The 193 dropped essay-only words (explained, measured by a temporary diagnostic that was removed):** C-96 derives readings only for words of at least two characters, and every character needs a common reading from its single-character dict lines. Of the 193:
- 162 are foreign names containing the middle dot `·` (for example 喬治·奧威爾, 哈利·波特). The `·` is punctuation with no dict reading, so the word is dropped.
- 31 contain full-width Latin letters or digits, such as 卡拉ＯＫ and 傻Ｂ. These characters have no Chinese reading in the dict, so the word is dropped.
- 2 are single-character essay words, 覅 (400) and 黁 (373). C-96 derives only words of two or more characters, so they are dropped.
Under the design's "about 100" note, the count is higher because of the 162 names. All 193 have essay weight 0 in the printed diagnostic, except the two single characters (400 and 373).

**Unit tests after this iteration:** rpy-dictc 26/26 (with the 霉 test); rpy-tip lib 31/31; rpy-engine 27 lib + 30 integration. Workspace unit tests: 250 pass, 1 fail (the pre-existing `rpy-broker` Windows-path test, see the item above).

**Measured (release, real data, after this iteration):**
- Load time (C-98, median of 5 `CompiledLexicon::open` of `system.rpylex`): 235 ms this run (228 to 238 ms). Earlier runs in iteration 1 gave 289 to 292 ms; before the fix it was 795 ms. Limit 500 ms.
- C-24 p99 `handle_key` (acceptance workload, 4,550 samples per script): Simplified 13.9 ms; Traditional 14.0 ms. Limit 20 ms. Before the fix: 42.2 ms combined.
- C-101 (live heap, counting allocator): all three files kept 13.00 MiB (13,632,081 B; limit 16 MiB); peak 28.02 MiB (29,385,496 B; limit 40 MiB); after drop 774 B (limit 64 KiB). Per file kept: `system.rpylex` +11.30 MiB, `s2t` +1.63 MiB, `t2s` +0.08 MiB.
- Entries in `system.rpylex`: 497,745 (unchanged).

**0.1.1 comparison values (from the Reviewer's measurements in the Acceptance Baseline notes; those were "today's code" before this batch, with a 51,813 B `t2s` stand-in):**
- `system.rpylex`: 8,208,525 B on disk; kept 18.67 MiB; peak 38.89 MiB. Now: 15,548,174 B; kept 11.30 MiB (system share only; see all three below); peak 28.02 MiB (whole set).
- `s2t.rpyconv`: 1,192,709 B; kept +4.00 MiB; peak +7.09 MiB over what was loaded before it. Now: 1,192,713 B; kept +1.63 MiB; peak +5.98 MiB.
- `t2s`: kept +0.13 MiB; peak +0.22 MiB. Now: 52,267 B; kept +0.08 MiB; peak +0.40 MiB.
- All three: kept 22.79 MiB; peak 38.89 MiB. Now: kept 13.00 MiB; peak 28.02 MiB.
- Load time, C-24 p99 and entry count for 0.1.1 are not in the Reviewer's baseline notes. They were not measured in this batch, so they are recorded as not available, not as zero.

**Deviations from plan:** none new in this iteration. The 霉 rule is applied only in `build_opencc` for `Direction::S2t`, through `with_mei_last`.

**Flagged for Auditor:**
1. The C-97 霉 defect from iteration 1 is resolved by the rule above. `dictc_rev5` and `real_data` 霉 tests pass.
2. The INV-07/INV-18 property was re-baselined by the Reviewer (`033884f`). It passes in this run (engine_script 23/23 in release and debug).
3. `rpy-broker` unit test `paths_must_be_absolute_local_files`: pre-existing, Windows-only crate, not modified in this batch. Left as is, per the coordinator. The "All unit tests pass" item is therefore left unchecked.
4. CI-only tests not run here: `c98_built_msi_at_most_20_mib` and `c99_checksum_file_beside_the_msi` (need `RPY_SMOKE_MSI`), and the Windows and built-MSI tests listed in iteration 1.
5. The 0.1.1 comparison for load time, C-24 p99 and entry count is not available in the baseline notes (see above).


### Iteration 3 — 2026-12-31 13:36 (0.1.2 batch 2, fix 0007)

**Triggered by:** initial invocation for batch 2 (fix note `fix_notes/0007-c58-context-sinks-and-focus.md`, step 3). No `coder_feedback.md` existed. The checkpoint line `0d96588` in the 0.1.2 section is the orchestrator's and was left as it is.

**Red before coding:** the batch 2 tests are Windows-only, so the red run is the CI run recorded above (`eb549d4`, run 52971957171). It was not repeated here.

**What was built (`crates/rpy-tip/src/service.rs` only):**
- **R1, activation:** `activate` ends with `advise_focused_sinks`. When `ITfThreadMgr::GetFocus` gives a document, the sinks of its `GetTop` context are advised. With no focus, or when the answer is unknown, nothing is advised, as before. `advise_context_sinks` ignores its errors, so a failed advise does not fail activation. It is the last step of `activate`, so no later step can fail after the advise.
- **R2:** `advise_context_sinks` and `unadvise_context_sinks` are unchanged. Every call site places the sinks on the top context of the focused document. `deactivate` still unadvises them first. `unadvise_context_sinks` takes the cookies out of the state, so each one is unadvised once.
- **R3 to R5, push and pop:** `OnPushContext` and `OnPopContext` now both call `context_changed`. It decides with `change_of`, which is pure, from:
  - the focused document (`GetFocus`), and
  - the context's document (`ITfContext::GetDocumentMgr`).

  Documents are compared by IUnknown identity (`object_identity`), never by the raw interface pointer.
  - `Elsewhere`: nothing changes. The composition, engine, window, policy, Shift detector and sinks stay as they are.
  - `Focused`: `follow_top` ends the composition (`focus_lost`, C-62). It takes the new top with `pick_top`, which is pure, and advises its sinks and refreshes the policy from it. With no context left, it does what `OnSetFocus` with no document does.
  - `Unknown`: `fail_closed`. It ends the composition without learning, unadvises the sinks, and marks the policy stale.
- **Null versus error:** `answer()` maps `Ok` to `Found`. An `Err` whose code is a success code (S_OK or S_FALSE with null, which `windows-core::from_abi` turns into `Error::empty()`) maps to `Absent`. Any other `Err` maps to `Failed`.
- **After a pop:** if `GetTop` still reports the popped context, it is skipped by identity. The stack is then read with `EnumContexts`, and exactly one other context is used. Zero others means `Absent`. More than one is ambiguous, so the answer is `Failed` (R5). `MAX_CONTEXTS` is 64.

**Unit tests (`service.rs`, `#[cfg(test)]`):** `fix0007_a_null_with_a_success_code_is_absent_and_an_error_is_failed`, `fix0007_r3_...`, `fix0007_r4_...` (two tests), `fix0007_r5_...`. They cover `answer`, `change_of` and `pick_top`. Because `service` is `cfg(windows)`, they compile and run only on Windows, so they are not part of the Linux run.

**Verification run here:**
- `cargo fmt --all -- --check`: clean.
- `RC_EXE=/bin/true cargo clippy -p rpy-tip --target x86_64-pc-windows-msvc --all-targets -- -D warnings`: clean.
- The same with `--features test-seam`: clean.
- `cargo test -p rpy-tip` (Linux): 31 passed.
- `cargo test -p rpy-acceptance` (Linux, debug): exit 0, no failures. `tip_tsf_host` runs 0 tests on Linux (Windows only).
- The pure functions (`answer`'s logic is covered by its own test only on Windows; `change_of` and `pick_top`) were also compiled and run from a scratch copy in `/tmp/rpy-pure-check`, outside the repository: 5 tests pass. That copy is not part of the deliverable.

**Assumptions made:**
1. "Unknown" in R5 covers a popped context whose `GetDocumentMgr` fails. I read R5 literally, so such a pop fails closed. This is the one place where B3's second part depends on what TSF reports for a popped context (see below).
2. "Unknown" also unadvises the sinks. R2 ("on no other context") cannot hold while the TIP does not know which context has focus, and a missing sink only costs the layout and edit notifications until the next focus change. The key path is still gated by the stale policy.
3. `refresh_policy` now runs after a pop on the focused document (previously only after a push), because R4 says the policy follows the context on top.

**Deviations from plan:**
- The brief asked for the decision logic in a small function with Linux unit tests. The fix note limits the change to `service.rs`, and `service` is `cfg(windows)`. So the pure functions and their tests can run only on Windows CI. The scratch copy above is the only Linux check of them, and it is not part of the repository.

**Flagged for Auditor:**
- The B3 second-part and pop tests depend on `ITfContext::GetDocumentMgr` returning the document for a context that has just been popped. If TSF returns nothing for it, the TIP fails closed (R5), the composition ends, and those tests fail. This is a TSF behaviour I could not confirm.
- The pop skip-by-identity path (`pick_top` with a still-reported popped context) is not exercised by any CI test unless TSF reports the popped context on top. This needs the CI run to say which case happens.
- No acceptance file was touched. `git status` shows only `crates/rpy-tip/src/service.rs` and `task.md`.
- Ticked: Activation, Context push and pop, scope check. Left unticked: the "new tests, full suite and every unit test pass" item (the TSF host tests and the Windows unit tests need CI) and the manual check on the user's PC.

**Not determined about TSF (could not be checked on Linux):**
- Whether `ITfContext::GetDocumentMgr` still returns the document for a popped context, during `OnPopContext`.
- Whether `ITfDocumentMgr::GetTop` still reports the popped context during `OnPopContext`. The code handles both answers, but neither has been seen.
- The order that `ITfDocumentMgr::EnumContexts` uses. The code does not depend on it, because it only uses the result when exactly one other context is left.
- Whether `ITfThreadMgr::GetFocus` returns S_OK with null, or S_FALSE with null, when no document has focus. Both are handled as "no focus".
- Whether TSF calls `OnEndEdit` for the TIP's own writes once the sinks are advised at activation. Fix 0006 R1 (`InWriteSession`) is relied on for this, as before.

### Iteration 4 — 2026-12-31 13:52 (0.1.2 batch 2, fix 0007, rejection 1)

**Triggered by:** `coder_feedback.md` from the Auditor/Tester (Windows CI on `83bfb0a`, `lint-test`, seam step: `tip_tsf_host` 19 passed, 6 failed). Re-invocation; feedback items 1 to 5 are addressed in `crates/rpy-tip/src/service.rs` only. `coder_feedback.md` is deleted now that all items are resolved. The checkpoint line `13af51c` is kept. No checkbox was changed; the CI and manual items stay open.

**Cause (from the feedback, not proven on Windows):** after the first focus following activation, no sink is on the focused context. The 0.1.1 advise in `OnPushContext` hid this, and R3 removed it. All six failing tests activate with no focus, push a context on the unfocused document, then take the first focus.

**What changed:**
- **Item 1 (R2 at key entry):** `follow_key_context(core, ctx)` runs in `test_key` (OnTestKeyDown, after the poisoned check and the R7 clear, before the key decision) and in `key_down` (OnKeyDown, after the poisoned check, before the Shift detector and the decision). It compares the key's context with the context the sinks are on, by IUnknown identity. `test_key` now takes `&Rc<Core>` (private function).
- **Item 2:** when the sinks move, `mark_stale` marks the policy stale, so it is re-read before any key is eaten. When the sinks are already on the context, nothing changes. When the identity cannot be read, the sinks are advised again and the policy is stale (fail closed).
- **Item 3:** `Session::sink_ctx: Option<IUnknown>`. `advise_context_sinks` records it only when the layout and edit advises both succeeded and the identity is known (`advised_context`, pure). `unadvise_context_sinks` clears it in the same borrow that takes the cookies. A failed advise does not fail the key.
- **Item 4:** `OnPushContext`, `OnPopContext`, `context_changed`, `follow_top`, `fail_closed`, `advise_focused_sinks` and `OnSetFocus` are unchanged. No unconditional advise was restored.
- **Item 5:** no borrow is held across a COM call. `follow_key_context` clones the identity out and drops the borrow before any COM call. `advise_context_sinks` makes its COM calls first, then takes one `borrow_mut` to record the result.
- **Side effect on R5:** `fail_closed` unadvises the sinks, and the next key now re-advises them on its focused context and marks the policy stale. The Auditor's Low item ("no sinks until the next focus change") is narrowed to "until the next key".
- **Not covered, per the feedback:** `OnPreservedKey` (`toggle_script`) and Shift taps do not run the follow step.

**Unit tests (`service.rs`, `#[cfg(test)]`, Windows only):** `fix0007_r2_sinks_on_the_key_context_stay_and_any_other_state_moves_them`, `fix0007_r2_a_failed_advise_is_never_recorded_as_success` (both pure helpers), and `fix0007_r2_unadvising_clears_the_recorded_context` (needs a real COM object, so Windows only). `service` is `cfg(windows)`, so none of them run on Linux. To check the two pure tests on Linux, I copied their function text from `service.rs` verbatim into a throwaway crate under `target/`, ran `cargo test --offline` (2 passed), and deleted the crate.

**Hand trace of `tip_tsf_host.rs` (not run; Windows CI only).** Assumed: the first focus leaves no usable sink, so the first key on a context moves them (M). K means the sinks are already on the key's context (keep). A fresh policy means no re-read is needed.
- `c58_c72_fix0007_b2`: the push on doc 1 is Elsewhere (no change). `require_idle_test_true` moves the sinks to ctx0 (M), then the policy is fresh. `n` and `i` compose (K, own writes fresh). The layout reaches the TIP's ContextSink, so the window moves. Expected PASS.
- `c59_r7_refused_at_test_granted_at_keydown_is_not_eaten`: `n` (M) composes. The foreign change now reaches ctx0's edit sink, so the policy is stale. TestKeyDown(`i`) with reads refused: re-read refused (KeepStale), PassAndEnd, reset, FALSE, record set. KeyDown(`i`) takes the record and returns FALSE with no start. `h` composes after `n` ("nh", 2 starts). Expected PASS.
- `e26_c61_refused_reread_at_testkeydown_resets_the_engine` (7b): same as above, the reset at TestKeyDown. The next `h` starts a new composition. Expected PASS.
- `e26_c61_refused_reread_while_composing_resets_the_engine`: KeyDown(`i`) only. Re-read refused, PassAndEnd, FALSE, reset, window hidden. Then `h` composes ("nh"). Expected PASS.
- `inv16_c62_password_while_composing_ends_it_at_testkeydown` (6b): password and foreign change. TestKeyDown(`i`) re-reads, sees Password, PassAndEnd, FALSE, reset, window hidden. Then `h` composes. Expected PASS.
- `inv16_c62_switch_to_password_while_composing_ends_the_composition`: KeyDown(`i`) re-reads the stale policy, sees Password, PassAndEnd, FALSE, reset. Then `h` composes. Expected PASS.
- `c59_fresh_testkeydown_has_no_composition_effect`: with the sinks on ctx0 (K) and the policy fresh, TestKeyDown(`i`) only answers TRUE. No start, update or end, and no window change. Expected PASS.
- `c58_c59_tip_activated_in_a_focused_document...`: activation advises and records ctx0 (R1). Composing is K. The switches advise and record the new top. Expected PASS.
- `c59_c61_late_layout_and_selection_notifications_keep_composing`: `n` (M). The late selection change now reaches the TIP and makes the policy stale. The re-read is allowed (Password is not set), so the policy is fresh and `i` and Space are eaten on both routes. Expected PASS. It passed before only because the notification did not reach the TIP.
- `c58_c72_fix0007_a1` and `a2`: activation records ctx0 (K). a1 moves the window. a2: password and foreign change, TestKeyDown(`i`) returns FALSE, KeyDown takes the record. Expected PASS.
- `c61_c62_fix0007_b1`: `n` (M). Push on doc 1 is Elsewhere. `i` (K, fresh) and Space commit 你 with one start. Expected PASS.
- `c58_c72_fix0007_b3` (push and pop on the focused document): push is Focused and follow_top records the new context. Pop is Focused and advises ctx0 (recorded). Keys are K, the window follows, Space commits. Expected PASS. If `GetDocumentMgr` returns null for the popped context, `fail_closed` unadvises, and the next key's M re-advises ctx0, so the test still passes.
- `c61_c62_fix0007_b3` (pop on doc 1): Elsewhere, no change. `i` (K) and Space commit with one start. Expected PASS.
- `c62_fix0007_guard`: `n` (M). Push on the focused document is Focused, follow_top ends the composition and records the new context. The text stays "n" in ctx0. Keys on the pushed context are K and commit 你. Expected PASS.
- `c59_c61_keydown_without_testkeydown_composes_ni` (case a) and `c59_c61_foreign_change_between_testkeydown_and_keydown` (case b): own writes are fresh, and the foreign change is re-read before the eat. Expected PASS.
- `inv16_password_scope_before_typing_eats_no_key` and `inv16_sec01_idle_switch...`: idle keys re-read anyway. The only change is that the foreign notification reaches the TIP, and Password still eats nothing. Expected PASS.
- `c60_ctrl_shift_f...`, `c59_c61_control...`, the two-document and focus-change tests, the `c66`/`c18` tests: no foreign change is involved, and own writes stay fresh. Expected PASS, as before.

**Verification run here:**
- `cargo fmt --all -- --check`: pass.
- `RC_EXE=/bin/true cargo clippy -p rpy-tip --target x86_64-pc-windows-msvc --all-targets --locked -- -D warnings`: pass. The `rpy-tip` artifacts for this target were cleaned first, so the lint ran on the new code.
- The same with `--features test-seam`: pass.
- `cargo test -p rpy-tip --locked` (Linux): 31 passed, 0 failed.
- `cargo test -p rpy-acceptance --locked --no-fail-fast` (Linux): 339 passed, 0 failed. `tip_tsf_host` runs 0 tests (Windows only, `#[ignore]`).

**Not run:** the Windows unit tests in `service.rs` (no Windows test binary can be linked here); `tip_tsf_host` (Windows CI seam step only); the `smoke/` suite (Phase 4, never run by the Coder); the Linux `cargo test --workspace` (only `rpy-tip` and `rpy-acceptance` were run; no other crate changed); the manual check on the user's PC.

**Assumptions made:**
1. The key's `pic` is the focused context, as the feedback says. The code does not check the document.
2. The moved sinks apply to edit sessions from the moment they are advised. The record is per-activation, so it is cleared by `deactivate`.

**Flagged for Auditor:**
1. **Composition on another context.** If TSF does not report a focus change, a key can arrive for a context other than the one holding the composition. `deliver` writes to the key's context, as before. The sinks now follow the key, but the composition is not ended. The feedback did not ask for this, so I did not change it. It is a pre-existing gap that the Auditor should weigh.
2. **Advise retries.** If the edit or layout advise keeps failing, the TIP re-advises on every key, and each key then marks the policy stale. This costs two COM calls and one re-read per key, and only on hosts that refuse the sinks.
3. **Every key pays one identity query.** `follow_key_context` runs `QueryInterface(IUnknown)` on each OnTestKeyDown and OnKeyDown, including keys the engine does not map.
4. **Foreign changes now reach the TIP for every context it is on,** so the stale flag is set more often. Idle keys re-read anyway, so this only adds reads while composing, and only after a foreign change.
5. **`service.rs` only.** `git status` shows `service.rs`, `task.md` and the deletion of `coder_feedback.md`. No acceptance file, `design.md`, dependency or other crate is touched.
