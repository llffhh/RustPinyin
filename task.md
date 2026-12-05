# task.md — RustPinyin M1: Windows 11 full-pinyin IME (TSF) in Rust

> **Workflow:** Standard SDLC — Phase 2 (Coder)
> **Assigned to:** `coder` subagent (`.claude/agents/coder.md`)
> **Coder model:** `claude-haiku-5-5`, effort `high` (pinned in `coder.md` frontmatter; record any change here)
> **Source of truth:** `design.md` revision 3. Section A is the WHAT (clauses C-01–C-92, errors E-01–E-30, invariants INV-01–INV-19). Section B is the WHERE (stack, components, trust boundaries, persistence)
> **Status:** `In Progress` — Phase 1.5 baseline locked at `a8927d9`; data vendored; ready for the Coder. `design.md` revision 2 and this `task.md` were approved by the user on 2026-12-05 ("Approve with defaults"). The revision 3 amendment (Phase 1.5 gaps G-1, G-2 and minor ambiguities) was approved by the user on 2026-12-05 ("Approve revision 3"), with Q-13 resolved as yes (Auditor review plus a Phase 4 manual checklist for the B.7a (b) items; the user runs the C-73 two-monitor check if they have a second monitor, otherwise it is recorded as Auditor review only).

---

## Acceptance Baseline (filled by Claude — Reviewer: Phase 2 Regulated, Phase 1.5 Standard)
<!-- Read-only for the Coder. The Auditor checks the directory is unchanged since the latest SHA below. -->
<!-- On re-baselining, add the new SHA as a new line; never delete earlier lines (audit trail). -->
- **Directory:** `tests/acceptance/`
- **Baseline SHA:** `a8927d92bbffcc83be340f8a6fe4b67a11471cc8` — 2026-12-05 — initial baseline (design.md revision 3, approved by the user 2026-12-05: "Approve revision 3"; Standard tier, no coverage-table gate)
- **Baseline SHA:** `ccfb9905391001dbedc2d381aabd9a665097f29f` — 2026-12-05 — re-baseline, defects A (INV-18 assertion in `engine_properties.rs` asserted more than C-14/C-19) and B (`RawPipe` synchronous-handle deadlock in `src/win.rs`) reported by the Coder

## Coder Checkpoints (filled by Claude — orchestrator, before each Coder invocation)
<!-- Read-only for the Coder. The Auditor's boundary check compares against the latest line. Add one line per invocation; never delete earlier lines (audit trail). -->
<!-- Trigger: initial | rejected by <phase> | re-baseline | Phase 1 revision. Any commit after the latest checkpoint (re-baseline, Phase 1 revision) needs a new checkpoint before the Coder runs again. -->
<!-- Rejection limit: the first three "rejected by" lines need no decision. Before writing the fourth (and every later one), stop and ask the user; record the decision on that line, e.g. "rejected by Auditor — round 5 approved by [user]". -->
- **Checkpoint SHA:** `efea4ca0a168e98fc3f9ded34417e4d138213884` — 2026-12-05 18:58 — invocation 1 — initial

## Prerequisites (orchestrator, before the first Coder invocation)
- [x] Pinned data sources vendored (2026-12-05: rime-luna-pinyin@84685a7, rime-essay@d95eeae, OpenCC@f850085) into `data/sources/`, with `SOURCES.toml` recording the commit SHA and the SHA-256 of each file:
  - rime-luna-pinyin and rime-essay (LGPL-3.0)
  - OpenCC `STPhrases.txt` and `STCharacters.txt` (Apache-2.0)

  See design.md B.1a, B.8 and Q-06. The Coder has no network access.
- [x] Open questions in design.md B.9 answered: all resolved with their defaults on 2026-12-05 (Q-01 yes, Q-02 yes, Q-06 yes, Q-07 yes, Q-08 yes, Q-09 off, Q-10 yes, Q-11 yes, Q-12 yes)

