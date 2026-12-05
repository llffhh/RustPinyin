---
description: Rapid SDLC Workflow for prototypes, MVPs, and personal projects. Two phases — plan then build.
---
# ⚡ Rapid SDLC Pipeline

Use this workflow for **prototypes, MVPs, hackathon projects, and personal/side projects** where speed is the priority and the cost of failure is low. Two phases only — but the planning gate is non-negotiable.

---

## 🏗️ Phase 1: The Planner (Quick Plan)
**Action:** Spend a short but focused effort understanding the request. Identify what to build, what files to touch, and any obvious blockers. Do not write code.
- **Output:** A brief plan (can be inline in the conversation, no file required for very small tasks — use `design.md` for anything touching more than 3 files: a few lines on the interfaces being added/changed and the components touched).
- **DoD:** User approves the approach (even a quick "yes, go ahead" counts).
- **Failure Path:** If User redirects ➔ Revise plan before coding.

> **Why keep Phase 1 even here?** A 2-minute plan prevents 2-hour rewrites. This is the one habit that survives all tiers.

> **Why one automated test?** It costs a minute, and prototypes tend to grow up. When this one does, it starts with a test instead of none.

> **Schema changes are an automatic escalation.** If the change involves a database migration on shared/persistent data, drop out of Rapid and use Standard (or Regulated) instead. Rapid has no rollback rehearsal step and migrations need one. Local-only or throwaway DBs are still fine in Rapid.

---

## 💻 Phase 2: The Coder/Shipper (Build & Deploy)
**Action:** Build, lint, and ship in a single focused pass. The orchestrator writes the code itself for small changes, or hands it to the `coder` subagent (Haiku 5.5) for larger ones — no worktree, checkpoint, or locked tests in Rapid.
- **Build:** Write the feature or fix. Keep it simple — no over-engineering.
- **Verify:** Run the linter. Fix errors. Write at least one automated test for the happy path and run it. Do a quick manual smoke test.
- **Ship:** Deploy (or commit if no deployment environment exists). Add a one-line entry to `CHANGELOG.md` if the project has one.
- **DoD:** Code runs without errors; Linter passes; At least one automated happy-path test passes; Manually tested the happy path; Change committed/deployed.
- **Bug fixes:** same two phases. Make the automated test one that reproduces the bug — failing before the fix, passing after — and run the project's other tests before shipping.
- **Failure Path:** If something breaks ➔ Fix it before marking done. If the problem turns out to be bigger than expected ➔ Escalate to Standard or Regulated SDLC.

---

## When to escalate out of Rapid

Upgrade to **Standard SDLC** if any of the following appear:
- The feature handles user authentication or sessions
- User data is being stored or transmitted
- The change includes a database migration on shared/persistent data
- More than one other developer will work on this code
- The feature will be shown to paying customers or external users

**How to escalate mid-build:** stop at the end of the current step. For Standard, write `design.md` from what exists (contracts for the interfaces already built, blueprint for the components), get User approval as a Standard Phase 1, then continue from Standard Phase 1.5 — the code already written goes through Phase 2 onward against the new locked tests. For Regulated, write `contracts.md`, `blueprint.md`, and the rest of Regulated Phase 1 instead, get User approval, and continue from Regulated Phase 2.

Upgrade to **Regulated SDLC** if any of the Regulated triggers in the README apply: payments, health data, financial-regulator oversight, e-invoicing/tax compliance (LHDN/MyInvois), PII at scale (>10k records or any government-issued IDs), or audit-scope certification. There is no judgment call here — one trigger is enough.

---

## Key Artifacts

| File | When needed | Purpose |
|------|-------------|---------|
| `design.md` | Optional (more than 3 files touched) | Quick scope note — interfaces touched, components affected |
| `CHANGELOG.md` | If project has one | One-line release note |
