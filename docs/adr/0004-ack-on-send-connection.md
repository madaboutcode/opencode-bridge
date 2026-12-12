# ADR-0004: The send outcome returns on the send's own connection, after the recipient integration has taken the message

Status: accepted (lead's decision 2026-10-08; open to Ajeesh's override)
Date: 2026-10-08

## Context
R12 requires success only on the receiving integration's receipt, with its latest activity observation; R14 forbids claiming non-receipt. In the reload probe the helper answered 200 when it wrote to stdout; two of those messages never reached the mod (F12, verified). The Claude mod acks over `$.http.fetch` in 2–10 ms while busy (F29). `$.prompt.submit` resolves at turn start (F48).

## Decision
The sender's request stays open until the recipient's mod or extension has handed the message to the harness input (Claude: `$.prompt.submit` called, not awaited; OMP: `sendMessage` returned) and returned its ack with the latest observation. The inbox then answers `confirmed`. Refusal answers `failed` with a reason. Connection loss after the message was written, or the deadline, gives `unconfirmed`; a late ack changes nothing. The delivered message carries the authenticated sender identity and address so the recipient can reply (R11).

## Options considered
- Async ack as a separate message to the sender's inbox: a sender with no inbox (dashboard, CLI) could not send; needs correlation ids and a deadline table; the ack is lost while the sender's inbox is reloading.
- Ack when the inbox process receives the message: false `confirmed` across a Claude reload (F12).
- Do nothing (fire and forget): violates R12.

## Consequences
Easier: no correlation state; senders need no inbox. Harder: the inbox holds one open request per message in flight (bounded, ADR-0001); the deadline must exceed the Claude path's normal latency (S4.12).
