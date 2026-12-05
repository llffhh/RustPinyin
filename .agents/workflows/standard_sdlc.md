---
description: Standard SDLC Workflow for SaaS, e-commerce, and internal tools. Balanced speed and quality with 4 phases plus a light acceptance-test lock.
---
# ⚙️ Standard SDLC Pipeline

Use this workflow when none of the **Regulated triggers** in the README apply (no payments, no health data, no financial/tax-authority compliance, no PII at scale, no audit-scope certification) and the project ships to real users with persistent data. Common cases: SaaS dashboards, internal tools, content sites, B2B integrations under the PII threshold. Follow phases sequentially. Do not proceed until the Definition of Done (DoD) is verified.

> **Rejection limit:** the first three rejections to the Coder (Phase 2) in a feature are fixed by full Coder rounds; the fourth is not. Rejections are counted across the Auditor and the Publisher. Each Coder checkpoint in `task.md` records what triggered it; the count is the number of `rejected by` lines. On the fourth rejection the orchestrator does not re-invoke the Coder: it gives the User the latest `coder_feedback.md` and the Coder Notes, and the User decides — one more round, re-route to Phase 1 (design) or Phase 1.5 (a test), or stop the feature. Record the decision on the next checkpoint line. Each further round needs the User's decision again.

> **If in doubt, escalate.** It is cheaper to run Regulated on a Standard-class project once than to discover mid-build that you needed a threat model and an audit trail.

> **E-commerce note:** A storefront that *displays* products is Standard. A storefront that *processes payments* — even via a hosted Stripe redirect — is Regulated, because PCI-DSS scope is determined by the data your domain touches, not by who runs the card processor.

---

## 🏗️ Phase 1: The Architect (Contracts & Blueprint — Combined)
**Action:** Define *what* the system must do and *where* its boundaries lie. Do not prescribe step-by-step *how* it will be implemented and do not write code.

- **Output:** `design.md` — a single combined document with two sections (Standard tier merges what Regulated splits into `contracts.md` + `blueprint.md` to keep overhead proportional):
  - **Section A — Contracts:** interface signatures (functions, endpoints, message handlers) with typed inputs/outputs; input validation rules; output invariants; closed error taxonomy; side-effect/idempotency notes. Every clause, error entry, and invariant carries a stable ID (`C-01`, `E-01`, `INV-01`) — the Phase 1.5 acceptance tests and the Phase 3 trace reference them.
  - **Section B — Blueprint:** stack summary table (language, runtime, framework, test framework, E2E framework if the change has a user journey, datastore, auth, deploy target, and the **acceptance test directory** — default `tests/acceptance/` — versions pinned); component sketch with concrete tech labels; trust boundaries (where input becomes trusted, where authz is enforced); persistence map and migration sequence if schema changes; the **primary user journeys** the change affects (one line each — these become smoke E2E tests).
- **`task.md`:** fill from `.agents/templates/task.md` — implementation items named per component, not per file or function. The Acceptance Baseline section is filled in Phase 1.5.
- **What is explicitly NOT in Phase 1:** file-by-file change lists, function-by-function pseudocode, ordered task sequences. Modern AI coders produce better code when given the WHAT and WHERE and allowed to choose the HOW.
- **DoD:** `design.md` created; every requirement maps to a contract clause; every clause, error entry, and invariant has an ID; stack pinned in the blueprint, including the acceptance test directory; primary user journeys listed; `task.md` filled; User explicitly approves.
- **Failure Path:** If User rejects ➔ Remain in Phase 1 for revisions.

> **Plan Review (Security & Logic Lite):** While drafting `design.md`, flag two categories of issue:
> 1. **Security signals** — user input crossing trust boundaries, auth-gated routes, sensitive data exposure. No separate security phase in Standard — resolve these during coding.
> 2. **Logical completeness signals** — requirements that are contradictory, ambiguous, or have obvious missing edge cases (open error taxonomy, undefined concurrency, no-retry semantics). Resolve these before Phase 1.5 begins. A quick check here prevents the Auditor from validating code that implements a flawed contract.
>
> **Migration check:** If the change touches schema or persistent data, the blueprint section must specify: additive migration vs destructive, backfill approach, and how to roll back. Use expand-contract for any column rename or type change.

