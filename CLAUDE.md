# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Development Workflow

Three SDLC tiers are available. Choose based on project context:

| Tier | Workflow file | Use when |
|------|--------------|----------|
| **Regulated** | `.agents/workflows/regulated_sdlc.md` | Finance, healthcare, government, compliance-heavy features |
| **Standard** | `.agents/workflows/standard_sdlc.md` | SaaS, e-commerce, internal tools, general web/mobile apps |
| **Rapid** | `.agents/workflows/rapid_sdlc.md` | Prototypes, MVPs, personal/side projects |

This project (RustPinyin) uses **Standard** by default. Adjust per feature if needed.

### Starting work

| The user wants | Command | Path |
|----------------|---------|------|
| Something new, or a change to what a feature should do | `/sdlc-feature <what to build>` | The full workflow for the tier |
| A correction: the code does not do what the approved contract says | `/sdlc-fix <what is wrong>` | The Fix path (Regulated Class F, Standard Fix Path); Rapid uses its normal two phases |
| Either of the above, run unattended after one plan approval | `/sdlc-auto <what to build or fix>` | The same tier and path, in **Autonomous mode** (below) |

A request made in plain words, without a command, is handled the same way: decide which of the two rows it is, tell the user the tier and path in one line, then follow the steps in `.claude/commands/sdlc-feature.md` or `.claude/commands/sdlc-fix.md`. When it is unclear whether something is a fix, treat it as a full change.

### Autonomous mode (`/sdlc-auto`)

The full rules are in `.agents/workflows/autonomous_mode.md` — read them at the start of every `/sdlc-auto` run, and again whenever you are unsure whether something is critical. In short: branch first (a new worktree and feature branch before Phase 1); the user approves the plan once; after that, stop only on a critical situation (A–O in that file: a conflict with the approved plan, a new dependency, a security problem, weakening a check, a Regulated re-baseline, an unclear requirement, scope growth, a Regulated trigger, an irreversible or outside action such as a production deploy or a merge to main, an unsafe release plan, a licence problem, a blocked environment, the fourth rejection, a file outside this project, or a Regulated compliance gate). Decide everything else yourself, change files only inside this project, and record every autonomous decision and plan change in 5W1H in `modify_review.md`. The tier's phases, checks and DoDs are unchanged.

---

### Regulated SDLC — 7 Phases (`regulated_sdlc.md`)

Phase 1 defines **WHAT** (contracts) and **WHERE** (blueprint) — not HOW. The Coder chooses HOW. This is deliberate: modern AI coders write better code when given pinned interfaces and boundaries instead of step-by-step plans.

**Change classes:** classify every change before Phase 1 (see **Change Classes** in `regulated_sdlc.md`). Class N (code, tests, dependencies, schema, infra, CI, runtime config) runs every phase below. Class D (docs-only) runs a short path: change note → edit → Auditor class check → Phase 5.5 sign-off → archive. Class F (fix — the contract already describes the correct behaviour; no contract, schema, dependency, or trust-boundary change) runs: fix note → reproducing tests locked by the Reviewer → Coder → Auditor with full regression and scope checks → Tester regression → Phases 5.5, 6 and 7. When in doubt, Class N.