## Setup & Scaffolding
- [x] Cargo workspace with the packages in design.md A.1 (`rpy-engine`, `rpy-dict`, `rpy-core`, `rpy-tip`, `rpy-broker`, `rpy-ctl`, `rpy-dictc`) plus the existing `tests/acceptance` packages as members (you choose the file layout)
- [x] `rust-toolchain.toml` pinned to 1.100.1, edition 2024; `rpy-tip` built with `panic = "unwind"` (C-68)
- [ ] Dependencies exactly as in design.md B.1 "Allowed dependencies", at the pinned versions; `Cargo.lock` committed
  - not ticked: the `Cargo.lock` diff (memmap2 0.9.12, xxhash-rust 0.8.21 are in the B.1 stack table) has not been checked against B.1 "Allowed dependencies" by the Auditor; the root `Cargo.toml` still declares `thiserror` and `embed-resource`, which cargo reports as unused
- [ ] Licence files: `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE` (project + OpenCC attribution), and the LGPL-3.0/GPL-3.0 texts for the Rime data
  - not done in this iteration
- [ ] CI: replace the SETUP placeholders in `.github/workflows/sdlc-ci.yml`:
  - the `lint-test` job runs on `windows-2025`: fmt, clippy `-D warnings`, unit tests, and `cargo test -p rpy-acceptance` in debug and `--release`
  - add an `ubuntu-24.04` job for INV-17
  - smoke tests are not run in CI
  - not done in this iteration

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
  - `code()` on every public error type, returning the A.11 ID; E-14 `Display` names the key (A.1, G-1)
  - IPC types and framing, and the pipe client with its server identity check
- [x] **Broker (`rpy-broker`)** — C-39, C-47–C-54, INV-12, INV-13, B.6:
  - windowless single-instance pipe server with the client identity check
  - authorisation by client kind, validation and rate limit
  - user layer in shared memory, `state.toml` writes, config template and pickup
  - status, backup and restore, shutdown, logging without text, directory ACLs
  - note: three acceptance tests deadlock on a harness defect, see Flagged for Auditor item 2
- [x] **Ctl (`rpy-ctl`)** — the console commands `status`, `export`, `import`, `clear`, `restore-backup`, `config-path`, `check-config`, `enable` and `delete-my-data`, with the defined exit codes (C-80–C-83)
- [ ] **TIP (`rpy-tip`)** — C-55–C-69, INV-14–INV-16:
  - COM exports, registration and unregistration
  - activation and sinks, host traits and policy
  - key mapping with Shift-tap detection, Ctrl+Shift+F preserved key and script persistence through the broker
  - composition and display attribute, compartments
  - broker client, data loading, UI-element protocol, panic containment
  - no language-bar item and no other UI
  - not ticked: compartment sinks (C-64), UIElement protocol (C-67), INV-16 input-scope detection and the display attribute provider are not implemented (see Flagged for Auditor item 6)
- [ ] **Candidate window (in `rpy-tip`)** — C-70–C-79:
  - layered, never activated, follows the caret
  - per-monitor DPI; one-row built-in style with light/dark, accent colour and script font
  - mouse, UIA provider, WinEvents, render-failure handling
  - not ticked: UIA provider (C-76) not implemented; accent colour uses the built-in default
- [ ] **Installer (`installer/`, WiX 7.0.1)** — C-84–C-88:
  - per-machine x64 MSI: prerequisite check, versioned DLL folder, registration through `DllRegisterServer`
  - ACLs, HKLM Run, optional enable-for-user, silent install
  - uninstall order, major upgrade, optional signing step
  - not started: not buildable offline (WiX toolchain not in the local environment)
- [ ] **Branding resources** — placeholder black-and-white branding icon (16–48 px, 32-bit alpha) embedded in the DLL for the profile and the taskbar indicator (C-55, Q-08); not copied from Microsoft assets
  - not ticked: no icon resource is embedded yet (the profile uses icon index 0)
