# modify_review.md — [Feature Name]

> **Autonomous-mode log** (`.agents/workflows/autonomous_mode.md`). One entry per autonomous decision, plan modification, or critical stop.
> **Append-only:** never edit or delete an earlier entry, except to add the User's decision to a stopped one. Written by the orchestrator, never by the Coder.
> **Tier:** Regulated | Standard | Rapid  <!-- keep one -->
> **Branch:** `sdlc/<feature-slug>`
> **Approved plan:** [files] — approved by [user] on YYYY-MM-DD (commit `<sha>`)

---

## MR-01 — [one-line title]

- **Type:** plan modification | autonomous fix | routing | critical stop
- **Status:** done | proposed | stopped — critical [A–O] | resolved — [User's decision]
- **Who:** [agent / phase that found it] → [agent / phase that made the change]
- **What:** [what changed — before → after]
- **When:** YYYY-MM-DD HH:MM UTC — commit or checkpoint `<sha>`
- **Where:** [files; clause IDs such as C-01, E-02, INV-01; components]
- **Why:** [the trigger — failing test, lint/SAST rule, Auditor finding, `coder_feedback.md` item] — and why it is not critical (or which critical item it is)
- **How:** [how it was changed, and how it was verified — the checks run and their result]
