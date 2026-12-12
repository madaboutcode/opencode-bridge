# ADR-0009: Kill closes the Herdr pane when one is known, else signals a pid checked by birth token; confirmed only on absence

Status: accepted
Date: 2026-10-08

## Context
R21 requires confirmed termination. `herdr pane close` kills the pane shell, foreground child and detached grandchildren (F40, verified), which also removes the Bash a Claude abort leaves running (F14). Outside Herdr, SIGTERM ends Claude and its tracked shell (F8). A recycled or false pid must never be signaled (S8.2, S8.3).

## Decision
The caller resolves the target entry. If it has a pane id, kill closes the pane. Otherwise it signals the pid only after the birth token matches, escalates to SIGKILL after a bound, and reports `confirmed` only when the process is observed gone; else `unconfirmed` or `failed: cannot confirm identity`. Kill of an already-gone process reports already gone.

## Options considered
- Ask the target's integration to exit: fails for an unreachable target and cannot confirm its own death.
- Signal only, even for panes: leaves detached descendants.
- Do nothing: R21 unmet.

## Consequences
Easier: descendant cleanup for every Herdr-launched session. Harder: user-opened sessions outside Herdr keep the descendant gap (ADR-0015).