| # | Persona | What happens | Exit gate |
|---|---------|--------------|-----------|
| 1 | **Architect** | Write `contracts.md` (interfaces, invariants, closed error taxonomy), `blueprint.md` (stack, components, trust boundaries, migration), and ADRs for material decisions. No code. | User explicitly approves contracts + blueprint |
| 2 | **Reviewer** | Contract completeness check (every requirement → clause; closed error taxonomy; testable invariants) + STRIDE threat model walked across every trust-boundary crossing in the blueprint. Then writes the acceptance test suite from `contracts.md`, gets user approval of its coverage table (clause ID → test → input → expected result → source), and commits it as the locked baseline. | No unmitigated high/critical risks; contracts complete; supply chain clean; acceptance suite red, coverage table approved, baseline SHA in `task.md` |
| 3 | **Coder** | Runs the locked acceptance suite (red) → implementation respecting blueprint boundaries → unit tests → lint + all tests before handoff. Never edits acceptance tests. Track in `task.md`. | All acceptance + unit tests pass; lint clean; component boundaries match blueprint; `task.md` checked off |
| 4 | **Auditor** | Acceptance lock check (`git diff` against baseline SHA), linters, SAST, bi-directional contract↔code↔test trace, blueprint compliance check. | Acceptance tests unchanged and passing; zero lint/SAST findings; every contract clause traceable to code AND test |
| 5 | **Tester** | E2E validation of the full user journey with the E2E framework pinned in the blueprint, run from the shell (it drives the browser for UI paths). | All E2E paths pass; UI matches breakpoints |
| 5.5 | **Human Peer Reviewer** | Second human (not requester, not AI) reviews the diff against contracts/blueprint. Required for compliance audit trail. | Written sign-off recorded with reviewer name + date |
| 6 | **Publisher** | CVE scan, staging deploy, **rollback rehearsal**, archive artifacts to `.sdlc/archive/<feature-slug>/`, prod deploy, observability verification, changelog update. | Clean CVE report; staging passes; rollback rehearsed end-to-end; archive populated; prod live; observability verified live |
| 7 | **Observer** | Event-driven — the monitoring stack detects, the agent judges; automation scales to the stack, with manual substitutes recorded in the blueprint's Ops capability section. Window A (0–15 min) automated (or on-call) rollback; B (15 min–24 h, one full traffic cycle) and C (24 h–7 d, slow-burn) via alerts. On alert: attribute, route rollback/hotfix, draft postmortem. At T+24 h and T+7 d: draft stability report for user approval. | Window C close-out approved; no Sev-1/2 attributable to release |

### Feedback loops (phase failures)
- Phase 1 rejected by user → stay in Phase 1
- Phase 2 finds gap, unmitigated risk, or a clause that cannot be written as an acceptance test → back to Phase 1
- Phase 3 compile/lint/test failure → stay in Phase 3; defective acceptance test → back to Phase 2 (re-baseline); unsatisfiable blueprint boundary → back to Phase 1
- Phase 4 acceptance tests changed since baseline, lint/SAST failure, or trace gap → back to Phase 3 (the Auditor writes `coder_feedback.md` at the worktree root for the Coder); defective acceptance test → back to Phase 2 (re-baseline); unimplementable contract clause or blueprint mismatch → back to Phase 1, then Phase 2 again for the changed clauses
- Phase 5 E2E failure → back to Phase 3 (or Phase 1 if fundamental design flaw)
- Phase 5.5 reviewer rejects → back to the phase named in the comment
- Phase 6 CVE or staging deploy failure → back to Phase 3; rollback rehearsal failure → back to Phase 1 (migration sequencing unsafe)
- Phase 6 observability verification failure → roll back, fix monitoring config, redeploy
- Phase 7 fatal spike (Window A) → automated rollback, hotfix in Phase 3, postmortem before re-entering Phase 6

### Standard SDLC — 4 Phases + 1.5 (`standard_sdlc.md`)

| # | Persona | What happens | Exit gate |
|---|---------|--------------|-----------|
| 1 | **Architect** | Write `design.md` — Section A contracts (with clause IDs), Section B blueprint (pinned stack, acceptance test directory, primary user journeys). Fill `task.md`. No code. | User explicitly approves `design.md` |
| 1.5 | **Reviewer** | Write acceptance tests from `design.md` (one per clause, error entry, invariant) and one smoke E2E test per primary user journey; run red; commit them with `design.md` and `task.md` as the locked baseline. | Every clause and journey has a test; red; baseline SHA in `task.md` |
| 2 | **Coder** | Runs the locked acceptance tests (red) → implementation → unit tests → lint + all tests. Never edits acceptance tests. | Acceptance + unit tests pass; lint clean; `task.md` checked off |
| 3 | **Auditor** | Acceptance lock check, boundary check, lint, focused review, lightweight contract↔code↔test trace. | Acceptance tests unchanged and passing; zero lint findings; every clause traceable |
| 4 | **Publisher** | CVE scan, migration forward/backward on staging, staging deploy, smoke E2E against staging, production, changelog. | Clean CVE report; smoke E2E passes on staging; prod live |

