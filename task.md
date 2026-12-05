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

## Coder Checkpoints (filled by Claude — orchestrator, before each Coder invocation)
<!-- Read-only for the Coder. The Auditor's boundary check compares against the latest line. Add one line per invocation; never delete earlier lines (audit trail). -->
<!-- Trigger: initial | rejected by <phase> | re-baseline | Phase 1 revision. Any commit after the latest checkpoint (re-baseline, Phase 1 revision) needs a new checkpoint before the Coder runs again. -->
<!-- Rejection limit: the first three "rejected by" lines need no decision. Before writing the fourth (and every later one), stop and ask the user; record the decision on that line, e.g. "rejected by Auditor — round 5 approved by [user]". -->
- **Checkpoint SHA:** `<sha>` — YYYY-MM-DD HH:MM — invocation 1 — initial

## Prerequisites (orchestrator, before the first Coder invocation)
- [x] Pinned data sources vendored (2026-12-05: rime-luna-pinyin@84685a7, rime-essay@d95eeae, OpenCC@f850085) into `data/sources/`, with `SOURCES.toml` recording the commit SHA and the SHA-256 of each file:
  - rime-luna-pinyin and rime-essay (LGPL-3.0)
  - OpenCC `STPhrases.txt` and `STCharacters.txt` (Apache-2.0)

  See design.md B.1a, B.8 and Q-06. The Coder has no network access.
- [x] Open questions in design.md B.9 answered: all resolved with their defaults on 2026-12-05 (Q-01 yes, Q-02 yes, Q-06 yes, Q-07 yes, Q-08 yes, Q-09 off, Q-10 yes, Q-11 yes, Q-12 yes)

## Setup & Scaffolding
- [ ] Cargo workspace with the packages in design.md A.1 (`rpy-engine`, `rpy-dict`, `rpy-core`, `rpy-tip`, `rpy-broker`, `rpy-ctl`, `rpy-dictc`) plus the existing `tests/acceptance` packages as members (you choose the file layout)
- [ ] `rust-toolchain.toml` pinned to 1.100.1, edition 2024; `rpy-tip` built with `panic = "unwind"` (C-68)
- [ ] Dependencies exactly as in design.md B.1 "Allowed dependencies", at the pinned versions; `Cargo.lock` committed
- [ ] Licence files: `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE` (project + OpenCC attribution), and the LGPL-3.0/GPL-3.0 texts for the Rime data
- [ ] CI: replace the SETUP placeholders in `.github/workflows/sdlc-ci.yml`:
  - the `lint-test` job runs on `windows-2025`: fmt, clippy `-D warnings`, unit tests, and `cargo test -p rpy-acceptance` in debug and `--release`
  - add an `ubuntu-24.04` job for INV-17
  - smoke tests are not run in CI

## Acceptance Tests (Locked — Run Only)
<!-- Written by the Reviewer (Phase 2 Regulated, Phase 1.5 Standard). Do not create, modify, or delete anything in the acceptance directory. -->
<!-- Standard: smoke/ holds E2E tests that run against staging in Phase 4 — do not run them here. -->
<!-- If a test looks wrong, stop and report it under "Flagged for Auditor" with the test name and clause ID. -->
- [ ] Ran the acceptance suite before writing code — all tests FAILING (red)

## Core Implementation
<!-- Implement only what is needed to make the acceptance tests pass. -->
<!-- Respect component and trust boundaries in design.md Section B. Internal HOW is your choice. -->
- [ ] **Engine (`rpy-engine`)** — C-01–C-25, INV-01–INV-07, INV-18; no Windows dependency (INV-17):
  - syllable inventory and full-pinyin graph, fuzzy pairs
  - sentence candidate, ranking, paging and keys, partial selection
  - learning records and session overlay
  - punctuation that follows the mode, Shift-tap mode switch
  - script switch, Traditional display through `ScriptConverter`
- [ ] **Dictionary (`rpy-dict`)** — C-26–C-36, INV-08, INV-10:
  - `.rpylex` and `.rpyconv` formats with safe readers
  - `CompiledConverter` following the C-25 algorithm
  - `UserStore` (feature `store`): learn, forget, import, export, clear, backups, restore, corruption recovery
