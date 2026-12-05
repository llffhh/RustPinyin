---
description: Autonomous mode — run a tier's workflow end to end after one plan approval, stopping only on critical situations, and report every autonomous decision in 5W1H.
---
# 🤖 Autonomous Mode

Started by `/sdlc-auto`. It is a layer on top of the tier the run uses (Regulated, Standard, or Rapid), not a replacement: every phase, DoD, check, and failure path of that workflow still applies. What changes is who decides. After the User approves the plan once, the orchestrator decides everything that is not critical, and records each decision in `modify_review.md`.

## Rules

1. **Branch first.** Before Phase 1, move the session into a new git worktree on a new feature branch (`sdlc/<feature-slug>`) created from the latest main. Every phase runs there, including Phase 1 and the Reviewer's baseline commit, so the worktree the Coder's containment step asks for (Regulated Phase 3 Step 0, Standard Phase 2) is already in place and already holds the baseline. Never commit to main. Rapid: a new feature branch is enough.
2. **One approval: the plan.** The User approves the Phase 1 output once: `contracts.md` + `blueprint.md` + ADRs (Regulated), `design.md` (Standard), the quick plan (Rapid), or `fix_note.md` / `change_note.md` on a short path. That approved plan is the reference for the rest of the run: anything that conflicts with it is critical (A).
3. **Stop only on critical.** Whenever the workflow would put a decision to the User, and whenever an agent returns a problem, check the **Critical** list below. Critical → stop (see **How to stop**). Not critical → decide, act, and log it. Every approval gate a workflow names is still the User's: each one is either the plan approval (rule 2) or on the Critical list (I, O). What this mode removes is the questions between gates. Never approve anything on the User's behalf.
4. **Files only inside this project.** The orchestrator and every agent create, change, or delete files only inside the project directory and its worktrees — never global config, the home directory, other repositories, or system files. Needing to is critical (N).
5. **Report every autonomous decision in 5W1H** in `modify_review.md` at the worktree root, using `.agents/templates/modify_review.md`. The orchestrator writes it after each phase returns, from the agents' reports and `coder_feedback.md`; the Coder never touches it.

## Critical — stop and ask

| # | Situation | Examples |
|---|-----------|----------|
| A | Conflicts with the approved plan | A change to an interface signature, error taxonomy entry, invariant, component or trust boundary, or stack choice. In Regulated, any edit to `contracts.md`, `blueprint.md`, or an ADR |
| B | A dependency the blueprint does not name | A new package, service, or tool, including an E2E framework that is not pinned |
| C | An unresolved security problem | A high/critical SAST, CVE, or threat-model finding; a secret or key in code; the Coder touched a `.env*` or credential file |
| D | Weakening a check to pass it | Skipping, disabling, or loosening a test; lowering a coverage threshold; turning off a lint or SAST rule; weakening CI or branch protection |
| E | Changing the locked acceptance tests (Regulated) | Any Regulated re-baseline. Standard re-baselines are handled automatically |
| F | The requirement is unclear or contradictory | A requirement that cannot be written as a contract clause, or two requirements that conflict |
| G | Scope grows beyond the request | A fix that turns out to need new behaviour (not a fix — a full change); work the User did not ask for |
| H | A Regulated trigger appears mid-run | Payments, health data, PII at scale, a regulator — the tier must escalate |
| I | An action that cannot be undone or reaches outside | Production deploy; a destructive migration step; merging or pushing to main; publishing a package; calling an external service that costs money or has side effects |
| J | The release plan is unsafe | A failed rollback rehearsal; a migration that does not reverse cleanly |
| K | A licence problem | A dependency whose licence conflicts with the project (e.g. GPL in a proprietary product), or no licence |
| L | The environment blocks the work | A missing credential, network access, or tool — never work around a block |
| M | The rejection limit is reached | The fourth rejection to the Coder (the **Rejection limit** in the workflow file) |
| N | A file outside this project must change | Global config, the home directory, another repository, system files |
| O | A Regulated compliance gate | The Phase 2 coverage table, Phase 5.5 human peer review, the staging sign-off before production, postmortems, and stability reports. These need an attributable human decision for the audit trail; they are never decided automatically |

## Handled automatically — log each one

- Compile, lint, unit-test, and acceptance-test failures fixed by another Coder round, up to the rejection limit.
- Auditor, Tester, and Publisher findings the Coder can fix inside the approved plan.
- Implementation choices the contracts leave open, and conservative choices for an under-specified invariant (the Coder flags them in its notes).
- Adjusting `task.md` implementation items, as long as they stay inside the blueprint's components.
- Standard: re-baselining a defective acceptance or smoke test (Phase 1.5 has no approval gate).
- Routing between phases as the workflow's failure paths prescribe, unless the route itself is a critical item (a route back to Phase 1 to change the plan is A).
- Staging deploys and their re-runs in Standard. (Regulated staging sign-off is O.)

## Plan modifications

The approved plan is every file the User approved, plus `task.md` and the locked acceptance tests.

- **Critical (A):** any change to what a contract clause, interface, error entry, invariant, component, trust boundary, or stack choice means. In Regulated, every edit to `contracts.md`, `blueprint.md`, or an ADR, even a wording fix. Log it as `proposed` and stop.
- **Automatic:** a change that leaves every clause's meaning intact — a typo, a clarifying sentence (Standard and Rapid only), or a `task.md` item split or reworded inside the same component. Make it, log it, continue.

## How to stop

1. Add the entry to `modify_review.md` with status `stopped — critical <letter>`.
2. Tell the User in a few lines: what happened, which critical item it is and why, the options, and your recommendation.
3. Wait for the answer. Record it in the entry (`resolved — <decision>`), act on it, and continue autonomously.

## Finish

When the run ends — at a critical stop that ends the work, at the production stop (I), or after the PR is opened — give the User a summary of `modify_review.md`: one line per entry, and anything still open. In Regulated, `modify_review.md` is archived with the other artifacts in `.sdlc/archive/<feature-slug>/`.