- [ ] All acceptance tests now PASSING (`cargo test -p rpy-acceptance` and `--release`)
  - not ticked: release run 290 passed, 3 failed (`inv07_inv18_just_learned_goes_first`, `inv11_no_network_crates_in_broker`, `inv17_engine_and_dict_have_no_windows_dependency_with_all_features`), 3 not run (`c49_e18_learn_rate_limit`, `e19_bad_set_script_value`, `e19_garbage_frame_disconnects`, deadlocked on the harness); see Flagged for Auditor items 1–3

## Unit Tests
<!-- One entry per module/function written above. Unit tests live outside the acceptance directory. -->
- [ ] Write unit tests for the engine (graph construction, scoring, key state machine, punctuation, script re-rendering)
  - not ticked: graph and syllable tests, the non-exact ranking count and the script re-rendering are covered; the key state machine and punctuation have no unit tests yet
- [ ] Write unit tests for the dictionary (format writers and readers, converter matching, user store, recovery)
  - not ticked: format writers, readers, checksum and headers are covered; converter matching, user store and recovery are not
- [ ] Write unit tests for the dict compiler (Rime reading derivation, OpenCC parsing)
  - not ticked: Rime and OpenCC line parsing and the essay counts are covered; the Rime reading derivation in `build_rime` is not
- [ ] Write unit tests for core (config, state, style, policy, placement, Shift-tap detector, framing)
  - not ticked: Shift-tap detector, outbound queue, retry gate and contrast ratio are covered; config, state, policy, placement and framing are not
- [ ] Write unit tests for the broker (authorisation, rate limit, path validation, generation publishing, state writes)
  - not ticked: generation publishing has no unit test (acceptance `c47_*` covers it)
- [x] Write unit tests for `rpy-ctl` (argument parsing, `--yes` guard, exit codes)
- [x] Write unit tests for the TIP's Windows-independent logic (key mapping, host-trait derivation, row layout measurement)
- [x] All unit tests pass locally (83 across the non-acceptance crates: broker 10, core 9, ctl 4, dict 6, dictc 9, engine 18, rpy-tip 27)

## Checklist Before Handoff to Auditor
- [ ] All above tasks checked off
  - not ticked: see the items above; scope is not complete
- [x] Linter passes with zero findings (`cargo fmt --all --check` exit 0; `cargo clippy --workspace --all-targets -- -D warnings` exit 0; the only remaining output is two Cargo manifest warnings for unused workspace dependencies)
- [ ] Full acceptance suite passes
  - not ticked: see Flagged for Auditor items 1–3
- [x] Nothing in the acceptance directory created, modified, or deleted (`git status --short tests/acceptance` is empty)
- [ ] Baseline stubs kept: every public signature, derive and `code()` method unchanged; no `#[must_use]` added to contracted items (design.md A.1)
  - not ticked: the Auditor has not diffed the signatures; additions include `rpy-tip` `module_handle`, `module_path`, `class_object` and the test-only modules
- [x] B.7a (b) items are implemented so the Auditor can review them (named error paths, `ffi_guard` on every COM entry, no write calls in `rpy-tip`)
- [ ] Component boundaries in code match `design.md` Section B:
  - the engine has no Windows dependencies
  - the TIP has no SQLite, writes no files and creates no UI other than the candidate window
  - only the broker writes `data\` and `state.toml`
  - not ticked: the isolation checks for INV-11 and INV-17 could not run offline (see Flagged for Auditor item 3)
- [x] No hardcoded secrets or credentials in code
- [x] No debug print/log statements left in production code; no typed text in any log or `Diag` (the remaining `println!`/`eprintln!` calls are `rpy-ctl` command output and the broker's start-failure message on stderr)
- [ ] No network-capable dependency or import (INV-11)
  - not ticked: `inv11_no_network_crates_in_broker` could not run offline (see Flagged for Auditor item 3)
- [x] All new files listed in the Coder's final summary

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