Feedback loops: defective acceptance or smoke test → Phase 1.5 (re-baseline); `design.md` defect → Phase 1, then Phase 1.5 again for the changed clauses; everything else → Phase 2. If a Regulated trigger appears mid-build, follow **Escalating to Regulated mid-build** in `standard_sdlc.md`.

**Fix path:** a correction where `design.md` already describes the correct behaviour (no contract, schema, dependency, or trust-boundary change) runs: fix note (user approves) → reproducing tests locked by the Reviewer → Coder → Auditor with full regression and scope checks → Publisher. See **Fix Path** in `standard_sdlc.md`. When in doubt, run the full workflow.

### Rapid SDLC — 2 Phases (`rapid_sdlc.md`)

Plan (user approves) → build, lint, at least one automated happy-path test, ship. A bug fix follows the same two phases, with a test that reproduces the bug. If an escalation trigger in `rapid_sdlc.md` appears, follow its escalation steps.

## Orchestration

Every phase runs as its own Claude subagent; the main session (the orchestrator) routes between them, enforces the gates, and talks to the user. It does not do the phases' work itself. The orchestrator runs on the model in `.claude/settings.json`; planning is Phase 1, not the orchestrator.

| Phase | Agent | Model | Role |
|-------|-------|-------|------|
| Phase 1 — Architect | `architect` | see `.claude/agents/architect.md` | Contracts, blueprint, ADRs, `task.md` |
| Phase 2 — Reviewer (Standard 1.5) | `reviewer` | see `.claude/agents/reviewer.md` | Contract completeness + STRIDE threat model + locked acceptance tests |
| Phase 3 — Coder (Standard 2) | `coder` | see `.claude/agents/coder.md` (Haiku 5.5, high effort) | Implementation against the locked acceptance tests → unit tests → lint + all tests; updates `task.md` |
| Phase 4 — Auditor (Standard 3) | `auditor` | see `.claude/agents/auditor.md` | Acceptance lock check, boundary check, lint, SAST, bi-directional traceability, blueprint compliance |
| Phase 5 — Tester | `tester` | see `.claude/agents/tester.md` | E2E + integration suites |
| Phase 5.5 — Peer Review | **Second human** | — | PR sign-off (Regulated only) |
| Phase 6 — Publisher (Standard 4) | `publisher` | see `.claude/agents/publisher.md` | CVE scan, staging, rollback rehearsal, archive, prod deploy |
| Phase 7 — Observer | `observer` | see `.claude/agents/observer.md` | Event-driven incident response + T+24 h / T+7 d close-out reports |

The model and effort are pinned per phase in `.claude/agents/<phase>.md` frontmatter. To run a phase, invoke its agent — model selection is automatic. Override an individual phase by editing that one file; the others stay pinned.

### Orchestrator rules

