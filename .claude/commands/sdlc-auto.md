---
description: Run a feature or fix through this project's SDLC autonomously — one plan approval, then stop only on critical situations
argument-hint: [regulated|standard|rapid] <what to build or fix>
---

Run this work through the project's SDLC in **autonomous mode**:

$ARGUMENTS

1. **Nothing described above?** Ask the user what to build or fix, and stop.
2. **Read `.agents/workflows/autonomous_mode.md` in full.** Its rules apply on top of the tier's workflow for the whole run. Re-read it whenever you are unsure whether something is critical.
3. **Pick the tier and the path** exactly as `.claude/commands/sdlc-feature.md` steps 2–4 describe, using `.claude/commands/sdlc-fix.md` step 3 to decide whether a correction qualifies as a fix. When in doubt, run it as a full change.
4. **Tell the user in one line** the tier, the path, and that this run is autonomous.
5. **Branch first** (rule 1): create the feature worktree and branch, then create `modify_review.md` at its root from `.agents/templates/modify_review.md`.
6. **Phase 1, then the one approval** (rule 2): invoke the `architect` agent as `/sdlc-feature` or `/sdlc-fix` would (Rapid: write the quick plan yourself), put the plan to the user, and record the approval in the header of `modify_review.md`.
7. **Run the rest of the workflow** phase by phase under the **Orchestrator rules** in `CLAUDE.md` and the rules in `autonomous_mode.md`: decide and log everything that is not critical; stop on everything that is.
8. **Finish** with the summary of `modify_review.md` that `autonomous_mode.md` describes.
