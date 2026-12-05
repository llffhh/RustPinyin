---
description: Start a new feature or change through this project's SDLC workflow
argument-hint: [regulated|standard|rapid] <what to build>
---

Start this work through the project's SDLC workflow:

$ARGUMENTS

1. **Nothing described above?** Ask the user what to build, and stop.
2. **Pick the tier.** If the request starts with a tier name (regulated, standard, rapid), use it. Otherwise use the default tier in `CLAUDE.md`, then check the request against the escalation triggers in `.agents/workflows/rapid_sdlc.md` ("When to escalate out of Rapid"): if a Standard or Regulated trigger applies, move up to that tier. Never move below the default tier unless the user said so.
3. **Regulated only — classify the change** using **Change Classes** in `.agents/workflows/regulated_sdlc.md`: Class N (full pipeline), Class D (docs-only), or Class F (fix). When in doubt, Class N.
4. **If this is a correction to existing behaviour** rather than something new, check whether it qualifies for the Fix path (Class F in Regulated, **Fix Path** in `.agents/workflows/standard_sdlc.md`). If it does, follow that path instead.
5. **Tell the user in one line** which tier and path you are using and why, before doing anything else.
6. **Start the first step.** Regulated and Standard: invoke the `architect` agent with a self-contained prompt — the tier, the path, the user's request word for word, and the workflow doc to follow. Rapid: write the quick plan yourself, as `.agents/workflows/rapid_sdlc.md` describes.
7. **Run the rest of the workflow** phase by phase, following the **Orchestrator rules** in `CLAUDE.md`: put every approval gate to the user, and never approve on their behalf.
