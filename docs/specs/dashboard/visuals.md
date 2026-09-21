# Agentgrid — Visuals

## Purpose

What a session card shows, the three-state attention model, the still-open
question of chrome (borders vs. color), and the project/session naming
scheme. Source: `tasks/2026-09-01-opencode-dashboard.requirements.md`,
section 4 ("Visuals"), R6-R6.8, plus its Appendix (word lists) and three
Open Questions items carried forward below as `[REVIEW: ...]`.

## Contents

- [Look and chrome](#look-and-chrome) — R6, R6.1, R6.2
- [Card content](#card-content) — R6.3
- [Attention model](#attention-model) — R6.7
- [Session and project naming](#session-and-project-naming) — R6.8
- [Appendix — R6.8 word lists](#appendix--r68-word-lists-frozen-2026-09-02)

No child spec files — this is a leaf file in the tree; see `overview.md`
for the full five-file map.

## Scope

Covered: TUI chrome and color palette (R6), whether/where borders appear
(R6.2, still open), the fixed 3-line card content (R6.3), the
running/needs-you/idle attention model including the question sub-badge
(R6.7), and the project/session naming and word-claim scheme (R6.8).

Not covered: geometry, tile sizing, and packing are `layout.md`'s domain
(R5-R5.11) — this file cross-references tile-size-dependent rules by name
but doesn't redefine them. The exact text produced for a session's current
action is `client.md`'s domain (R6.5).

## Header health group

After the need-you and running counts, the header may show an atomic pair of
health labels. Each state uses both a shape and text, so color is never the
sole signal; if the available width is insufficient, the entire pair is
omitted rather than splitting the group.

| Service | State | Shape and text |
|---|---|---|
| opencode | live | `● opencode` |
| opencode | degraded | `◐ opencode-degraded` |
| opencode | off | `○ opencode-off` |
| claude | listening | `● claude` |
| claude | off | `○ claude-off` |

## Look and chrome

- **R6** — Agentgrid is styled as a dark-themed TUI: the Tokyo Night
  color palette, set assuming a monospace terminal font (JetBrains Mono is
  the reference font used when picking colors/spacing, though agentgrid
  cannot force which font the user's terminal actually renders with).
  Projects and sessions are shown as nested, padded, rounded-corner boxes —
  not flush/flat tiles packed edge to edge. The attention model is 3 states,
  not 4 (see R6.7 below; a fourth state, `stalled`, was considered and
  dropped — no wire signal exists to detect it).

  **Superseded in part:** the original wording of this requirement also
  specified a border color per project on every card. That default is
  superseded by `layout.md` R5.11 (forward reference): a project's accent
  color is applied to one small element only (the project name/tag), never
  to a whole card or a whole project border. This number (R6) is kept and
  the border-per-project clause is void; see R5.11 for the current rule and
  R6.2 below for what (if anything) uses a border at all.

  Scenario: Given agentgrid is rendered in a terminal with 24-bit color
  support, when you look at its projects and sessions, then they render as
  padded, rounded-corner nested boxes in the Tokyo Night palette — not flat
  tiles butted against each other, and no card carries a full border in its
  own project's accent color (see R5.11).

- **R6.1** — Attention state (running / needs-you / idle, R6.7) is shown
  through color, glyph, and sort order — never through how much screen area
  a tile gets. Tile size is driven purely by content demand (`layout.md`
  R5.1/R5.2, forward reference); a `needs-you` tile is not drawn bigger than
  a `running` one just because it's more urgent.

  Scenario: Given one `running` session and one `needs-you` session with
  identical content demand, when the layout is computed, then both tiles
  are the same size; the `needs-you` tile is distinguished only by its
  color/glyph/badge and by sorting earlier (`layout.md` R5.6, forward
  reference), never by being drawn larger.

- **R6.2** — [REVIEW: OPEN — this is the live prototype axis, not decided]
  Whether cards/projects use borders at all, and if so which ones, is
  undecided. Three options are under live test in a real terminal render,
  not a mockup:

  - **(A)** Border on both the project box and each session card.
  - **(B)** No borders anywhere; grouping is shown by a color stripe plus a
    header line only.
  - **(C)** Border on the project box only; cards inside it are plain
    (unbordered).

  Whichever wins must still avoid empty container waste (no half-empty box
  around a single-session project) and must still make grouping
  unambiguous at narrow terminal widths. This spec does not pick one — do
  not read anything above as having already decided in favor of any option.
  R6.8 below explains how nickname placement depends on whichever option is
  eventually chosen.

  Scenario: Given the chrome prototype has not yet been decided, when you
  read this spec, then it names three candidate options (A/B/C) and asserts
  none of them as final; whichever the running prototype settles on gets
  written back into this line, replacing this OPEN marker, without changing
  the requirement number.

## Card content

- **R6.3** — Each session card (a card is drawn for a tile with `running`,
  `needs-you`, or `idle`-shown-as-context status; overflow/idle-summary
  chips are a separate, single-line compact form — `layout.md` R5.2/R5.6,
  forward reference — and don't get a full card) shows exactly 3 lines:

  1. **Title/handle line** — the session's nickname (R6.8 below) plus its
     wire title (the harness's own session title/description). Whether
     these sit in a border title or share a plain text line depends on
     which chrome option R6.2 above settles on; that arrangement is not
     decided yet, but the content — nickname + wire title, both present —
     is.
  2. **Status + elapsed line** — the attention state word plus how long
     it's been in that state, per R6.7 below, e.g. `needs-you · question`,
     `needs-you · 14m`, `running · 2m ago`.
  3. **Current action line** — a single, truncated line describing the
     session's most recent tool activity, e.g. `editing: foo.rs` or
     `npm test`. This line holds its last value until new activity
     replaces it. The exact rule for turning a given tool call into this
     rendered text is not a card-visual concern — it's specified in
     `client.md` R6.5 (forward reference); this file does not repeat that
     mapping.

  No 4th line (cost/tokens were considered and cut — see `overview.md` R10,
  forward reference, for the related non-goal).

  **Superseded in part:** the "exactly 3 lines" framing is superseded by
  `layout.md` R5.3 (forward reference), which defines tile-content scaling
  as a continuous regime: color-only → glyph → compact 3-4 line form →
  extended form. R6.3's numbered description of the three-line form still
  stands — it accurately describes the ladder's "compact" regime specifically
  — but not as a universal rule for every tile size. This number (R6.3) is
  kept and the "exactly 3 lines" universal claim is void; see `layout.md`
  R5.3 for the current rule.

  Scenario: Given a session named "Apollo" with wire title "fix flaky
  test", status `running` for 2 minutes, and its last tool call editing
  `src/foo.rs`, when its card renders, then line 1 shows the nickname and
  wire title, line 2 reads `running · 2m ago`, and line 3 reads
  `editing: foo.rs`; when the session's next tool call is a shell command
  instead, then line 3 updates to reflect that new action, replacing the
  old line, while lines 1 and 2 update independently per their own rules.

## Attention model

- **R6.7** — **[CONFIRMED FINAL — the three attention states themselves are
  not open; only the question-badge phrase list below is.]** Every session is
  in exactly one of three **attention** states, named for who is waiting on
  whom:

  Attention is derived in this order: an active human wait is `needs-you`;
  otherwise an open tool is `running`; otherwise an open turn is `running`;
  otherwise the latest terminal/idle facts apply. A turn ending does not close
  any open tool; each tool remains open until a terminal for its own ID.

  - **running** — at least one ordinary tool or the turn itself is still open,
    with no active human wait. The card shows its live current action line
    (R6.3 line 3). Not urgent; sorts after `needs-you`. Elapsed time is
    shown as `Nm` next to the state word/glyph (R6.3) when the turn's start
    is known from a real event (`client.md`'s `TurnBasis::EventStarted`).
    When it is not — opencode's `client.md` R4 scenario, "REST first
    discovers a running session without a captured execution-start event" —
    the elapsed time is **withheld entirely**: the card shows the glyph and
    state word alone, no duration. Landed 2026-09-19 as the fix for a real
    defect: REST-observation time (when agentgrid happened to first see the
    session, not when its turn began) was rendered as the elapsed duration,
    so every session discovered in the same connect burst showed an
    identical, coincidentally-clustered number — reading as a correlated
    freeze across unrelated sessions. A qualified `≥Nm` was considered and
    rejected: it satisfies `client.md` R4's letter ("not described as the
    actual turn start") but leaves the clustering — the actual harm — fully
    intact, since every such session still renders the same number. `age`
    is empty rather than qualified for exactly this reason.

    Scenario: Given a session's `Running` badge carries a `FirstObservedOpen`
    basis (REST discovered it already running, no captured start event), when
    agentgrid renders its card, then the card shows its glyph and state word
    with no elapsed-time number — never a duration computed from
    REST-observation time presented as if it were the turn's real age.
  - **needs-you** — agentgrid has evidence that the session is waiting on the
    user. This can occur after a turn ends or during an open human-blocking
    tool. Three visual sub-states share this one underlying status (widened
    2026-09-07 from two — the added sub-state is **permission**, below):
    - **question badge** — the ended turn's final assistant message looks
      like a question. [REVIEW: OPEN — the exact detection rule/phrase
      list is unspecified. The only settled part is that it's checked once,
      at the moment a session transitions into `needs-you`, not on every
      poll — not the literal wording, which the source material calls
      "ends in `?`, or matches a short phrase list — 'which', 'should I',
      'do you want', etc." and explicitly leaves as a placeholder, not a
      spec.] Shown with a distinct badge/color and sorted first among all
      sessions (`layout.md` R5.6, forward reference). The question badge is
      also set directly by a harness-reported fact, not only by this text
      heuristic: Claude's `Elicitation` event, and a `PreToolUse` for a
      small set of tools that hand control to the human directly
      (`AskUserQuestion`), both set it the same way `PermissionRequest`
      sets the permission badge below (`claude.md` R13/R14).
    - **permission badge** — the harness itself reported the session
      blocked on a permission prompt (a tool-call approval, or another
      approval Claude gates the same way — `claude.md` R13/R14's
      `PermissionRequest` and `Notification { notification_type:
      "permission_prompt" }`) — always a harness-reported fact for this
      badge, never inferred from message text; the question badge above can
      also be set from a harness-reported fact, but is not limited to it.
      Visually distinct from both the question
      badge and a plain `needs-you` tile — its own glyph, its own color,
      and its own word ("permission") — never blended into either. Landed
      2026-09-07 from a visual spike in a real terminal render
      (`tmp/permission-spike/show.sh`, candidate 3): the lock glyph (Nerd
      Font U+F023, `!` in plain mode) in red `#f7768e` —
      `palette::STATUS_PERMISSION` / `palette::permission_glyph` — with a
      unit test enforcing it collides with no identity hue and no
      status/accent color (dashboard/CLAUDE.md's identity-must-not-overlap-
      urgency rule). Where it sorts and how much tile weight it carries relative to
      the question badge is `layout.md` R5.2/R5.6's concern, not
      re-specified here (forward reference).
    - **needs-you `Nm`** (plain nudge) — ended turn, neither the question
      heuristic matched nor a permission prompt is pending. Shows elapsed
      time since the turn ended; the number itself carries the urgency
      ordering (longest-waiting sorts earlier), with no separate "stalled"
      tier.
  - **idle** — outside the active window `W` (`overview.md` R3.2, forward
    reference). Shown only as context inside a project that has at least
    one `running`/`needs-you` session, or collapsed into an overflow chip.

  **Superseded in part (2026-09-21):** the "exactly one of three" claim
  above predates two landed visible states that are not attention states —
  the explicit `unknown` state (R6.10), shown when a session's current turn
  cannot be established and its evidence is still inside the active window
  `W`, and `stale` (R6.9), a `running` session whose lease
  lapsed with no honest close evidence. Each renders as its own visibly
  distinct card (its own glyph and its own word, never one of the three
  attention words), so a session is in exactly one of these three attention
  states **or** in one of those two uncertainty states, never both. The three
  states above, their derivation order, and every rule below are unchanged.

  Scenario: Given a turn remains open and an ID-correlated ask-the-user tool
  starts, when agentgrid evaluates the session, then it shows `needs-you` with
  the question badge rather than `running`; when that same tool ID succeeds,
  then the wait clears, while any other open tool or the still-open turn keeps
  the session `running`.

- **R6.9** — **[RESOLVED, 2026-09-21 — reconciled against R6.7 by T20: the
  model is widened to three attention states plus two landed visible
  uncertainty states (`stale`, this requirement; `unknown`, R6.10), so R6.7's
  "exactly one of three" is superseded and the conflict this marker recorded
  no longer stands. See R6.7's supersession note.]** A `running`
  session (R6.7) whose harness stops confirming activity within its lease
  window, without ever reporting the turn's own honest end, is shown as
  **stale** rather than staying `running` or falling through to `idle`:
  a distinct badge and dimmed tile text reading "stale for `Xm`" in place of
  the usual current-action line, using the same dim, unsaturated treatment
  as inactive chrome elsewhere in the theme (R6). Stale means "may still be
  running — the harness just stopped telling us," never "confirmed
  finished"; a session that genuinely finishes is `idle`, not `stale`. Landed
  2026-09-14 without a dedicated real-terminal visual spike (dashboard/
  CLAUDE.md's own convention for a new visual state) — the dim treatment is
  a conservative placeholder, not a confirmed final visual choice the way
  R6.7's permission badge color was. Whether a session's harness can ever
  produce `stale` depends on whether that harness's own lease has a bound at
  all — a harness-specific fact stated in `client.md`/`claude.md`, not here.
  Carries R6.7's elapsed-time-withholding rule forward unchanged: a `Stale`
  badge demoted from a `FirstObservedOpen`-basis `Running` one shows "stale"
  with no `Xm` duration, for the same reason `Running` withholds it.

  Scenario: Given a session is `running` and its harness's lease window
  elapses with no confirming activity and no honest turn-end evidence, when
  agentgrid next renders that session, then it shows the stale badge with
  "stale for `Xm`" in dimmed text instead of the current-action line — not
  `running`, and not `idle`; if that session's `Running` badge carried a
  `FirstObservedOpen` basis, the stale badge instead reads "stale" with no
  duration.

## Session and project naming

- **R6.8** — Every session card's identity is a single word, drawn from a
  categorized, curated wordlist (Greek myth, detective fiction, Norse myth,
  etc. — full list in the Appendix below). Words are never combined — no
  adjective+noun pairing, one plain word per card. This reverses an earlier
  scheme; see "Reversal," below.

  **Where this state lives.** The claim state behind this scheme — which
  category each live project holds, which word each live session holds, and
  the cooldown bookkeeping — is core-owned state, not something an adapter
  or this file computes independently: see `client.md` R1.4's explicit
  exception for identity-keyed allocation state (forward reference). It has
  to live at the core because cross-project category exclusivity (the
  second guarantee below) needs visibility across every live project at
  once, which no single adapter has. This section specifies the scheme's
  observable behavior and guarantees; the exact data structures are M3's
  choice, not specified here.

  **Two-layer claim scheme.** Both layers work the same way: each entity
  deterministically prefers one slot, and if that slot is taken, resolves
  deterministically (never randomly) to another one.

  1. **Project → category.** Each currently-live project (a project with at
     least one live session) claims exactly one category, exclusively, for
     as long as it has at least one live session.
     - Each project deterministically prefers one category, derived from
       its project identity (`client.md` R1.6, forward reference: canonical
       git-repository toplevel path, or the working directory itself if
       there's no repo) — the same project identity always prefers the
       same category.
     - If the preferred category is already claimed by a different
       currently-live project, resolution moves to another unclaimed
       category by a fixed rule, never by chance.
     - Released when the project has no live sessions left.

  2. **Session → word.** Within its project's claimed category, each
     session claims exactly one word (its "seat").
     - Each session deterministically prefers one word within its
       project's category, derived from the session-identity pair defined
       in `client.md` R1.5 (forward reference) — scattered across the
       whole category list rather than always starting from the first
       word, so real usage doesn't keep landing on the same couple of
       names for every project.
     - If the preferred word is already held by a live sibling session in
       the same project, or is in cooldown (below), resolution moves
       deterministically to another word that is both free and off
       cooldown.

  **Claim order is pinned, not incidental.** When more than one project (or
  more than one session within a project) is discovered at the same time —
  most commonly at agentgrid startup, when an adapter's initial reconcile
  can report many live entities in one batch — claims are resolved in
  ascending order of when each entity was actually *created* (a project's
  position is its earliest live session's creation time; a session's
  position is its own creation time), never the order they happened to
  arrive over the wire (REST pagination order, SSE delivery order, etc.).
  Without this, the same live set of sessions could produce different names
  across two agentgrid restarts depending on transport-level arrival order —
  that's observable, restart-visible behavior, not an implementation detail,
  so it has to be pinned here rather than left to whichever order M3's
  adapter happens to deliver things in.

  **Recycling (cooldown).** When a session ends, its word is withheld from
  every *other* session for a while — enough other distinct words in that
  category must be claimed first — so a name doesn't start pointing at a
  different session moments after the session that used to hold it ends.
  The session the word belonged to is not held to this: if it becomes live
  again before any other session has claimed that word, it keeps its
  previous name directly; if another session has already claimed it by
  then, the returning session receives a new name instead, the same as any
  other session would. Both hard guarantees below hold regardless, because
  either way a session only ever takes a name nobody currently holds.

  **Guarantees — both hard, not just low-probability:**
  - No two sessions in the same live project ever show the same name.
  - No two live projects ever show the same name.

  Both guarantees hold only under two capacity/curation assumptions, and
  neither is checked at runtime:
  (a) the number of live projects never exceeds the number of curated
  categories;
  (b) no single word is duplicated across two different category files.
  Both are the responsibility of whoever curates the wordlists and category
  count, not something the running agentgrid verifies — see "Capacity edge
  case" below for what happens if either is violated.

  **Reversal of the 2026-09-01 decision.** This scheme replaces an earlier
  one, and the replacement is a reversal, not an incremental tweak. The
  2026-09-01 rule was: a deterministic adjective+noun nickname (both words
  ≤6 characters), hashed from the session identity alone, picking
  determinism over on-screen uniqueness — collisions were accepted (two
  cards could show the same name, still distinguishable by project/title/
  status/action) and render-time collision-fixing (e.g. appending hash
  characters) was explicitly forbidden. That rule is retracted as of
  2026-09-02, for two reasons:
  1. **Birthday-paradox math.** Adjective+noun gave a combinatorially large
     name space, so collisions were genuinely rare. A single word drawn
     from one category's list (10-14 words, see Appendix) is a much
     smaller space; at real session counts (`overview.md` R5.8, forward
     reference: ~8 sessions across ~4 projects), same-project collisions
     become common, not rare, at that scale.
  2. **A collision-free scheme can't be a pure function of a session's own
     id.** If two sessions prefer the same word, whichever one doesn't get
     it must show something not explained by its own id alone — it has to
     depend on arrival history (who else was live, and when). The old
     rule's other stated virtue — "pure function of session ID alone, no
     storage, no cache" — is dropped along with it; the two are the same
     tradeoff seen from two sides, and neither survives once uniqueness is
     required.

  **Coupling to R1.7 (not yet resolved there).** Both claim layers
  (project→category, session→word) must release their claim according to
  `client.md` R1.7's eventual staleness rule (forward reference) — not only
  when an explicit "this session/project is gone" message arrives.
  Otherwise a session or project that goes silently stale without a
  tombstone keeps its claim (and its seat) forever, leaking it out of the
  pool permanently. R1.7's exact threshold and treatment aren't decided
  yet; this coupling is recorded here so it's visible once R1.7 is
  designed, rather than discovered later. Whatever that design settles on,
  releasing a session for staleness must not forfeit its name: the
  same-session-returns-first rule this section already states for an
  explicit tombstone applies equally to a staleness release, or a session
  absent long enough to be judged stale reopens this exact problem the
  moment it comes back.

  [REVIEW: OPEN — capacity edge case] What happens when a capacity
  assumption above breaks — more live projects than curated categories, or
  more live sessions in one project than that category has words — is not
  specified. A numeric-suffix fallback (e.g. appending a number to a reused
  word) is noted as acceptable, since this is a genuine capacity condition
  rather than the common case the scheme is built around, but the exact
  behavior isn't decided.

  **Word lists.** 10 categories are curated and frozen as of 2026-09-02
  (full content in the Appendix below). Each category is content-managed
  separately from the others once M3 scaffolds the dashboard crate — the
  Appendix holds all ten together here only until that happens. Both the
  category list and each category's own word list are frozen once approved:
  changing either after V1 ships reshuffles who holds which seat, since both
  claim layers are sensitive to each list's order and length.

  **Placement.** Where the nickname appears on the card is a consequence of
  R6.2's chrome outcome, not an independent choice: if R6.2 settles on
  option A or C (a border exists somewhere), the nickname goes in that
  border's title; if it settles on option B (no borders), the nickname
  shares card line 1 as `nickname · title` (R6.3 above). The wire title
  itself is shown as descriptive content either way.

  Scenario: Given two projects whose identities hash to the same preferred
  category index, and project P1 is already live holding that category,
  when project P2 becomes live and computes the same preferred category,
  then P2's claim scans forward to the next unclaimed category instead, and
  P1's category is unaffected.

  Scenario: Given a category whose word list includes "Apollo", and a
  session holding "Apollo" in project P1 just ended, when a new session in
  P1 starts and its preferred-word hash also lands on "Apollo", then it
  does not receive "Apollo" — that word is in cooldown — and instead probes
  forward to the next word that is both free and off cooldown; "Apollo"
  only becomes claimable again once enough other distinct words in that
  category have since been claimed and freed.

  Scenario: Given a session holding "Apollo" ends and no other session in
  its project has claimed "Apollo" since, when that same session becomes
  live again, then it receives "Apollo" back directly, not a probed
  substitute; given instead a different session already claimed "Apollo" in
  the meantime, then the returning session receives a new name instead, the
  same as it would if it had never held "Apollo" at all.

  Scenario: Given a project currently has two live sessions with different
  harness-native ids, when both have completed their word claims, then
  they hold two different words within that project's category — never the
  same word, per the hard per-project guarantee above.

## Appendix — R6.8 word lists (frozen, 2026-09-02)

Copied verbatim from the requirements doc. 10 categories, ≤10 chars/word,
no word repeated across categories. Held here together until M3 scaffolds
the dashboard crate and manages each category's content separately, per
R6.8's word-list rule above.

- **Greek myth:** Zeus, Hera, Apollo, Athena, Hermes, Ares, Artemis, Hades, Persephone, Poseidon, Demeter, Dionysus, Hestia, Nemesis
- **Norse myth:** Odin, Thor, Loki, Freya, Baldur, Heimdall, Frigg, Tyr, Skadi, Njord
- **Detective fiction:** Holmes, Watson, Poirot, Marple, Columbo, Marlowe, Maigret, Dupin, Wimsey, Cadfael
- **Sci-fi:** Spock, Kirk, Ripley, Trinity, Picard, Sarek, Neo, Solo, Sarah, Deckard, Rorschach
- **Classical composers:** Bach, Mozart, Chopin, Handel, Vivaldi, Brahms, Liszt, Verdi, Dvorak, Sibelius
- **Chess:** Fischer, Carlsen, Karpov, Tal, Anand, Nakamura, Nepo, Ding, Judit, Botvinnik
- **Mollywood:** Ganga, Nagavalli, Dasan, Vijayan, Mannar, Velu, Pazhassi, Meenakshi, Kunjikka, Bhaskaran
- **Supervillains:** Thanos, Joker, Venom, Ultron, Magneto, Vader, Bane, Sauron, Voldemort, Cruella
- **Sidekicks:** Robin, Samwise, Ron, Pippin, Gimli, Alfred, Sancho, Tonto, Donkey, Chewie
- **Cricket legends:** Sachin, Kohli, Dhoni, Gavaskar, Kapil, Dravid, Sehwag, Ganguly, Bumrah, Ashwin

## Explicitly unknown session state

- **R6.10** — A session whose current turn cannot be established is rendered,
  while that observation's evidence is inside the active window `W`, as a
  distinct `unknown`/degraded session card, with a `?` glyph, dim
  styling, the word `unknown`, and a short `current turn unavailable` detail
  line. It remains tiled and visible; it is not rendered as `running`,
  `stale`, `needs-you`, or ordinary `idle`, and it is never hidden in the
  `+N idle` summary. The card may retain the last known action and text as
  detail, but those details do not change the marker's meaning. The marker
  clears as soon as newer harness evidence establishes the current turn state.
  It is a per-session state, separate from the global `opencode-degraded`
  health label.

  **Bounded by `W` (2026-09-22, T21).** This marker is a *window-bounded*
  uncertainty state, not an unbounded one: at and outside `W` a session whose
  current turn cannot be established is ordinary `idle` — out of the tiles and
  counted with the idle sessions — and never `unknown`. That is the approved
  interpretation of the delivery profile's "No false state" bar for stale
  OpenCode observations (the profile carries the amendment, its accepted
  false-negative risk and its reversal trigger; the run's `decisions.md` records
  the approval). Inside `W` the marker behaves exactly as described above, so a
  just-submitted prompt or a transient observation failure does not disappear
  while truth is being established.

  Scenario: Given a session whose turn was attested open only by a REST
  observation and whose message probe then failed a moment ago, when agentgrid
  renders it, then it shows a dim, tiled, visible card with a `?` glyph, the
  word `unknown`, and a `current turn unavailable` line — not `running`, not
  `stale`, not `needs-you`, and not ordinary `idle`; given the same session
  with no newer evidence once `W` has passed, then it is ordinary `idle` and
  out of the active display, with no `unknown` card anywhere.