- **Approval gates span two invocations.** A subagent cannot pause to wait for the user. When an agent returns at a gate (design or fix note for approval, coverage table, staging sign-off, postmortem or stability report), put it to the user yourself, then re-invoke the same agent with the user's answer quoted. Never approve on the user's behalf.
- **Commit the plan before coding.** The Reviewer's baseline commit holds the plan files and the acceptance tests; the Coder's worktree is created from it, so nothing uncommitted reaches the Coder.
- **One worktree per feature.** Before the first Coder invocation, move the session into a dedicated worktree on a feature branch. The Coder, Auditor, Tester and Publisher all work there, and so do a re-baseline or a design revision once coding has started. Before every Coder invocation, commit a checkpoint and record its SHA, time, and trigger in `task.md`. The checkpoint must be the last commit before the Coder runs: after a re-baseline or design revision commit, take a new one.
- **Rejection limit.** The first three rejections to the Coder in a feature get full Coder rounds (the **Rejection limit** at the top of the workflow file). On the fourth, do not re-invoke the Coder: give the user the latest `coder_feedback.md` and Coder Notes, and let them decide — another round, re-route, or stop.
- **Invoke the Coder with a self-contained prompt.** It starts with no memory of this conversation: name the tier and phase, the feature, and the files it reads (`contracts.md` + `blueprint.md` or `design.md`, `task.md`, and `coder_feedback.md` if present).
- **Commit, push, open the PR.** The Coder never commits. After the Tester (Regulated) or Auditor (Standard) passes, commit the worktree's changes on the feature branch, push it, and open a pull request against main. CI and Phase 5.5 review run on that PR; deploy only the merged commit.
- **No production credentials in the session.** Subagents share the orchestrator's environment. Deploy credentials live in CI/CD.
- **Phase 7 drafts arrive as issues (Regulated).** `.github/workflows/sdlc-observer.yml` runs the Observer on an alert or a due close-out and posts its draft as an issue labelled `sdlc-phase7` (plus `rollback-required` when the on-call must roll back). When the user asks about one, or at the start of work on a project with open ones, put the draft to the user, then re-invoke the `observer` agent with the draft and the user's answer quoted so it writes the archive.

**Containment for the Coder (Regulated and Standard):** file edits are auto-accepted, so it is bounded in three layers: **rules** — the Boundaries section of `coder.md` (files only in the worktree, git read-only, no secrets, no undeclared dependencies or other network access, no system-wide changes); **containment** — no web tools, a dedicated worktree on its own branch, a checkpoint commit recorded in `task.md`, no credentials in the session, and branch protection on main; **detection** — the Auditor's boundary check against the checkpoint. Nothing detects damage outside the worktree; containment is the only control for it.

## Key Artifacts

| File | Tier | Owner phase | Purpose |
|------|------|-------------|---------|
| `contracts.md` | Regulated | Phase 1 | The WHAT — interface signatures, validation, output invariants, closed error taxonomy, side-effects |
| `blueprint.md` | Regulated | Phase 1 | The WHERE — stack summary, component diagram with concrete tech labels, trust boundaries, migration sequence |
| `adr/NNNN-*.md` | Regulated | Phase 1 | One per material decision (datastore, framework lock-in, etc.). Context → Decision → Consequences |
| `design.md` | Standard | Phase 1 | Combined contracts + blueprint in a single document |
| `task.md` | All | Phase 1 / Coder | Coding subtask checklist. Use `.agents/templates/task.md` as base template |
| `threat_model.md` | Regulated | Phase 2 | STRIDE output, one entry per trust-boundary crossing |
| Acceptance test directory | Regulated / Standard | Phase 2 / Phase 1.5 | Locked acceptance suite (Standard: plus `smoke/` E2E tests); baseline SHA recorded in `task.md`; read-only for the Coder |
| `fix_note.md` | Regulated (Class F) / Standard (Fix path) | Phase 1 | The defect, the clause IDs it violates, the blast radius, and why it qualifies as a fix |
| `change_note.md` | Regulated (Class D) | Phase 1 | What a docs-only change touches and why it qualifies as Class D; archived with its sign-off |
| `modify_review.md` | All (`/sdlc-auto` runs) | Orchestrator | 5W1H record of every autonomous decision, plan change and critical stop; archived in Regulated |
| `peer_review.md` | Regulated | Phase 5.5 | Reviewer name, date, written sign-off |
| `rollback_rehearsal.log` | Regulated | Phase 6 | Timestamps from staging rollback rehearsal |
| `CHANGELOG.md` | All | Phase 6 | Release notes |
| `walkthrough.md` | Regulated/Standard | Phase 6 | User-facing feature walkthrough |
