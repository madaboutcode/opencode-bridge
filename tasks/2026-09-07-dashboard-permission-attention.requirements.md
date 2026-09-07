# Dashboard permission-request attention — Requirements

Source: Ajeesh, 2026-09-07 (session where a Claude Code "Access external
directory" permission prompt was mistaken for a request to edit
`~/.claude/settings.json` — that edit was reverted; this file is the
correction: the dashboard should have surfaced the situation instead).
Status: RAW — not yet interrogated (no grill-me pass), not designed, not
scoped into tasks. Capturing the ask before starting work, per this
project's own convention.

## Why

A Claude Code session sitting at a permission prompt (e.g. "Permission
required — Access external directory ~/projects/tkmce/student-activitty-app-rig",
Allow once / Always allow / Reject) is blocked on a human decision. Ajeesh
wants agentgrid to show that session as needing him — "needs you" — with a
clearly distinguishing icon/visual, not blend into a normal `Running`
tile. Quote: "I wanted the dashboard to handle this — show 'needs you' when
permission ask in place — with a good icon/tool stuff calling attention."

## What's already known (from this session's adjacent work — not yet verified against this specific case)

- The Claude hook adapter (`docs/specs/dashboard/CLAUDE.md` R13/R14) already
  allowlists `PermissionRequest`/`PermissionDenied` hook events and maps
  `PermissionRequest` to a needs-you state with the question flag
  (`crates/dashboard/src/claude/hook.rs`). **Unverified**: whether Claude
  Code's hook system fires a `PermissionRequest` event for this specific
  kind of prompt — an external-directory working-directory-boundary check —
  or only for tool-call approval prompts (Bash, Edit, etc.). These may be
  different subsystems inside Claude Code; this needs to be checked
  directly (a live hook capture, the way the opencode `question`-tool
  finding earlier this session was confirmed against the real server, not
  assumed from the spec text).
- Claude monitoring is opt-in (R11): agentgrid only sees a Claude session
  at all if hooks are configured for it. Whatever fix this task lands on
  needs that precondition understood — does the session in the screenshot
  even have hooks configured, and does this feature only ever work when
  they are?
- The opencode adapter had a structurally similar bug fixed earlier this
  session (`docs/specs/dashboard/client.md` R4.1): a session blocked on
  opencode's `question` tool read as `Running` because wire timing alone
  drove attention state. Same shape of problem — "a session is sitting on
  a human decision, but the plumbing that computes attention state doesn't
  know that" — worth reading as prior art, not proof this task is the same
  fix.

## Scope questions to resolve before design (not answered here)

- Which harness(es) does this need to cover — Claude only, since that's
  what the screenshot showed, or does opencode also surface directory/tool
  permission prompts that should get the same treatment?
- "A good icon/tool stuff calling attention" — is a distinct icon for
  *permission-pending* wanted, separate from the existing needs-you
  question-badge, or does the existing needs-you treatment already count
  as "good enough" and the actual gap is purely that it doesn't fire at
  all for this prompt type? These are different-sized pieces of work.
- What should the tile show about *what* permission is being asked for
  (e.g. the directory/tool name), if anything — same design question R14
  already answers for other bounded fields, but not decided for this case.

## Not done in this session

No code changed for this feature. No investigation beyond what's listed
above. Next step is likely a live-capture spike (same method as the
`question`-tool investigation) before any design or implementation starts.
