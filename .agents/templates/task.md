# task.md — [Feature Name]

> **Workflow:** Regulated SDLC — Phase 3 (Coder) | Standard SDLC — Phase 2 (Coder)  <!-- keep one -->
> **Assigned to:** `coder` subagent (`.claude/agents/coder.md`)
> **Coder model:** `claude-haiku-5-5`, effort `high` (pinned in `coder.md` frontmatter; record any change here)
> **Source of truth:** `contracts.md` (the WHAT) and `blueprint.md` (the WHERE) — Standard: `design.md` Sections A and B
> **Status:** `In Progress` | `Complete` | `Blocked`

---

## Acceptance Baseline (filled by Claude — Reviewer: Phase 2 Regulated, Phase 1.5 Standard)
<!-- Read-only for the Coder. The Auditor checks the directory is unchanged since the latest SHA below. -->
<!-- On re-baselining, add the new SHA as a new line; never delete earlier lines (audit trail). -->
- **Directory:** `tests/acceptance/`
- **Baseline SHA:** `<sha>` — YYYY-MM-DD — initial baseline, approved by [user]

## Coder Checkpoints (filled by Claude — orchestrator, before each Coder invocation)
<!-- Read-only for the Coder. The Auditor's boundary check compares against the latest line. Add one line per invocation; never delete earlier lines (audit trail). -->
<!-- Trigger: initial | rejected by <phase> | re-baseline | Phase 1 revision. Any commit after the latest checkpoint (re-baseline, Phase 1 revision) needs a new checkpoint before the Coder runs again. -->
<!-- Rejection limit: the first three "rejected by" lines need no decision. Before writing the fourth (and every later one), stop and ask the user; record the decision on that line, e.g. "rejected by Auditor — round 5 approved by [user]". -->
- **Checkpoint SHA:** `<sha>` — YYYY-MM-DD HH:MM — invocation 1 — initial

## Setup & Scaffolding
- [ ] Create components matching the boxes in `blueprint.md` (you choose the file layout)
- [ ] Install dependencies consistent with the stack summary in `blueprint.md`

## Acceptance Tests (Locked — Run Only)
<!-- Written by the Reviewer (Phase 2 Regulated, Phase 1.5 Standard). Do not create, modify, or delete anything in the acceptance directory. -->
<!-- Standard: smoke/ holds E2E tests that run against staging in Phase 4 — do not run them here. -->
<!-- If a test looks wrong, stop and report it under "Flagged for Auditor" with the test name and clause ID. -->
- [ ] Ran the acceptance suite before writing code — all tests FAILING (red)

## Core Implementation
<!-- Implement only what is needed to make the acceptance tests pass. -->
<!-- Respect component and trust boundaries in blueprint.md. Internal HOW is your choice. -->
- [ ] [Component from blueprint.md]
- [ ] [Component from blueprint.md]
- [ ] All acceptance tests now PASSING

## Unit Tests
<!-- One entry per module/function written above. Unit tests live outside the acceptance directory. -->
- [ ] Write unit tests for [module/function]
- [ ] All unit tests pass locally

## Checklist Before Handoff to Auditor
- [ ] All above tasks checked off
- [ ] Linter passes with zero findings
- [ ] Full acceptance suite passes
- [ ] Nothing in the acceptance directory created, modified, or deleted
- [ ] Component boundaries in code match `blueprint.md`
- [ ] No hardcoded secrets or credentials in code
- [ ] No debug print/log statements left in production code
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

<!--
On re-invocation (Auditor or Tester rejected — coder_feedback.md present at repo root),
append a new block below; do not modify the block above:

### Iteration 2 — YYYY-MM-DD HH:MM
**Triggered by:** coder_feedback.md from Phase 4 Auditor

**Assumptions made:**
-

**Deviations from plan:**
-

**Flagged for Auditor (Claude):**
-
-->
