# Fix note 0007 — C-58: context sinks missing after activation, and context push/pop on a document without focus

> **Tier / path:** Standard SDLC — Fix Path, step 1 (Architect)
> **Branch:** `claude/project-thread-2ldnaq` (from main `2329338`, v0.1.1), release 0.1.2, separate batch after the revision 5 work
> **Design:** `design.md`. This fix does not edit it. The clauses used here are the same in revision 4 (approved) and revision 5.
> **Date:** 2026-12-31
> **Status:** APPROVED by the user on 2026-12-31 ("計劃核準"), including D-2

## 1. The defects

All of this comes from reading `crates/rpy-tip/src/service.rs`. Nothing has been reproduced on Windows.

**Defect A: no layout or edit sink between activation and the first focus change.** `activate` advises the key, thread-manager and compartment sinks, but not the text-edit and layout sinks of the context that already has focus. Only `ThreadSink::OnSetFocus` and `OnPushContext` call `advise_context_sinks`. When the user picks the IME with Win+Space in a window that already has focus, no focus event follows. Until the focus changes:
1. `OnLayoutChange` never arrives, so the candidate window stays where it was when the host scrolls or moves.
2. `OnEndEdit` never arrives, so a foreign change never marks the policy stale. If a page turns the field into a password field during a composition, the next key is still eaten and the window stays up. While idle this does not happen, because every idle key re-reads the scope.

