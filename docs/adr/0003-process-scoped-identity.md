# ADR-0003: Grid identity is minted per harness process from pid + birth token

Status: accepted (default for P5; Ajeesh has not overridden it)
Date: 2026-10-08

## Context
Models hold grid identities as text and cannot be updated (F27). Native ids change on Claude clear and OMP new/switch (F9, F10, verified), and a Claude mod reload re-runs `session.start` with the same session id (F12, verified). Resume in a new process can give two processes one native id (S2.6.4).

## Decision
The grid identity is derived from the harness process: pid + birth token (F28 precedent). Clear, switch and integration reload keep it; the registry shows the current native id. A new process is a new identity. Identity is never reused after the process is gone.

## Options considered
- Native-id identity (candidate C): breaks remembered addresses on clear; needs an alias table.
- Random id minted at integration start: lost on reload unless persisted.
- Do nothing (no stable identity): every clear or reload breaks collaboration.

## Consequences
Easier: S2.5, S2.6.x, S2.7, S5.10 follow from one rule. Harder: the integration must learn its harness pid. The Claude helper's parent is the hooks worker, not the harness (F43), so the source of the harness pid is an open fact. A cleared session keeps its address although its conversation history changed (P5 trade-off).