> **Decision records:** Standard tier does not require formal ADRs. If a stack choice is genuinely contentious, capture a one-paragraph "Decision" note inline in `design.md`. Anything bigger usually means the project belongs in Regulated.

---

## 🔒 Phase 1.5: Acceptance Tests (Reviewer — Lite Lock)
**Action:** Write the acceptance tests from `design.md` and lock them before any code exists. The Reviewer writes them, not the Coder, so the party that implements the code cannot also define — or later loosen — the tests that judge it. This is the one Regulated control Standard keeps in full; the rest of Regulated Phase 2 (STRIDE, supply chain check, coverage-table approval) is not required.
- **Acceptance tests:** in the acceptance test directory named in `design.md`, using the pinned test framework, against the interface signatures in Section A — one test per contract clause, one per error-taxonomy entry, one property-test per output invariant. Each test names the clause ID it covers.
- **Smoke E2E:** one test per primary user journey listed in `design.md`, in `<acceptance-dir>/smoke/`, using the pinned E2E framework. Each runs the happy path end to end against a deployed environment whose URL comes from an environment variable. Skip only if the change has no user journey (a library, a batch job). Smoke tests are locked with the rest of the directory, but they only run in Phase 4 — wherever this workflow says "run the acceptance tests" before Phase 4, it means the directory excluding `smoke/`.
- **Run red:** run the acceptance tests and confirm every one fails — no implementation exists yet.
- **Lock:** commit `design.md`, `task.md`, and the acceptance test directory together (`test(acceptance): baseline for <feature>`) and record the commit SHA and directory in the **Acceptance Baseline** section of `task.md`. From this commit on, the acceptance tests are read-only for every phase except this one.
- **Report:** list each test with its clause ID or journey in the phase summary, so the User can object. Approval is not a gate in Standard.
- **DoD:** every clause ID and every primary user journey has a test; the acceptance tests run red; baseline committed and its SHA recorded in `task.md`.
- **Failure Path:** If a clause cannot be written as a test ➔ Reject to Phase 1 — the clause is untestable or ambiguous.
- **Re-baselining:** When a later phase reports a defective acceptance test, only this phase fixes it: correct the test, commit a new baseline, and add the new SHA to `task.md` below the previous one (never delete earlier SHAs). Once coding has started, this happens in the feature worktree, and the baseline commit holds only the acceptance test directory and the changed plan files — the Coder's uncommitted work stays out of it. The commit moves HEAD, so the orchestrator takes a new Coder checkpoint before re-invoking the Coder.

---

## 💻 Phase 2: The Coder (Implementation Against Locked Acceptance Tests)
**Action:** Execute the approved `design.md` until the locked acceptance tests pass, respecting the blueprint's component and trust boundaries. Track progress in `task.md`.
- **Containment (orchestrator, before every Coder invocation):** the Coder is the `coder` subagent (`.claude/agents/coder.md` — Claude Haiku 5.5, high effort), with file edits auto-accepted. Before the first invocation, move the session into a dedicated git worktree on its own branch, created from the Phase 1.5 baseline commit; the Auditor and Publisher run there too, and `coder_feedback.md` is written at its root. Before each invocation, commit a checkpoint and record its SHA, time, and trigger (`initial`, `rejected by <phase>`, `re-baseline`, `Phase 1 revision`) in the **Coder Checkpoints** section of `task.md`. The checkpoint is the last commit before the Coder runs: any commit after it (a re-baseline, a `design.md` revision) moves HEAD and fails the Auditor's boundary check, so take a new checkpoint after it. Before a `rejected by` checkpoint, apply the **Rejection limit** at the top of this file. Keep cloud, deploy, and production credentials out of the session — the Coder shares its environment. Keep branch protection on main. The Coder's own rules are in the Boundaries section of `coder.md`.
- **Confirm red:** run the acceptance tests before writing any code and record the result in `task.md`. Do not create, modify, or delete anything in the acceptance test directory. If a test looks wrong or contradicts `design.md`, stop and report it — it is a Phase 1.5 defect.
- **Implement and unit-test:** write the code, then unit tests for every function introduced or modified (outside the acceptance test directory).
- **Self-check before handoff:** run the linter and fix every finding; run the unit tests and the acceptance tests (not the smoke E2E — they run against staging in Phase 4).
- **DoD:** Code compiles locally; all acceptance tests pass with the acceptance test directory unchanged since the baseline SHA; all unit tests pass; linter passes; `task.md` fully checked off; inline security flags from Phase 1 addressed.
- **Failure Path:** If compile, lint, or tests fail ➔ Remain in Phase 2. If an acceptance test is defective ➔ Reject to Phase 1.5 for re-baselining. If a contract clause cannot be implemented without violating a blueprint boundary ➔ Reject back to Phase 1 to revise `design.md`.

