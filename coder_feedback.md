# Coder feedback — 0.1.2 batch 2 (fix 0007), rejection 1

Source: Windows CI on `83bfb0a`, job `lint-test`, seam step, `tip_tsf_host`: 19 passed, 6 failed. The tests are right; do not touch them.

Failing: `c58_c72_fix0007_b2_push_on_a_document_without_focus_keeps_the_sinks`, `c59_r7_refused_at_test_granted_at_keydown_is_not_eaten`, `e26_c61_refused_reread_at_testkeydown_resets_the_engine`, `e26_c61_refused_reread_while_composing_resets_the_engine`, `inv16_c62_password_while_composing_ends_it_at_testkeydown`, `inv16_c62_switch_to_password_while_composing_ends_the_composition`. The last five passed on `b7579f5`: this is a regression, and it weakens INV-16.

## Observed
- All six set up as: activate with no focus, `Push` the context on the unfocused document, then the first `ITfThreadMgr::SetFocus`. `GetFocus` during the push answers S_OK/null, so `change_of` gives `Elsewhere` and no sink is advised (correct under R3).
- After the first `SetFocus` the TIP gets neither `OnEndEdit` nor `OnLayoutChange` from the focused context, so no sink is on it. Before this fix, the advise in `OnPushContext` hid that.
- Inferred, not proven: TSF does not send the TIP a usable `OnSetFocus` for that first focus. Do not depend on the reason.
- Tests that activate in a focused document pass.

## Required
1. R2 must hold even when no usable focus event arrived. When a key reaches the TIP (OnTestKeyDown and OnKeyDown, before the foreign-edit fold and the policy decision), its context is the focused one. If the sinks are not on that context (compare by IUnknown identity), move them there.
2. When sinks are moved this way, foreign changes may have been missed: mark the policy stale, so it is read again before the key is eaten (C-93, INV-16). When they are already on that context, do nothing: a fresh OnTestKeyDown keeps having no effect (C-59, fix 0006 §10).
3. Remember which context the sinks are on; clear it on unadvise. A failed advise must not fail the key, and must not be recorded as success.
4. Keep R3: a push or pop elsewhere still changes nothing. Do not restore the unconditional advise in `OnPushContext`.
5. No state borrow across a COM call. `service.rs` only (plus `task.md`). Unit-test what can be tested without TSF.
