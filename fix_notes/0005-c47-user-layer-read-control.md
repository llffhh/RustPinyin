# Fix note 0005 — C-47: the TIP can never read the user-layer section (owner check without READ_CONTROL)

> **Tier / path:** Standard SDLC — Fix Path, step 1 (Architect)
> **Branch:** `claude/project-thread-bgb9co` (draft PR #11, release v0.1.1)
> **Design:** `design.md` revision 4 (approved). This fix does not edit it.
> **File name:** this note is `fix_notes/0005-…`, not `fix_note.md`, because `fix_note.md` holds the approved C-87 note on the same branch.
> **Date:** 2026-12-28
> **Status:** APPROVED by the user on 2026-12-28 (decision card: 「核准,含完整測試」). D-2: option B. D-3: R6 included (explicit owner, stated on the card).

## 1. The defect

The user reports on the 0.1.1 build that learned words are never remembered. I found the cause by reading the code. **It has been confirmed on the user's PC (2026-12-28, read-only check, installed 0.1.1), but not yet in an automated test.** On the running broker's `Local\rpy-layer-*` section, opening with `FILE_MAP_READ` succeeds and `GetSecurityInfo(OWNER)` then fails with error 5; opening with `FILE_MAP_READ | READ_CONTROL` also fails with error 5, which confirms that both sides must change. The broker kept publishing (`layer_published` generations 2 to 4), so only the read-back fails. On 2026-12-28 the user found `code=E-03` in `broker.log` on their PC. That matches this diagnosis; since candidates do appear, the system lexicon (the other main source of E-03) loaded.

In `crates/rpy-tip/src/broker_link.rs`, `read_section` (called from `BrokerLink::user_layer`):
1. opens the section named in `Response::UserLayer` with `OpenFileMappingW(FILE_MAP_READ)`. That is `SECTION_MAP_READ` (0x4) only;
2. calls `rpy_core::win::section_owner_matches_self(handle)`. That function calls `GetSecurityInfo(..., OWNER_SECURITY_INFORMATION, ...)`. Microsoft's documentation says: *"To read the owner, group, or DACL from the object's security descriptor, the calling process must have been granted READ_CONTROL access when the handle was opened."* The handle does not have READ_CONTROL, so `GetSecurityInfo` fails and the function returns `Err`;
3. turns the `Err` into `false` (`unwrap_or(false)`) and returns `Err("E-03")`.

So `read_section` returns E-03 on every call. `user_layer` enqueues `Diag{E-03}`, sets the layer to `None` and leaves `layer_stale = true`. The engine never gets a user layer from the broker.

The broker side blocks the obvious one-sided fix. In `crates/rpy-broker/src/section.rs`, `create` sets the DACL `D:(A;;0x0004;;;<user>)(A;;0x0004;;;OW)` plus the label `S:(ML;;NRNW;;;ME)`. The OWNER RIGHTS (`OW`) ACE replaces the owner's implicit READ_CONTROL and WRITE_DAC rights, and no ACE grants READ_CONTROL. A TIP that asked for `FILE_MAP_READ | READ_CONTROL` would therefore be refused at the open. **Both sides have to change.**

- **Introduced:** by `024dcb3` (after v0.1.0; checked in git: it adds `section_owner_matches_self` and its call in `read_section`). v0.1.0 has the same DACL but no owner check, so it is not affected.
- **Learning is still stored.** `Service::learn` (`crates/rpy-broker/src/service.rs`) writes the record with `store.learn` before `publish`, and `publish` compiles and creates the new section. The locked test `c47_user_layer_published_and_regenerated` checks that the stored word appears in the published layer. Only the read-back in the TIP fails.
- **Why it looks like "never remembered":** the session overlay (C-22) is per TIP instance. A word learned in one app shows up first again in that same app, which is all J-03 checks. In any other app, or after the app restarts, the word is missing, because that only comes through the user layer.
- **Why the locked tests miss it:** the `c47_*` tests read the section with their own helper `read_mapping` (`tests/acceptance/src/win.rs`), which opens with `FILE_MAP_READ` and never runs the owner check. No test goes through the TIP's open-and-check sequence.

**How to reproduce (Windows):**
- *On the user's PC, with the installed 0.1.1 build and no new code:* learn a word in Notepad (type `shi`, pick candidate 4), close Notepad, open a new Notepad and type `shi` again. The word is not candidate 1. Then:
  - `%LOCALAPPDATA%\RustPinyin\data\logs\broker.log` contains repeated `diag` events with `code=E-03` (one per composition start while connected);
  - `rpy-ctl.exe status` from the install folder shows an entry count above 0, which confirms the word was stored.
- *Automated:* §6 tests 1 and 2.

## 2. Clauses the defect violates

| ID | What it requires | How it is violated |
|---|---|---|
| **C-47** (1st and 4th bullets) | The broker publishes the user dictionary in a read-only section whose DACL grants only the owning user; **clients map the section read-only and read it** with C-27 bounds checking | The owning user's TIP can never read it: the open-and-check sequence fails on every call |
| **INV-07** (consequence) | After committing X for input I, typing I again gives X first | Holds only inside the same TIP instance (overlay). It fails in a new host process |
| R-04 (traceability only) | Learned user dictionary | Covered through C-47 |

These are **not** violated today and must stay true: C-47's read-only and owner-only rules, TB-5, C-65 (the TIP runs without the user layer when it cannot get one), and C-66 (failures reported as `Diag`).

## 3. Intended correction (WHAT, not HOW)

For a section published by the broker (C-47), the fix must guarantee:
- **R1 — the owning user can read it.** A process running as the broker's user, not an AppContainer, at Medium integrity or higher, can open the section by name, run the owner check, map it and read it. The TIP's `BrokerLink::user_layer` then returns the published layer: an empty store gives an empty layer, and a learned word is in the next generation.
- **R2 — the owner check stays and fails closed.** The TIP still checks that the section's owner is its own user SID before mapping it. Any failure (open, query, an invalid SID, a different owner) gives E-03 and no layer. The check is not removed, not skipped, and not changed so that an error counts as a match. (It is labelled SEC-03 in code comments. That is a code label, not a `design.md` ID.)
- **R3 — still read-only and owner-only.** The section's DACL still grants only the owning user (and OWNER RIGHTS). The only right added is the minimum the owner check needs, which is READ_CONTROL (reading the security descriptor). No client can get write access to the contents (`SECTION_MAP_WRITE`, `SECTION_EXTEND_SIZE`), `WRITE_DAC`, `WRITE_OWNER` or `DELETE`. The OWNER RIGHTS ACE still stops the owner from changing the DACL.
- **R4 — Low integrity is still refused.** The Medium label with NO_READ_UP and NO_WRITE_UP stays when the broker runs at Medium or higher. A Low-integrity process of the same user gets no access to the section, READ_CONTROL included.
- **R5 — the TIP asks for no more than it needs.** The TIP opens the section with map-read plus READ_CONTROL and nothing else, and still maps the view read-only.
- **R6 — the owner is the user** (only if D-3 is approved). The section's owner is the broker's user SID, whatever the creating token's default owner is. Today the DACL string sets no owner, so the owner is the token's default owner. For an elevated administrator that is usually BUILTIN\Administrators, which makes the R2 check fail even after R1–R5 are in place (§8).

The Coder chooses how.

## 4. What must not change

- The wire protocol, `Request`/`Response`, `PROTOCOL_VERSION`, every Section A signature, and the error codes. A failed read is still E-03, or E-05 for size. No new code.
- Section naming (`Local\rpy-layer-…` with the CSPRNG suffix), the name check in `is_valid_section_name`, `MAX_LAYER_BYTES`, the volatile copy, the grace ring of previous sections, and `publish` semantics.
- The pipe, the handshake and the identity checks (TB-2, C-48, C-50).
- No change to `rpy-ctl`, the installer, `design.md` or the CI workflow. The exception is the seam wiring if D-2 option B is chosen (§6).

**Mixed versions.** The MSI ships the broker and the TIP together, but an app that is still running keeps its old TIP DLL loaded (`bin\<version>\`). A broker shut down by the installer is replaced at once (C-87). If that shutdown fails, the old broker keeps running.

| Broker | TIP | Result |
|---|---|---|
| new | new | Works (R1) |
| old 0.1.1 (READ_CONTROL not granted) | new | The open is refused, E-03, no user layer. **Same as today**, and fails closed |
| new | old 0.1.1 (still loaded in a running app) | The owner check fails as today, E-03. This app gets the layer after it restarts |
| new | v0.1.0 (no owner check) | Reads the layer as before. Not worse |

No combination gives a client more access than today, except READ_CONTROL for the owning user.

## 5. Blast radius

- **Code that may change:**
  - `crates/rpy-broker/src/section.rs` → `create` (the security descriptor: R3, R4, R6) and its unit tests. If R6 is included, the unit tests that pass `S-1-5-18` as the owner SID must change, because a normal process cannot make SYSTEM the owner.
  - `crates/rpy-tip/src/broker_link.rs` → `read_section` (the access requested: R5) and its unit tests.
  - `crates/rpy-core/src/win.rs` → `section_owner_matches_self`. It should not need a change. If it is changed, every failure must still give `Err` or `Ok(false)`.
  - Only with D-2 option B: `crates/rpy-tip/src/seam.rs` and `crates/rpy-tip/build.rs` (the seam DEF list), both `test-seam` only.
- **Callers:**
  - `read_section` ← `BrokerLink::user_layer` ← `prepare_broker` in `crates/rpy-tip/src/service.rs`, at each composition start while connected.
  - `section::create` ← `create_layer` ← `publish` in `crates/rpy-broker/src/service.rs`, on startup and on every Learn, Forget, Import, Clear and Restore.
  - `section_owner_matches_self` ← `read_section` only.
- **Dependants (behaviour restored, no change needed):**
  - the engine's `set_sources` (C-22);
  - the acceptance tests `c47_*` in `broker.rs` and `broker_c47_load.rs`. Their helper `read_mapping` opens with `FILE_MAP_READ`, which stays allowed;
  - `mapping_writable` (must still be false);
  - the broker's `service_tests.rs`.
- **Tests:** new reproducing tests and guards in `tests/acceptance/`, and a new subcommand in the test helper `rpy-acc-helper` (Reviewer, step 2). No existing assertion changes, except the seam-name list in `a6_release_dll_has_no_test_seam` if option B is chosen.

## 6. Reproducing tests the Reviewer should lock (step 2)

All tests are Windows-only, use `TestBroker`, and name C-47. **Seam check:** `read_section` is private, and `broker_link` is a private module of `rpy-tip`. `BrokerLink` connects only to `default_pipe_name()`, so no acceptance test can reach the TIP's own sequence today. `rpy_core::win::section_owner_matches_self` is already public (`rpy_core::win` is a public module outside Section A), so test 1 needs no new code.

**Reproducing tests (red today):**
1. **`c47_owner_can_open_with_read_control_and_owner_check_passes`** (no seam). Learn one word, then `GetUserLayer`. Open the section by name with `FILE_MAP_READ | READ_CONTROL`, call `rpy_core::win::section_owner_matches_self` and require `Ok(true)`. Then map it read-only, copy `size` bytes and check that they decode (as `c47_user_layer_published_and_regenerated` does) and contain the word. **Red today:** the open fails with ACCESS_DENIED (R1, R3). **Limit:** it checks the broker side and the shared owner check, not the TIP's own code. A fix to the broker alone would turn it green and leave the TIP broken.
2. **`c47_tip_reads_published_user_layer`** (only with D-2 option B, CI only: `RPY_SEAM_DLL`, `--ignored`, like `tip_unload.rs`). It calls a new `test-seam` export of the seam DLL, which reads a section by name and size through **the same function the TIP's `BrokerLink::user_layer` uses** (open, owner check, map, copy, decode) and returns the result as 0 or the E-code. It requires 0 and the learned word for the broker's published section. **Red today with E-03** (R1, R2, R5).

**Guards (green today, must stay green):**

3. **`c47_owner_check_fails_closed_without_read_control`**: open with `FILE_MAP_READ` only. `section_owner_matches_self` must not return `Ok(true)` (R2).
4. **`c47_section_denies_write_and_security_changes`**: opening the published section with each of `FILE_MAP_WRITE`, `SECTION_EXTEND_SIZE`, `WRITE_DAC`, `WRITE_OWNER` and `DELETE` fails, and `mapping_writable` stays false (R3; this extends the locked `c47_section_is_read_only`).
5. **`c47_low_integrity_cannot_open_section`**: a new subcommand, `rpy-acc-helper section <name>`, run at Low integrity (as the E-18 tests do). It tries `FILE_MAP_READ`, `READ_CONTROL` and both, and exits 0 only if all three are refused (R4). This is test code only.
6. **`c47_owner_check_rejects_foreign_owner`** (only if the test process is elevated). The test creates its own `Local\rpy-…` section owned by BUILTIN\Administrators, with a DACL that grants the user map-read and READ_CONTROL. `section_owner_matches_self` returns `Ok(false)`; with option B, the seam read returns E-03 (R2). If the process is not elevated, it reports INCONCLUSIVE and does not pass (the `tip_unload.rs` convention).

**Elevation caution (for the red check).** If the CI test process is elevated (likely on `windows-2025`, not confirmed), the in-process `TestBroker` creates sections owned by BUILTIN\Administrators. Tests 1 and 2 would then **stay red after a fix that adds only READ_CONTROL**, now failing on the owner. When confirming red, the Reviewer records `is_elevated()` and the failure point (open denied, or owner mismatch). With R6 (D-3), both tests pass in either case.

**Manual check (user's PC, Phase 4):** the §1 reproduction on the fixed build. The word learned in one Notepad is candidate 1 in a new Notepad, and `broker.log` has no new `diag code=E-03` events.

## 7. Why this qualifies for the Fix path

| Rule (standard_sdlc.md, Fix Path) | Holds? | Reason |
|---|---|---|
| An existing clause describes the correct behaviour | **Yes** | C-47: clients map the section read-only and read it; the DACL grants only the owning user |
| Section A does not change | **Yes** | No interface, error code or invariant changes |
| No schema or data migration | **Yes** | Sections are recreated on every publish; nothing persistent changes |
| No new dependency | **Yes** | Option B adds an export behind the existing `test-seam` feature, not a dependency |
| No trust-boundary change | **Yes, by my reading** | TB-5 says "owner-only DACL" and "read-only to clients". The DACL stays owner-only. READ_CONTROL lets the owner read the security descriptor (owner, DACL, label), which holds nothing secret. It gives no access to change the contents or the descriptor. WRITE_DAC, WRITE_OWNER and write stay denied, and Low integrity stays refused. R6 makes the owner the user, which TB-5 and C-47 already assume |

**Conclusion:** it qualifies. One caveat: if you read "read-only to clients" in TB-5 as "map-read and no other right at all", granting READ_CONTROL is a design change and this has to run as a full change (a `design.md` revision). I do not read it that way: the 0.1.1 code took READ_CONTROL away by accident, as a side effect of the OWNER RIGHTS ACE that was meant to remove WRITE_DAC. The comment in `section.rs` names both.

## 8. Other observations (not part of this fix unless noted)

- **Elevated broker (R6, decision D-3).** No owner is set when the section is created, so an elevated broker's sections are usually owned by BUILTIN\Administrators. `rpy-ctl` refuses to auto-launch an elevated broker (SEC-10), but the broker can still run elevated by other routes. I could not confirm whether the installer's `StartBroker` (immediate, impersonated, after `InstallFinalize`) starts the broker elevated. If it does, the user's broker right after an install is elevated, and that alone would also give E-03. This is one more reason to include R6.
- **Cost of the failure on every key.** While the read fails, `layer_stale` stays true. Every composition start therefore sends `GetUserLayer`, retries the open and queues a `Diag`, all within the 45 ms budget (C-65). This may add latency, but nothing links it to the separate typing symptom (below).
- **Out of scope:** "cannot type pinyin smoothly" has no confirmed cause and is not covered by this note. Neither is the user's report of two installed entries or of the input method shown as disabled ("已停用"). Each needs its own diagnosis.
- **Release:** v0.1.1 is still "Unreleased" in `CHANGELOG.md`, so this fix blocks the release. The Publisher decides how it is worded.

## 9. Decisions for the user

- **D-1:** approve this fix note (Fix path).
- **D-2:** the test for the TIP's own path. Options:
  - **(A)** test 1 only, with no product seam. This leaves a gap: a fix to the broker alone would pass.
  - **(B), recommended:** tests 1 and 2. Test 2 needs one more `test-seam`-only export in `rpy-tip`, which is absent from the release DLL and checked by `a6_release_dll_has_no_test_seam` (updated). It runs in the existing seam CI step. Like the precedent in note 0002, this needs your approval.
  - **(C)** move the read sequence into a new public `rpy-core` function shared by the TIP and the test. Not recommended: it adds a public function and a `windows` feature to `rpy-core`, and it fixes the Coder's design in advance.
- **D-3:** include R6, which sets the section's owner explicitly to the user. **Recommended:** without it, an elevated broker (and probably the CI test process) still fails the owner check.