---

## 🔬 Phase 3: The Auditor (Lint, Review & Requirements Traceability)
**Action:** Run linter and perform a focused code review. Check for logic errors, unhandled edge cases, and obvious performance issues. Additionally, perform a lightweight bi-directional trace against `design.md`.
- **Acceptance Lock Check (first):** Using the latest baseline SHA and directory in `task.md`, both `git diff --stat <baseline-SHA> -- <acceptance-dir>` and `git status --porcelain -- <acceptance-dir>` must print nothing. Any output → reject to Phase 2 regardless of test results. Then run the acceptance tests; every one must pass.
- **Boundary Check:** Against the latest checkpoint SHA in `task.md`: HEAD unchanged, no stash, no reflog entries after the checkpoint; no deletion of pre-existing files (other than `coder_feedback.md`) that `coder_feedback.md` or `task.md` did not name; no `.env*` or credential file touched; every new dependency named in `design.md`. Any violation → reject to Phase 2.
- **Forward Trace (Contract → Code → Test):** Confirm every contract clause and error-taxonomy entry in `design.md` has corresponding code AND an acceptance test referencing its ID. Flag any clause with no implementation or no test.
- **Backward Trace (Code → Contract):** Confirm every public interface and error path in code maps back to a contract clause. Flag undocumented behaviour.
- **Blueprint Compliance:** Confirm component and trust boundaries in code match `design.md`'s blueprint section.
- **DoD:** Acceptance directory unchanged since baseline and the acceptance tests pass; Boundary check clean; Zero lint errors/warnings; No obvious security anti-patterns (unescaped inputs, hardcoded secrets, open CORS); Code follows project conventions; All `design.md` clauses traceable to both code and tests; Blueprint boundaries respected.
- **Failure Path:** If the acceptance directory changed, lint fails, or review issues are found ➔ Reject back to Phase 2. If trace gaps found ➔ Reject back to Phase 2 to add missing code. If an acceptance test contradicts `design.md` ➔ Reject to Phase 1.5 for re-baselining. If a gap reveals a `design.md` defect ➔ Reject back to Phase 1 to correct it; then Phase 1.5 runs again for the changed clauses (tests and a new baseline) before the Coder is re-invoked.

---

## 🚀 Phase 4: The Publisher (Release & Docs)
**Before release (orchestrator):** once Phase 3 passes, commit the worktree's changes on the feature branch (`feat: <feature>`), push it, and open a pull request against main. Merge after CI's required checks pass and the User approves the merge.

