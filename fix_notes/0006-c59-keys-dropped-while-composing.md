# Fix note 0006 — C-59: keys are not eaten while composing after the TIP's own write marks the policy stale

> **Tier / path:** Standard SDLC — Fix Path, step 1 (Architect)
> **Branch:** `claude/project-thread-bgb9co` (draft PR #11, release v0.1.1)
> **Design:** `design.md` revision 4 (approved). This fix does not edit it.
> **File name:** `fix_notes/0006-…`, because `fix_note.md` holds the approved C-87 note on the same branch.
> **Date:** 2026-12-28
> **Status:** APPROVED by the user on 2026-12-28 (decision card: 「核准,含模擬打字測試」). D-2: option A. D-4: R4 and R5 confirmed (stated on the card). D-3: (i), the recommended wiring, chosen by the orchestrator. F-2 is answered (yes); F-1, F-3 and F-4 are still to come from the user.

## 1. The defect

**Symptom** (user, 0.1.1 build, Windows 11, app not yet named): typing `n` shows candidates. Typing `i` next makes the candidate list go away. The user's wording does not yet say whether `i` appears as a plain letter. The v0.1.0 manual checklist (`nihao`) passed.

**Not reproduced on Windows.** What follows is the leading hypothesis, from reading the code. I checked each step against the current source and the Microsoft documentation.

1. `ContextSink::OnEndEdit` (`crates/rpy-tip/src/service.rs`) sets `policy_stale = true` at the end of every read-write edit session on the focused context. It does not ask whose session it was. Microsoft's documentation (`ITfTextEditSink::OnEndEdit`) says TSF calls it when a read/write `DoEditSession` completes. It also says *"A text service can use the ITfContext::InWriteSession method to determine if it performed the completed edit session."* The TIP's own composition writes (`deliver` → `edit::run(…, read_only = false)`, `TF_ES_SYNC | TF_ES_READWRITE`) are such sessions. **So after every key the TIP writes, the policy is stale.** The input-scope read is a read-only session, so it does not trigger OnEndEdit.
2. `test_key` (OnTestKeyDown) re-reads a stale policy in every state. `key_down` (OnKeyDown) re-reads it **only when idle**. While composing it returns `false` at once if `policy_stale` is set (`if !s.policy.composition || !s.ime_open || s.policy_stale`).
3. So the second key (`i`) is not eaten, and goes raw to the app, whenever the policy is still stale when OnKeyDown runs:
   - **(a)** the host calls OnKeyDown without first calling OnTestKeyDown (nothing refreshes the policy). After `n` the policy is *always* stale, so this case fails every time;
   - **(b)** another read-write session ends between OnTestKeyDown and OnKeyDown (for example the host's own update);
   - **(c)** the scope read in OnTestKeyDown is refused (`KeepStale`, E-26).
   The app then inserts `i` itself. Most hosts end the TSF composition when that happens. `OnCompositionTerminated` → `composition_terminated` hides the window (C-62). That matches the symptom.
4. **Same check, no refresh at all:** `toggle_script` (OnPreservedKey, Ctrl+Shift+F) returns `false` when `policy_stale`, and never re-reads the policy. Ctrl and Shift key-downs map to no engine key (`keymap::key_event` → `None`), so they never trigger the refresh in `test_key`. After any commit the policy is stale, so **the next Ctrl+Shift+F in the same field reaches the app instead of toggling the script**, in idle and composing alike. This does not depend on how the host routes keys, so I rate it highly likely. Smoke J-05 (toggle again after a commit) would catch it, but the smoke suite never runs in CI.
5. The same composing-and-stale check also drops every other composing key that reaches OnKeyDown while stale: digits and Space (commit, so **nothing is learned**: J-03), Backspace, Escape, paging, and Ctrl+Delete (C-15 forget).

**Introduced:** after v0.1.0, by `024dcb3` (SEC-01; checked in git: in its parent `7a3bd3d`, `OnEndEdit` did nothing). v0.1.0 had the same composing check, but `policy_stale` was set only on activation, focus changes and a refused read, never by the TIP's own writes.

**Why it was missed:** in a host that always calls OnTestKeyDown right before OnKeyDown, and allows the read session, the test step re-reads the policy and `nihao` works. Which hosts skip OnTestKeyDown, or edit between the two calls, is unconfirmed (F-1). No automated test drives the TIP through a TSF host. The smoke suite (J-01 to J-05) runs only against staging.

**Competing explanations checked:**

| Explanation | Assessment |
|---|---|
| Re-entrant `RefCell` borrow panics (for example `OnLayoutChange` → `show_window` while `core.window` is borrowed), poisoning the instance (E-24, C-68) | **Unlikely.** `deliver` holds no borrow across `edit::run`; `OnLayoutChange` releases `core.state` before its read session; `OnEndEdit` uses `try_borrow_mut`. A panic would make the instance pass *every* key until deactivation, so `n` would stop showing candidates in that app. **F-2 tells the two apart.** Note: E-24 is only queued, never flushed after poisoning, so `broker.log` cannot confirm or rule it out |
| The candidate list empties at `ni` while the composition continues (for example the system lexicon failed to load) | **Unlikely.** The engine always adds a literal candidate, so the model is never empty while composing. F-3 tells the two apart (underlined `ni` stays, or plain `i` appears) |
| The write for `i` is refused (E-26, the `deliver` error path) | **Unlikely.** The same host accepted the write for `n` |
| A mid-composition scope read fails, giving `[Private]` (C-93) | Does not stop composition (C-44 still composes). It can turn learning off for that commit, so it matters for the "not remembered" report (§8), but not for this symptom |
| Two installed entries; the user had not signed out after installing (an older DLL still loaded) | Possible confounder: the symptom may come from a different build. Out of scope here; the user should sign out and in before re-testing (F-4) |

**How to reproduce (Windows):**
- *User's PC, installed 0.1.1:* in the app that shows the symptom, type `ni`. Then try Notepad. Separately, in Notepad: type `fazhan`, Space, then press Ctrl+Shift+F and type `fazhan`, Space. Expected 0.1.1 result: the toggle is ignored (or Notepad receives Ctrl+Shift+F) and the script does not change (§1 item 4).
- *Automated:* §6.

## 2. Clauses the defect violates

| ID | What it requires | How it is violated |
|---|---|---|
| **C-59** (Eating keys) | `OnKeyDown` eats the key exactly when `handled` is true. Keys are not eaten only when the policy says `composition = false` or OPENCLOSE is closed | In a normal field (policy `composition = true`, IME open) a composing key is passed through because of an internal stale flag, not because of the policy |
| **C-61** | When the engine composes, the TIP keeps the TSF composition showing `inline_text`; on commit the range is replaced | The composition is broken by the TIP's own write marking the policy stale; the raw key reaches the app and the host ends it |
| **C-60** | Ctrl+Shift+F toggles the script in both modes and is not passed to the app (when the policy allows composition) | After any commit the toggle is ignored and the key reaches the app |
| C-15 (via C-59) | Ctrl+Delete forgets the highlighted learned candidate | Dropped the same way while composing and stale |
| J-01, J-03, J-05 (journeys) | `nihao`; select candidate 4; toggle after a commit | Fail in hosts of type (a), and J-05 fails in every host |
| **INV-16** (partly, existing gap) | In a Password/Pin scope no window is shown and nothing is learned | If a re-read *during* a composition finds a Password/Pin scope, the key is not eaten, but the engine keeps composing and the window stays up. Pre-existing in v0.1.0's design of the check; made reachable by SEC-01 |

These must stay true: **INV-16** (keys and Ctrl+Shift+F reach the app in Password/Pin fields), **C-58** (scope read on focus change, through C-93), **C-93** and **E-26** (a refused scope read never lets a key be eaten), **INV-02** (`would_handle` has no side effects apart from the policy refresh), **C-62**, **C-68**, and the SEC-01 protection for single-context hosts (Chromium, Edge, Firefox, RichEdit) that move between fields without a focus change.

## 3. Intended correction (WHAT, not HOW)

- **R1 — the TIP's own writes do not invalidate its policy.** A read-write session the TIP itself performed (composition start, update, commit, cancel) does not, on its own, make the policy stale. After `n`, the TIP handles `i` in the same field however the host orders its key calls.
- **R2 — foreign changes still invalidate it.** A completed edit session the TIP did not perform (text or selection changed by the host or another client) still marks the policy stale, in idle and composing states alike. Focus changes, push/pop context and activation stay as they are. Idle keys still always re-read the scope (SEC-01, M-09). The fix must not weaken this.
- **R3 — a stale policy is re-read before every key decision.** At OnKeyDown, at OnPreservedKey (Ctrl+Shift+F) and at a Shift tap, in idle and composing alike, a stale policy is re-read from the context before deciding whether to eat the key. Only then is the key eaten, under the refreshed policy. OnTestKeyDown keeps its current refresh.
- **R4 — a re-read during a composition that disallows composition ends it.** If the refreshed policy says `composition = false` (Password/Pin scope, read-only context, keyboard disabled or empty context), the key is not eaten (INV-16, C-59). The composition is then handled as C-62 handles a focus move: the engine resets without learning, nothing is learned, the window hides, the UI element ends, and inline text already in the document stays.
- **R5 — a refused re-read fails closed.** If the scope read is refused (E-26), the policy stays stale and the key is not eaten (C-93, E-26). During a composition the result is the E-26 behaviour of C-61: the engine resets without learning, the window hides, and the key passes through. The next key tries the read again.
- **R6 — no other behaviour change.** Idle-key handling, composition start (settings reload, broker prepare), the scope mapping, `host_policy`, and the click and compartment paths are unchanged.

R1 and R3 are each enough to fix the reported symptom. R1 removes the cause in the common case. R3 closes cases (b) and (c) and the Ctrl+Shift+F path. Both are required. The Coder chooses how; `ITfContext::InWriteSession` is one documented way to detect the TIP's own sessions, not a requirement.

**Residual risk (accepted unless you say otherwise):** R1 assumes TSF reports a host's own change as a separate edit session, not merged into the TIP's session. As far as I know, the host cannot change the document while the TIP holds the lock. If a host ever moved into a password field inside the TIP's own session, the next idle key would still catch it (SEC-01). During a composition it would go unnoticed until the composition ends, as in v0.1.0.

## 4. What must not change

- Section A: no interface, error code, invariant, protocol or `PROTOCOL_VERSION` change. No new E-code.
- `input_scope.rs`, `rpy_core::scopes_from_query`, `host_policy`, `compartment.rs`, `broker_link.rs`, `design.md`, the installer.
- No product test seam is needed for the recommended test (§6, option A).
- **Mixed versions:** none. The fix is inside one DLL, so an app that still has the old DLL loaded keeps the old behaviour until it restarts.

## 5. Blast radius

- **Code that may change:** `crates/rpy-tip/src/service.rs`: `ContextSink::OnEndEdit` (R1, R2), `key_down`, `toggle_script`, `feed_shift` and `test_key` (R3), the composing-and-policy-off path (R4, R5), plus unit tests in that file. Only if the Coder needs it: `crates/rpy-tip/src/edit.rs` (for example to mark the TIP's own sessions), with no behaviour change for its callers.
- **Callers:**
  - `key_down` ← `KeySink::OnKeyDown`;
  - `test_key` ← `OnTestKeyDown`;
  - `toggle_script` ← `OnPreservedKey`;
  - `feed_shift` ← `key_down`, `key_up`, `OnTestKeyDown`, `OnTestKeyUp`;
  - `refresh_policy` ← `test_key`, `key_down`, `feed_shift`, `ThreadSink::OnSetFocus`, `OnPushContext`;
  - TIP write sessions through `deliver` ← `key_down`, `feed_shift`, `click`, `set_chinese`, `toggle_script`. Each of these ends in OnEndEdit.
- **Dependants that read `policy_stale`:** `prepare_broker` and `reload_settings_at_start` (both skip work while stale). Fewer stale states make them run as in v0.1.0.
- **Tests:** new tests in `tests/acceptance/` (Reviewer, step 2). Possibly new `windows` crate *features* for the acceptance crate (for example COM/OLE/Variant types). That is the same pinned crate, so no new dependency and no `Cargo.lock` change. With D-3 (i), one line in the seam step of `.github/workflows/sdlc-ci.yml`. No existing assertion changes.

## 6. Reproducing tests (Reviewer, step 2) — options

The decision logic is private (`service.rs` is a private module of `rpy-tip`), and the smoke suite never runs in CI. Two ways to get a test that would really catch this:

**Option A (recommended): an in-process TSF host test** (`tests/acceptance/tests/tip_tsf_host.rs`, Windows only, names C-59/C-60/C-61/INV-16/E-26).
- **Setup:** the test creates `ITfThreadMgr` (`CoCreateInstance(CLSID_TF_ThreadMgr)`) and activates it. It creates a document manager and a context over a minimal `ITextStoreACP` written in the test: text buffer, selection, lock grant, an InputScope it can set, a switch that refuses sync read locks, and a way to notify its own text or selection change. It pushes the context and sets focus.
- **Driving the TIP:** the test gets the TIP through the release DLL's own `DllGetClassObject(CLSID_TEXT_SERVICE)`, as `tip.rs` already does, and calls `ActivateEx` with the test's thread manager and client id. **No product seam and no registration.** The test copies the DLL to an empty temp folder first, so no `rpy-broker.exe` sits beside it and the TIP never launches a broker. Keys go through `ITfKeystrokeMgr::TestKeyDown`/`KeyDown`; Ctrl+Shift+F goes through `SimulatePreservedKey`. Compositions are observed through the store (for example `ITfContextOwnerCompositionSink`) and its text.
- **Reproducing (red today):**
  1. `KeyDown('n')`, then `KeyDown('i')`, with no `TestKeyDown`: both eaten, one composition alive, inline `ni` (C-59, C-61; case a).
  2. `TestKeyDown`+`KeyDown('n')`; `TestKeyDown('i')`; the store notifies a foreign selection-only change inside the composition; `KeyDown('i')` is eaten (R2, R3; case b).
  3. Type `ni`, Space (commit), then `SimulatePreservedKey(Ctrl+Shift+F)` reports eaten, and the next `fazhan`+Space commits Traditional text (C-60, §1 item 4). This needs the system lexicon, so the test points the TIP's data folder at the built `system.rpylex`, or asserts only "eaten".
- **Guards (some red today, then green):**
  4. A Password scope set before typing: no key eaten, no composition (INV-16; green today).
  5. Idle, the store switches scope to Password and notifies a foreign change, with no focus change: the next key is not eaten (SEC-01; green today).
  6. Composing `n`, the store switches to Password and notifies a foreign change: `i` is not eaten, the composition ends without a commit, the inline `n` stays (R4, INV-16; **red today** on the reset part).
  7. Composing `n`, the store refuses the next sync read: `i` is not eaten, and the engine is reset (a following `h` starts a new composition) (R5, E-26; red today on the reset part).
- **What A cannot prove:** how a real app routes keys (CUAS/IMM32 apps, Chromium, the user's app), the real timing of host edits, or that real hosts never merge their changes into the TIP's session (§3 residual risk). It also does not draw or check the candidate window's appearance.
- **Feasibility risks (honest):** (i) it is unproven that an unregistered TIP activated by a direct `ActivateEx` call gets its key sink routed by `ITfKeystrokeMgr` (the TIP advises with the test's client id). (ii) TSF may behave differently on the CI runner's desktop or session. (iii) A minimal `ITextStoreACP` is a sizeable piece of test code (about 25 methods, most returning `E_NOTIMPL`). **Mitigation:** the Reviewer spikes setup first. If routing or TSF creation fails, the tests report INCONCLUSIVE and do not pass (the `tip_unload.rs` convention), and the Reviewer returns for D-2 again, without falling back silently. Red is confirmed only on windows-2025 CI.

**Option B: a pure decision function, unit-tested.** For example: "given idle/composing, stale, own-or-foreign session, read outcome → refresh?, eat?, reset?".
- **Cannot be locked:** to be locked in `tests/acceptance/` it would have to be public in `rpy-tip` or `rpy-core`. That is a new public interface, which fails the Fix path scope rule, so it is a full change. As a private unit test, the Coder writes it and the Reviewer cannot lock it.
- **Cannot catch this class of bug:** the defect is in the *wiring*, meaning which event sets the flag and which entry point skips the refresh, not in a decision table. A correct pure function can pass while OnEndEdit still marks own writes stale or OnPreservedKey still skips the refresh. It also cannot show that TSF calls OnEndEdit for the TIP's own writes.

**Recommendation:** A as the locked reproducing suite. B-style private unit tests are welcome as the Coder's unit tests, but not as the lock. If A's spike fails, the fallback (D-2) is B as Coder unit tests, plus a mandatory manual check on the user's PC and a manual run of smoke J-01, J-03 and J-05 before release.

**Manual check (user's PC, Phase 4):** in the app that failed, and in Notepad: `nihao`+Space gives `你好`; `shi`+`4` then `shi` (J-03); Ctrl+Shift+F after a commit toggles (J-05); a browser password field receives raw keys (J-07 equivalent).

**Amendment 2026-12-28 (Reviewer, re-baseline of option A; no change to §1–§5 or to what the tests assert):**
- **What happened:** CI run 52272889263 (windows-2025) ran the first baseline. All 8 tests were INCONCLUSIVE at setup. `ITfTextInputProcessorEx::ActivateEx` returned E_INVALIDARG (0x80070057) with both client ids: 31 from `ITfClientId::GetClientId(CLSID_TEXT_SERVICE)` and 32, the app's id. The likely cause, not proven, is that the real `ITfKeystrokeMgr::AdviseKeyEventSink` refuses a text service that TSF did not activate from a registration. It is the first TSF call in `activate` that can fail. This is feasibility risk (i).
- **The harness change:** the TIP is now activated with a test-owned proxy thread manager. The proxy keeps the key sink (`AdviseKeyEventSink`) and the preserved keys (`PreserveKey`). It forwards every other call to the real thread manager and logs each call with its HRESULT: focus, documents, `ITfSource` sinks, `GetGlobalCompartment`, `GetActiveFlags`. It offers no `ITfUIElementMgr`, so the TIP draws its own window. The harness then calls the captured sink's `OnTestKeyDown`/`OnKeyDown`/key-ups, and `OnPreservedKey` when the key is preserved, with the real focused context on the STA thread. The TIP's client id is the first id that real TSF grants a probe edit session to. Contexts, edit sessions, OnEndEdit, `InWriteSession`, compositions and focus stay real TSF. Still no registration, no product change, no system change.
- **What it no longer shows:** how the real `ITfKeystrokeMgr` routes keys to a TIP, and whether TSF itself calls `OnTestKeyDown` before `OnKeyDown`. The harness now chooses the call order (TestKeyDown+KeyDown, or KeyDown only), which is how cases (a) and (b) are reproduced. The manual check (above) is still the only check of real key routing.

## 7. Why this qualifies for the Fix path

| Rule (standard_sdlc.md, Fix Path) | Holds? | Reason |
|---|---|---|
| An existing clause describes the correct behaviour | **Yes** | C-59 (eat exactly when `handled`; refuse only when the policy disallows composition or the IME is closed), C-60, C-61. R4 and R5 follow from INV-16, C-62, C-61 and E-26 |
| Section A does not change | **Yes** | No interface, error code or invariant change |
| No schema or data migration | **Yes** | In-memory state only |
| No new dependency | **Yes** | Option A uses the pinned `windows` crate (features at most) and the existing DLL exports |
| No trust-boundary change | **Yes** | The policy rules (C-44, C-93) and their inputs are unchanged. R2 keeps every foreign-change trigger; R5 keeps fail-closed |

**Conclusion:** it qualifies, provided you accept R4 and R5 as readings of existing clauses (D-4). If you would rather a composition survive a refused or password re-read in some other way, that is new behaviour and needs a `design.md` revision.

## 8. Interaction with fix 0005 (same release)

- **Files:** no overlap. 0005 touches `section.rs`, `broker_link.rs` (and maybe `win.rs`, `seam.rs`, `build.rs`); 0006 touches `service.rs` (maybe `edit.rs`). With option A, 0006 adds no seam export, so the seam list in `a6_release_dll_has_no_test_seam` is not touched twice.
- **Symptoms overlap:** the "new words are not remembered" report may be partly this defect. If the selecting digit or Space reaches the app raw while stale, the TIP commits nothing and sends no `Learn` (§1 item 5). So 0005's manual check should run in Notepad, or after 0006 is in.
- **Order:** separate baselines and separate Coder rounds, so each Auditor scope check has one component list. Either order works. Both notes are pending approval.
- **Release:** v0.1.1 is still Unreleased; this fix also blocks it.

## 9. Decisions and facts for the user

- **D-1:** approve this fix note (Fix path).
- **D-2:** test approach. **(A) recommended:** the in-process TSF host, with the spike and INCONCLUSIVE rule of §6. **(B)** a pure function unit-tested by the Coder, unlocked, plus a manual check. Not recommended as the reproducing test.
- **D-3 (only with A):** where it runs. **(i) recommended:** `--ignored`, in the existing Windows CI seam step. One added `cargo test … --test tip_tsf_host -- --ignored` line, test wiring only. **(ii)** the default suite, with no CI change but TSF flakiness risk in every run.
- **D-4:** confirm R4 and R5. A re-read during a composition that finds a Password/Pin/read-only field, or is refused, ends the composition without learning, hides the window and passes the key, leaving the inline text in place.
- **Facts that would confirm or redirect the diagnosis** (please ask the user):
  - **F-1:** which app shows the symptom, and does Notepad show it too?
  - **F-2:** after it happens, does typing `n` again in the same app still show candidates? **Answered 2026-12-28: yes**, so the cause is not a poisoned instance (E-24).
  - **F-3:** after `i`, is there a plain `ni` (or `n` underlined plus a plain `i`), or is `ni` still underlined with no list?
  - **F-4:** after signing out and in (with only one RustPinyin entry left), does it still happen?

## 10. Amendment 2026-12-28 (Architect, after the audit of `ac2b902`): R4/R5 at OnTestKeyDown

**Why:** the Auditor found that R4 and R5 never run in strict hosts. A strict host calls OnKeyDown only when OnTestKeyDown returned TRUE, which is the documented pattern. In that case the re-read happens in `test_key`, which returns FALSE, and the engine keeps composing with the window up. The cause is in this note, not the code. §3 R3 said "OnTestKeyDown keeps its current refresh", and §2 described INV-02 as "no side effects apart from the policy refresh". That is not what `design.md` says: INV-02 is about the engine's `would_handle` ("has no side effects and agrees with `handle_key`"), not about the TIP's OnTestKeyDown. §2's wording of INV-02 is withdrawn.

**Amended requirements (in addition to §3):**
- **R4/R5 apply wherever the re-read happens, OnTestKeyDown included.** If OnTestKeyDown re-reads a stale policy during a composition, and the read disallows composition (R4) or is refused (R5), then:
  - OnTestKeyDown returns FALSE;
  - the composition ends exactly as §3 R4/R5 say: the engine resets without learning, the window hides, the UI element ends, and the inline text stays.
- **A fresh-policy OnTestKeyDown still has no effect on the composition.** When the policy is fresh, or a stale policy re-reads as allowed, OnTestKeyDown only answers `would_handle`. It changes neither the engine nor the composition nor the window.
- **R7 — one keystroke, one answer.** Some hosts call OnKeyDown for the same keystroke even after OnTestKeyDown ended a composition under R4/R5 and returned FALSE. That OnKeyDown is **not eaten and starts no composition**, even if its own re-read now succeeds and the TIP is idle. The next keystroke follows the normal idle rule (re-read, then compose if allowed).
  - **Why not just the idle rule:** TSF treats OnTestKeyDown's answer as the TIP's answer for that keystroke. C-59 pairs the two calls: OnTestKeyDown returns `would_handle`, and OnKeyDown eats exactly when `handled`. Eating the key after answering FALSE breaks that pairing, and a host that has already passed the key on would show the character twice.
  - **Not covered by R7:** when TestKeyDown returns FALSE while idle with no composition ended, the existing behaviour is unchanged. This fix does not widen to that case.

**Why this is within the approved D-4 and `design.md`:** the D-4 card said that if the field turns into a password field, or cannot be confirmed, while composing, the composition ends without learning. It set no host or call-order limit. INV-16 says "no window is shown" in a Password/Pin scope, which the current strict-host behaviour breaks. C-62 already covers ending a composition. INV-02 constrains the engine's `would_handle`, which remains side-effect free; the reset is a separate TIP action. R7 only enforces C-59's existing pairing. There is no Section A, error-code or trust-boundary change. I do not disagree that this is within the approval.

**Additional locked tests (Reviewer, re-baseline; clause IDs in each name):**
- 6b `inv16_c62_password_while_composing_ends_it_at_testkeydown` (TestKeyDown-only route): `i` gives FALSE; the composition ends without a commit; `n` stays; the window is hidden. Red today.
- 7b `e26_c61_refused_reread_at_testkeydown_resets_the_engine` (TestKeyDown-only): `i` gives FALSE; the engine resets (the next `h` starts a new composition); the window is hidden. Red today.
- 8 `c59_r7_refused_at_test_granted_at_keydown_is_not_eaten` (TestKeyDown then KeyDown; the read is refused at test time and granted at KeyDown): the KeyDown is not eaten and no new composition starts; the next keystroke composes. Red after 6b/7b are fixed naively.
- 9 `c59_fresh_testkeydown_has_no_composition_effect` (guard): a TestKeyDown while composing under a fresh policy, with no KeyDown, causes no composition event and keeps the inline text and the window.

**Scope:** still `crates/rpy-tip/src/service.rs` only (§5). Flow: re-baseline (Reviewer), then a Coder round, then a new audit.
