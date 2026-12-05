---
description: Correct existing behaviour through this project's SDLC Fix path
argument-hint: <what is wrong, and how to reproduce it>
---

Correct this through the project's SDLC Fix path:

$ARGUMENTS

1. **Nothing described above?** Ask the user what is wrong and how to reproduce it, and stop.
2. **Pick the tier.** Use a tier the request names; otherwise the default tier in `CLAUDE.md`.
   - **Rapid** has no separate Fix path: follow the bug-fix line in `.agents/workflows/rapid_sdlc.md` (a test that reproduces the bug, then the fix) and skip the steps below.
3. **Check that it qualifies.** Read the rules — Class F under **Change Classes** in `.agents/workflows/regulated_sdlc.md`, or **Fix Path** in `.agents/workflows/standard_sdlc.md`. A fix makes the code do what the approved contract already says. If the request changes what the feature should do, needs a schema or data change, or needs a new dependency, tell the user it is not a fix and run it as a full change (the steps in `/sdlc-feature`). When in doubt, run it as a full change.
4. **Tell the user in one line** which tier you are using and why the change qualifies as a fix, before doing anything else.
5. **Start step 1 of the Fix path.** Invoke the `architect` agent with a self-contained prompt — the tier, "Fix path", the user's description word for word, and the workflow doc to follow — to write `fix_note.md`. If the Architect reports that it does not qualify, tell the user and switch to a full change.
6. **Run the remaining steps** of the Fix path in order, following the **Orchestrator rules** in `CLAUDE.md`: put every approval gate to the user, and never approve on their behalf. If the Auditor reports that the change is not a fix, stop and restart it as a full change.