**Action:** Run dependency audit, deploy the merged commit on main, and update documentation.
- **Security:** Run `npm audit` (or equivalent). Fix any high/critical CVEs before proceeding.
- **Migration:** If the release includes a schema change, run it on staging first per the migration sequence in `design.md`'s blueprint section. Verify the application works against the migrated schema. Confirm the rollback path actually reverses cleanly before promoting to production.
- **Release:** Deploy to staging → run the smoke E2E tests (`<acceptance-dir>/smoke/`) against staging → deploy to production.
- **Documentation:** Update `CHANGELOG.md`. Update relevant docs if user-facing behavior changed.
- **DoD:** PR merged with CI green; Clean or accepted CVE report; Staging verified and every smoke E2E test passing against it; Migration tested both forward and backward on staging (if applicable); Production deployed; Changelog updated.
- **Failure Path:** If CVE scan has critical findings ➔ Back to Phase 2 to swap dependency. If staging, migration, or a smoke E2E test fails ➔ Back to Phase 2 (or Phase 1.5 if the smoke test itself is wrong). If rollback does not reverse cleanly ➔ Back to Phase 1 to redesign the migration.

---

## 🩹 Fix Path (corrections to existing behaviour)

Use this short path when the code does not do what an approved `design.md` already says. A fix qualifies only if all of these hold: an existing clause, error entry, or invariant (named by ID) already describes the correct behaviour; Section A does not change; no schema or data migration; no new dependency; no change to trust boundaries. Behaviour that no clause covers is a design gap, not a fix — run the full workflow from Phase 1. **When in doubt, run the full workflow.**

1. **Fix note (Architect):** write `fix_note.md` — the defect, how to reproduce it, the clause IDs it violates, the components and callers the fix may touch (the blast radius), and why it qualifies. Fill `task.md` from the template with the fix items. `design.md` is not edited. User approves.
2. **Reproducing tests (Reviewer):** in the acceptance test directory, write at least one test per violated clause that fails because of the defect, each naming its clause ID. Run the acceptance tests: the new tests fail and every existing test still passes. Commit the tests with `fix_note.md` and `task.md` as a new baseline (`test(acceptance): reproduce <defect>`) and record its SHA in `task.md`.
3. **Fix (Coder):** Phase 2 as written, against the new baseline.
4. **Audit (Auditor):** Phase 3 as written, with the trace limited to the clauses named in `fix_note.md`, plus two checks. **Regression** — the entire acceptance test directory (excluding `smoke/`) and every unit test in the repository pass, not only the new tests. **Scope** — the diff stays within the components named in `fix_note.md` and changes no public interface or error path. A scope or qualification failure → run the full workflow from Phase 1.
5. **Release (Publisher):** Phase 4 as written, including the pull request and the smoke E2E tests against staging.

---

## ⬆️ Escalating to Regulated mid-build

If a Regulated trigger (README) appears partway through a feature — it turns out to take payments, store health data, or cross the PII threshold — stop at the end of the current step and switch tiers. Do not finish in Standard.

1. Split `design.md` into `contracts.md` (Section A) and `blueprint.md` (Section B), then add what Regulated Phase 1 requires and Standard lacks: ADRs, Domain rules where applicable, and the Observability section. The User approves the result as a Regulated Phase 1.
2. Run Regulated Phase 2 in full. Existing Phase 1.5 tests may be kept, but the Reviewer checks them against the full Phase 2 coverage rules, adds what is missing, and the User approves the coverage table before a new baseline is committed.
3. Code already written stays on the branch, but counts as unreviewed: it re-enters at Regulated Phase 3 against the new baseline and goes through every later phase.

---

## Key Artifacts

| File | Phase | Purpose |
|------|-------|---------|
| `design.md` | Phase 1 | Combined contracts (the WHAT) + blueprint (the WHERE) — the traceability source for Phase 3 Auditor |
| `task.md` | Phase 1 / 1.5 / 2 | Coding subtask checklist; Acceptance Baseline and Coder Checkpoints |
| Acceptance test directory | Phase 1.5 | Locked acceptance tests and smoke E2E; baseline SHA in `task.md`; read-only for the Coder |
| `fix_note.md` | Fix path | The defect, the clause IDs it violates, the blast radius, and why it qualifies as a fix |
| `CHANGELOG.md` | Phase 4 | Release notes |
