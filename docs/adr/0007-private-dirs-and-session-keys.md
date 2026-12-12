# ADR-0007: Authorization is a user-private directory plus a per-session key; attribution comes from the authenticated sender

Status: accepted
Date: 2026-10-08

## Context
R24 requires that unauthorized processes cannot register, send, query or control, and that a participant cannot choose another's sender identity. Same-UID processes are out of scope (P9, answered). `~/.local/state/dashboard` is 0755 and umask is 022 (F23, verified), so inherited modes cannot be trusted (S1.7).

## Decision
Registry and inbox directories are created 0700 and checked on every start; a wrong mode or a symlink refuses registration (S1.8, S10.9). Each session's integration writes a 0600 key beside its entry. A sender presents its own identity and key; the recipient inbox checks the key against the sender's registry entry and stamps the attribution header from that identity, never from message text (S5.8, S10.4).

## Options considered
- Peer pid binding (`LOCAL_PEERPID`, F34 assumed): needed only if same-UID enters scope.
- One shared grid secret: any participant could sign as another.
- Do nothing: R24 unmet against stray local processes.

## Consequences
Easier: no daemon issues credentials; restart needs no human action. Harder: a same-UID process can read keys (accepted, ADR-0016).
