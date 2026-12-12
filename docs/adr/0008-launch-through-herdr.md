# ADR-0008: Launch opens a visible Herdr pane with a controlled environment and a correlation token

Status: accepted (P4, Ajeesh)
Date: 2026-10-08

## Context
Launched sessions must be visible and answerable by Ajeesh (P4), outlive the caller (S9.6), and not inherit the caller's tokens (S9.8). A Herdr pane outlives its launcher (F40, verified); a mod-spawned child dies with the caller (F30). Herdr tabs take `CLAUDE_CONFIG_DIR` from the Herdr server (F39, assumed; S9.14).

## Decision
Launch runs `herdr pane split`/`tab create` with an explicit cwd and a controlled env carrying a launch-correlation token, starts the harness with the brief as its initial prompt, and returns the identity only after a registry entry with that token appears (bounded wait; timeout reports pane and state). The entry records the pane id. Herdr missing → `failed`, no headless fallback (S9.12).

## Options considered
- Headless child with launcher-held stdin: invisible to Ajeesh; dies with launcher.
- Spawn from the caller's mod: dies on caller reload (F30).
- Do nothing: R8 unmet.

## Consequences
Easier: interrupt and kill have one path for launched and user-opened sessions; pane close is a strong kill (ADR-0009). Harder: launch depends on Herdr; a global launch bound can only be counted from live entries (approximate).