- [ ] **Dict compiler (`rpy-dictc`)** — the `rime` and `opencc` subcommands with deterministic output and licence metadata (C-28); produce `system.rpylex` and `s2t.rpyconv` from the vendored sources
- [ ] **Core (`rpy-core`)** — C-37–C-45, C-89, INV-09, INV-19, plus C-46 and C-50 for the IPC parts:
  - config schema, loading and default template; `state.toml` model
  - the built-in style and contrast check
  - host policy, candidate-window placement, `ShiftTapDetector`, `ffi_guard`
  - revision 3 seams: `resolve_caret` (C-90), `OutboundQueue` (C-91), `RetryGate` (C-92); the TIP must use them
  - `code()` on every public error type, returning the A.11 ID; E-14 `Display` names the key (A.1, G-1)
  - IPC types and framing, and the pipe client with its server identity check
- [ ] **Broker (`rpy-broker`)** — C-39, C-47–C-54, INV-12, INV-13, B.6:
  - windowless single-instance pipe server with the client identity check
  - authorisation by client kind, validation and rate limit
  - user layer in shared memory, `state.toml` writes, config template and pickup
  - status, backup and restore, shutdown, logging without text, directory ACLs
- [ ] **Ctl (`rpy-ctl`)** — the console commands `status`, `export`, `import`, `clear`, `restore-backup`, `config-path`, `check-config`, `enable` and `delete-my-data`, with the defined exit codes (C-80–C-83)
- [ ] **TIP (`rpy-tip`)** — C-55–C-69, INV-14–INV-16:
  - COM exports, registration and unregistration
  - activation and sinks, host traits and policy
  - key mapping with Shift-tap detection, Ctrl+Shift+F preserved key and script persistence through the broker
  - composition and display attribute, compartments
  - broker client, data loading, UI-element protocol, panic containment
  - no language-bar item and no other UI
- [ ] **Candidate window (in `rpy-tip`)** — C-70–C-79:
  - layered, never activated, follows the caret
  - per-monitor DPI; one-row built-in style with light/dark, accent colour and script font
  - mouse, UIA provider, WinEvents, render-failure handling
- [ ] **Installer (`installer/`, WiX 7.0.1)** — C-84–C-88:
  - per-machine x64 MSI: prerequisite check, versioned DLL folder, registration through `DllRegisterServer`
  - ACLs, HKLM Run, optional enable-for-user, silent install
  - uninstall order, major upgrade, optional signing step
- [ ] **Branding resources** — placeholder black-and-white branding icon (16–48 px, 32-bit alpha) embedded in the DLL for the profile and the taskbar indicator (C-55, Q-08); not copied from Microsoft assets
- [ ] All acceptance tests now PASSING (`cargo test -p rpy-acceptance` and `--release`)

## Unit Tests
<!-- One entry per module/function written above. Unit tests live outside the acceptance directory. -->
- [ ] Write unit tests for the engine (graph construction, scoring, key state machine, punctuation, script re-rendering)
- [ ] Write unit tests for the dictionary (format writers and readers, converter matching, user store, recovery)
- [ ] Write unit tests for the dict compiler (Rime reading derivation, OpenCC parsing)
- [ ] Write unit tests for core (config, state, style, policy, placement, Shift-tap detector, framing)
- [ ] Write unit tests for the broker (authorisation, rate limit, path validation, generation publishing, state writes)
- [ ] Write unit tests for `rpy-ctl` (argument parsing, `--yes` guard, exit codes)
- [ ] Write unit tests for the TIP's Windows-independent logic (key mapping, host-trait derivation, row layout measurement)
- [ ] All unit tests pass locally

## Checklist Before Handoff to Auditor
- [ ] All above tasks checked off
- [ ] Linter passes with zero findings
- [ ] Full acceptance suite passes
- [ ] Nothing in the acceptance directory created, modified, or deleted
- [ ] Baseline stubs kept: every public signature, derive and `code()` method unchanged; no `#[must_use]` added to contracted items (design.md A.1)
- [ ] B.7a (b) items are implemented so the Auditor can review them (named error paths, `ffi_guard` on every COM entry, no write calls in `rpy-tip`)
- [ ] Component boundaries in code match `design.md` Section B:
  - the engine has no Windows dependencies
  - the TIP has no SQLite, writes no files and creates no UI other than the candidate window
  - only the broker writes `data\` and `state.toml`
- [ ] No hardcoded secrets or credentials in code
- [ ] No debug print/log statements left in production code; no typed text in any log or `Diag`
- [ ] No network-capable dependency or import (INV-11)
- [ ] All new files listed in the Coder's final summary

---

## Coder Notes
<!-- The Coder fills this section. APPEND-ONLY: each invocation adds a new Iteration block; prior iterations are part of the audit trail and must not be edited or removed. -->

### Iteration 1 — YYYY-MM-DD HH:MM
**Triggered by:** initial invocation

**Assumptions made:**
-

**Deviations from plan:**
-

**Flagged for Auditor (Claude):**
-