**Defect B: a push or pop on a document without focus acts on the current composition.** TSF calls `OnPushContext` when a context is added to a document's stack, and `OnPopContext` when one is removed. The code never checks whether that document has focus.
1. `OnPushContext` always calls `focus_lost`, so a push elsewhere on the thread drops the composition in progress.
2. It then moves the sinks to the pushed context and derives the host policy from it, although the user is typing in another one. Defect A's symptoms follow.
3. `OnPopContext` also calls `focus_lost` and removes the sinks every time. After a pop on the *focused* document, nothing advises the sinks of the context that is now on top. (Found while reading; not part of the user's report. See D-2.)

**How to reproduce (expected):**
- *A1:* focus Notepad with a long text, press Win+Space to select RustPinyin, type `ni`, scroll with the wheel. The window does not follow the text.
- *A2 and B:* in the in-process TSF host (§6).

## 2. Clauses the defects violate

| ID | What it requires | Violated by |
|---|---|---|
| **C-58** (Setup) | `ActivateEx` advises "the focused context's text-edit and layout sinks" | A; B2 and B3 (the sinks are not on the focused context) |
| **C-58** (Host traits) | The policy comes from the focused context's input scope | B2 |
| **C-72** | The window moves on every layout change | A1, B2, B3 |
| **INV-16** | In a Password or Pin scope no key is eaten and no window is shown | A2; B2 and B3 in the same way |
| **C-61**, **C-62** | The composition stays until commit; it is reset when the host ends it or "focus moves to another context" | B1: focus has not moved |

These must stay true: C-59, C-60, C-63, C-68, C-93, E-26, INV-15, and fix 0006 (R1 to R7).

## 3. Intended correction (WHAT, not HOW)

- **R1 — sinks from activation on.** If a document has focus when the TIP is activated, its top context's text-edit and layout sinks are advised as part of activation. With no focused document, activation still succeeds and the first focus change advises them, as now. A failed advise does not fail activation.
- **R2 — sinks follow the focused context.** At any time, the sinks are on the top context of the focused document and on no other. Deactivation removes them.
- **R3 — push or pop elsewhere changes nothing.** A push or pop on a document that does not have focus leaves the composition, the engine, the window, the policy, the Shift detector and the sinks as they are.
- **R4 — push or pop on the focused document is a context change.** The composition ends as C-62 says. The sinks and the policy then follow the context that is now on top. With no context left, the behaviour is that of losing focus.
- **R5 — unknown focus fails closed.** If the TIP cannot tell which document has focus, or which document the context belongs to, it ends the composition without learning and marks the policy stale. The policy is then read again before any key is eaten.
- **R6 — nothing else changes.** A mid-composition switch to a password field is handled by the existing 0006 rules once `OnEndEdit` arrives.

## 4. What must not change

- Section A: no interface, error code, invariant, protocol or file format.
- `edit.rs`, `input_scope.rs`, `compartment.rs`, `layout.rs`, `window.rs`, `broker_link.rs`, `design.md`, the installer.

## 5. Blast radius

- **Code that may change:** `crates/rpy-tip/src/service.rs` only: `activate`, `advise_context_sinks`, `unadvise_context_sinks`, `ThreadSink::OnPushContext`, `ThreadSink::OnPopContext`, and unit tests in that file.
- **Callers:** `advise_context_sinks` ← `OnSetFocus`, `OnPushContext`; `unadvise_context_sinks` ← `advise_context_sinks`, `deactivate`, `OnSetFocus`, `OnPopContext`; `focus_lost` ← `KeySink::OnSetFocus`, `ThreadSink::OnSetFocus`, `OnPushContext`, `OnPopContext`; `refresh_policy` ← also `test_key`, `key_down`, `feed_shift`, `toggle_script`.
- **Side effect to watch:** with R1, the TIP starts to receive `OnEndEdit` for its own writes right after activation. Fix 0006 (R1) must keep those from marking the policy stale. The existing test `c58_c59_tip_activated_in_a_focused_document_composes_before_and_after_a_switch` guards this.

## 6. Reproducing tests (Reviewer, step 2)

In `tests/acceptance/tests/tip_tsf_host.rs` (Windows CI, seam step, `--ignored`). The harness already has `activate_after_focus`, `extra_docs` and layout notifications.
1. **A1 (C-58, C-72):** activated in a focused document, composing `ni`; the store moves its text rect and reports a layout change; the window moves. Red today.
2. **A2 (C-58, INV-16):** activated in a focused document, composing `n`; the store switches to Password and reports a foreign change. `i` is not eaten, the composition ends without a commit, and the window hides. Red today.
3. **B1 (C-61, C-62):** composing in document A, a context is pushed on document B, which has no focus. The composition goes on, and `i` then Space commit normally. Red today.
4. **B2 (C-58, C-72):** after the push in test 3, a layout change in A still moves the window. Red today.
5. **B3 (C-58), if D-2 is yes:** a context is pushed on the focused document and popped again. Composing then works, and a layout change moves the window. Red today. A pop on B while composing in A leaves the composition alone. Red today.
6. **Guard (C-62):** a push on the focused document while composing ends the composition without a commit. Green today.

If TSF does not deliver these events in the test host, the tests report INCONCLUSIVE and never pass, as in fix 0006.

**Manual check (user's PC):** A1 in Notepad and in a browser, right after Win+Space.

## 7. Why this qualifies for the Fix path

| Rule (standard_sdlc.md, Fix Path) | Holds? | Reason |
|---|---|---|
| An existing clause describes the correct behaviour | **Yes** | A: C-58 names these sinks in `ActivateEx`, word for word. B: C-58 ties sinks and policy to the *focused* context, and C-62 resets only when the host ends the composition or focus moves |
| Section A does not change | **Yes** | R5 follows from C-93 and E-26: when in doubt, no key is eaten |
| No schema or data migration | **Yes** | In-memory state only |
| No new dependency | **Yes** | The pinned `windows` crate only |
| No trust-boundary change | **Yes** | The policy rules are unchanged. They now read the right context |

**Conclusion:** both defects qualify.

## 8. Decisions for the user

- **D-1:** approve this fix note (Fix path).
- **D-2:** include the related `OnPopContext` defect (B3). **Recommended: yes.** It is the same cause in the same file, and without it the missing-sink symptom can still occur.

## 9. Addendum (orchestrator, 2026-12-31, after Windows CI on `83bfb0a`)

Six TSF host tests failed: when a context is pushed before its document first gets focus, no sink ended up on the focused context. Version 0.1.1 was covered by the advise in `OnPushContext`, which R3 removes. The correction keeps R1 to R6 as approved. To satisfy R2, the key entry points (`OnTestKeyDown`, `OnKeyDown`) in the same file also check that the sinks are on the key's context. This adds `test_key` and `key_down` to the functions listed in section 5. No contract, dependency or trust-boundary change.
