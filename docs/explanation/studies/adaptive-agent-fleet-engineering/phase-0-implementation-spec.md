---
title: Phase 0 implementation specification — adaptive agent fleet engineering
description: The first implementation milestone — recount reads everything pact 0.18 already records, transcript usage is characterized, and the semantics of identity, closure and verification are fixed. Task breakdown, tests, compatibility and acceptance criteria.
audience: contributors
---

# Phase 0 implementation specification

The handoff from [the study](../adaptive-agent-fleet-engineering.md) to
implementation. A coding agent should be able to work from this page alone;
the reasoning behind each decision is in
[architecture-decisions.md](architecture-decisions.md) and is only summarized
here.

Nothing on this page is implemented. Baseline, re-inspected for this
specification: pact `0.18.0` plus one documentation commit (`1a35e2f`),
recount `0.3.0` (`8b0dca1`).

## 1. Scope

**Do not optimize the fleet before the system can explain what the fleet is
already doing.** Phase 0 therefore changes no coordination behaviour.

In scope:

1. recount reads, **and uses**, every fact pact 0.18 writes.
2. A fixture produced by the real pact 0.18 binary, and compatibility tests
   against older ledgers.
3. The transcript usage fields, characterized in writing with a fixture.
4. Four semantic definitions later phases build on: event identity, run and
   attempt, task closure, verification.
5. Corrections to documentation that was wrong.
6. One small evidence contract: every figure in `friction --json` says how it
   was obtained, over what population, and what it cannot tell.

The scope is nine tasks, R1–R9, and stays nine. The hardening pass of
2026-12-10 added requirements to those tasks and added none.

**Phase 0 changes no pact runtime code.** Every code task is in recount. The
only pact changes are documentation, and they were made with this
specification (see [section 5](#5-documentation-already-corrected)).

## 2. Decisions and rationale

Each is recorded in full in [architecture-decisions.md](architecture-decisions.md).

| | Decision | In one line |
|---|---|---|
| A | Task closure | pact writes **no** `closed` event. A bead is closed where the tracker says so; recount reads `.beads/interactions.jsonl` when it exists and labels every other source an estimate |
| B | `pact plan next` | Read-only, deterministic ranking of beads that are already ready. Phase 3; nothing to build now |
| C | Verification | **No** `pact verify` command. The `merged` row is the verification record; Phase 2 adds provenance fields to it |
| D | Event identity | A content-derived 64-bit id stamped at append, stored in the row, never recomputed. Defined now, implemented in Phase 2. Until then, and for every older row, the line number is the reference |
| E | Git history | An optional evidence source for recount, Phase 1. Never required for a basic report |
| — | Plan snapshot | Stays as it is: edges, waves, gates, additions. No file lists |

### Five facts that must not be conflated

| Fact | Recorded by | Where | Status |
|---|---|---|---|
| The agent stopped working | — | Inferred from its last row | No record today; `left` row proposed for Phase 2 |
| The agent handed findings on | `pact handoff` | `.pact/messages.jsonl`, `kind: "handoff"`, `handoff_from` | Exists |
| The task was closed | `bd close` | `.beads/interactions.jsonl`, a `status → closed` field change | Exists, outside pact |
| A command passed at integration | `pact merge --verify` | `merged` row: `verdict`, `verify_secs` | Exists |
| The work was integrated | `pact merge` | `merged` row: `merged`, `merge_commits` | Exists |

`pact handoff` is not a close: it is optional, it sends nothing for a bead
without dependents, and an agent can run it before, after or without `bd
close` (`src/cli/commands/handoff.rs`). recount 0.3.0 treats the first handoff
as the close and its module comment says pact writes it "when the bead is
closed in bd" (`recount/src/friction/plan.rs`). That is the conflation task R6
removes.

### Evidence contract

The governing rule: every number is explainable, every inference is labelled,
every unknown stays visible. It is specified once, here, and it is small on
purpose — a shape for recount's own JSON, not a telemetry schema and not a
protocol shared with pact.

A **figure** is any number a reader could act on: a run total, a rate, a
per-bead interval. Each is an object:

```json
{
  "value": 1840,
  "unit": "seconds",
  "kind": "derived",
  "sources": ["merged-row", "bead-closed"],
  "coverage": {
    "observed": 7,
    "eligible": 9,
    "population": "beads in the plan snapshot with a landed merged row"
  },
  "limitations": ["2 beads have no tracker close and are excluded"]
}
```

| Field | Rule |
|---|---|
| `value` | A number, or `null` when unknown. **Never zero for unknown** |
| `unit` | `seconds`, `count`, `ratio`. Nothing else in Phase 0 |
| `kind` | `observed` — the value is stated by a source (a verdict, `verify_secs`). `derived` — calculated from observed facts only (a hold's length from its two rows). `estimated` — at least one input is inferred. `proxy` — a related signal stands in for the fact of interest |
| `sources` | One or more, **every** source the value depends on. A figure built from two sources names both |
| `coverage` | `observed` items the figure could be computed for, out of `eligible` items, with `population` saying in words what was eligible. `null` on a figure about one item. Parsing every available record is not full coverage: the denominator is what *should* have evidence, not what happened to |
| `limitations` | Why the figure may be incomplete or misleading. An empty list is a claim, so it is rare |

A figure takes the **weakest** kind among its inputs: a merge lag computed
from an observed merge and an estimated close is `estimated`, and its
`sources` say `merged-row` and `handoff`. A number is not `observed` because
it is numeric.

Source vocabulary for Phase 0 — only what the nine tasks read:

| Source | Is |
|---|---|
| `ledger` | A row of `.pact/events.jsonl` not covered by a more specific name |
| `merged-row` | A `merged` row |
| `mutex-note` | The note on a merge-mutex acquire; the fallback for older ledgers |
| `context-row` | A `context` row |
| `plan.json` | The plan snapshot, additions included |
| `bead-closed` | A `status → closed` change in `.beads/interactions.jsonl` |
| `handoff` | A handoff message |
| `last-release` | The bead's last release row, standing in for a close |
| `read-receipt` | `.pact/read/<agent>.json` |
| `transcript` | A harness transcript |
| `estimated-gap` | A boundary placed where the ledger went silent |

`otel` and `git` are not in the list because nothing in Phase 0 reads them.

Existing fields stay. A finding keeps `measured_secs` and `estimated_secs`
and gains `kind` and `sources`; run-level and per-bead numbers are added as
figures. recount's present word "measured" — both ends recorded — maps to
`derived`.

### Time vocabulary

Nothing in a 0.18 ledger says when a bead was dispatched or when an agent
left. Phase 0 names what it has and nothing more.

| Term | Meaning | Kind in Phase 0 |
|---|---|---|
| Ready time | Every dependency the plan records has a landed `merged` row | derived |
| Dispatch time | When the orchestrator started an agent on the bead | **not available** |
| First observed activity | The first ledger row naming the bead | observed |
| `ready_to_first_observed_activity` | The interval between the two above | derived, and **not a dispatch delay**: the agent may have started earlier and leased late |
| Last observed activity | An agent's last ledger row | observed |
| Departure | When the agent stopped | **not available**; last observed activity is an estimate of it and is labelled so |
| Lease waiting | A refusal followed by the same agent acquiring the path | derived; a wait abandoned for other work is not attributable |
| Merge-queue waiting | The same, on the merge mutex key | derived |
| Unattributed time | Observed elapsed time minus attributable tool time | derived as a difference; **never** called thinking, reasoning or idle |

recount 0.3.0 calls the first interval `dispatch-delay`. Task R5 renames the
finding and its figure; the old name is not kept as an alias, because the
alias would keep the claim.

### Ledger retention

pact bounds the ledger: an append that takes the file past `MAX_LINES` (5000)
rewrites it keeping the last `KEEP_LINES` (4000) (`src/events.rs`). The trim
writes no marker. A report must therefore not imply complete history, and
must not claim a trim it cannot show. Three states:

| State | Reported when |
|---|---|
| `truncation-confirmed` | There is direct evidence that earlier rows were removed. **Nothing in a 0.18 ledger provides it**, so Phase 0 never reports this state. An earlier committed revision of the file holding rows the current one lacks would qualify; that needs git and is Phase 1 |
| `bounded-retention` | The rows carry `pact_version`, so the policy is known to apply. Whether it fired is not known |
| `completeness-unknown` | Nothing establishes whether the history is whole — rows without a version, or a file from another source |

A first row whose chain hash does not match genesis, a line count near the
cap, a jump in `pact_version`, an ending with no opening: each is consistent
with a trim and none proves one. None moves a ledger to
`truncation-confirmed`, and no count of trims is ever printed. The line count
and the policy's numbers are printed beside the state. The current global cap
is kept; a per-run cap waits for run identity to exist.

### Run and attempt

Defined now so that recount's fallbacks and pact's later stamps mean the same
thing. **Nothing here is stamped in Phase 0.**

- **Run**: one execution of one plan by one fleet in one repository. Declared
  by whoever spawns the fleet. Proposed carrier (Phase 2): `PACT_RUN`, an
  opaque string matching `[A-Za-z0-9._-]{1,64}`, stamped as `run` on every
  row. **Until then** recount splits on a silence gap (`friction::runs`).
  That split is **inferred**: its boundaries carry the source `estimated-gap`
  and every run-level figure inherits `estimated`.
- **Attempt**: one dispatch of one agent at one bead. Renewing a lease,
  resuming a session and re-acquiring after a wait are the same attempt. A
  different agent, or the same agent dispatched again after its holds ended
  without a landing, is a new one. Proposed carrier (Phase 2): `PACT_ATTEMPT`,
  an integer from 1, stamped as `attempt`. **Until then** distinct agents per
  bead are a **lower bound** on attempts, never a count of them.

Invariants the Phase 2 design must keep:

1. One run contains several agents and several sessions.
2. One agent may have several sessions in one run.
3. One bead may have several attempts.
4. An attempt keeps its number across a process restart or a resumed session:
   the spawner declares it, the process does not count it.
5. A subagent is correlatable with its parent — today through
   `harness_session` and `harness_subagent`, which stay.

### Event identity

Decided in outline; **not implemented in Phase 0**. The canonical form, scope
and test vectors are in D12 of
[architecture-decisions.md](architecture-decisions.md) and must be settled
before Phase 2 writes a line of it. In short: a 16-hex FNV-1a 64 of the row's
serialized bytes with `id` and `chain_hash` cleared, stamped at append,
stored, never recomputed on read and never backfilled. It identifies a row
within one ledger's lineage; it is not globally unique, not cryptographic,
and not the chain hash. Until it exists, and for every older row, the line
number is the reference and a reader says it is positional.

## 3. What recount 0.3.0 does not read

Confirmed by reading `recount/src/pact_events.rs` (`Row`), `pact_plan.rs`,
`pact_messages.rs` and every `kind` match in `recount/src/friction/`.

| Field or event | pact producer | recount 0.3.0 | Required change | Task |
|---|---|---|---|---|
| `merged` row | `merge::record_merged` | Not read. A merge is dated from the merge-mutex `acquired` row whose note names the branch | Date and attribute a merge from the row | R2 |
| `verdict` | same | Dropped | Per-bead outcome; a `reverted` merge is not a landing | R2, R3 |
| `verify_secs` | same | Dropped | Verification time per merge and per run | R3 |
| `merged[].branch`, `merged[].bead` | same, via `merge::bead_of_branch` | Dropped; the bead is re-derived from the note | Use the recorded pairs | R2 |
| `merge_commits` | same | Dropped | Shown in `explain`; kept for Phase 1 git evidence | R7 |
| `reclaimed` row, `displaced` | `lease sweep --suspect` (`src/lease/release.rs`) | No arm names the kind, so the reclaimed hold is never closed | Close the displaced holder's hold at the row; report it as a recovery | R4 |
| `expired`: `ttl_secs`, `collected_from` | `collect_expired` | Kind handled; the row's `at` is the sweep time | Compute the lapse instant from the last acquire or renew plus `ttl_secs`; keep `at` as "noticed at" | R4 |
| `refused`: `holder`, `holder_remaining_secs` | `src/lease/lifecycle.rs` | `holder` read, with a prose fallback. Remaining time dropped | Read the remaining time; compare it with the observed wait. Absent on older rows: `null`, not zero | R4 |
| `context` rows: `context_key`, `context_value` | `pact context set` | Dropped; the kind appears only in tests | A context timeline; exclude a declared pause from `ready_to_first_observed_activity`; show active context in the report header | R5 |
| Plan `additions` | `plan::add` | `Plan` has `at`, `edges`, `waves`, `gates` only | Treat an addition as planned work with its recorded edges | R5 |
| Bead close | `bd close` → `.beads/interactions.jsonl` | Not read. Close is the first handoff, else the last release | Optional reader; three labelled sources | R6 |
| `head`, `content_hash` | `stamp_context`; acquire and release | Dropped | Shown in `explain`. Analytical use is Phase 1 | R7 |
| `pact_version` | `stamp_context` | Dropped | Report which pact versions wrote the ledger, so a missing field can be told from a missing fact | R1 |
| `notified`, `watch-delivery-failed`, `subscriber`, `message_id` | `watch::notify_release` | Kinds ignored; notices are read from the message store instead | None. The message store is the better source | — |
| Read receipts | `.pact/read/<agent>.json` | **Supported**, three-valued (`Receipts::status`) | None; covered by the fixture | R1 |
| `scope`, `protocol_hash`, `chain_hash`, `covers_lines`, `actor`, `holder_branch`, `holder_worktree`, `holder_harness`, `holder_model` | various | Dropped | None in Phase 0. No analysis here needs them | — |

One stale comment to fix on the way: `Row`'s doc comment lists `ttl_secs` among
the dropped fields while the struct reads it.

No kind was added to pact after recount 0.3.0: both were inspected at their
latest tags.

## 4. Task breakdown

Every task is in the **recount** repository. Effort: **S** up to a day, **M**
a few days.

### R1 — Fixture and reader coverage (S)

- **Objective.** A ledger written by the real pact 0.18 binary, and a reader
  that keeps every field the later tasks use.
- **Files.** `recount/src/pact_events.rs` (`Row`, `Event`, `parse_line`);
  new `recount/tests/fixtures4/` and a generator script beside it.
- **Existing.** `Row` keeps 15 fields. No ledger found on the development
  machine — twenty were checked, including pact's own 1103 rows — contains a
  `merged` or `reclaimed` row, so nothing real exercises them.
- **Expected.** A script drives a pact 0.18 binary in a scratch repository:
  lint a plan with a gate, add a bead with `plan add`, set context rows,
  acquire and release under bead notes, force a refusal, let one lease expire,
  reclaim one with `lease sweep`, hand off, send and read a message, merge one
  branch with a passing `--verify`, one with a failing one, one without. Its
  output — `events.jsonl`, `messages.jsonl`, `plan.json`, `read/*.json`, and a
  hand-written `interactions.jsonl` — is committed with a README giving the
  pact version and the script. `Event` gains `verdict`, `verify_secs`,
  `merged`, `merge_commits`, `displaced`, `collected_from`,
  `holder_remaining_secs`, `context_key`, `context_value`, `head`,
  `content_hash`, `pact_version`.
- **Generator policy.** The script names the pact version it needs (0.18.0)
  and refuses another. It is run **once**; the committed files are the
  fixture and are authoritative. Timestamps, hashes and session ids differ on
  every run, so regeneration is documented but never expected to be
  byte-identical, and no test regenerates.
- **Ground truth.** `fixtures4/truth.json`, **written by hand** by whoever
  ran the generator, from the script's steps and the raw rows — never from
  recount's output. It states, per item: each merge's time, verdict, beads and
  which row says so; each hold's opening and ending line and its length; which
  holds were reclaimed, expired or refused and with what remaining time; each
  bead's closure source; the plan addition and its edge; each context change;
  and every value that is expected to be `null`. R9 asserts against it.
- **Older ledger.** Authentic 0.17.0 ledgers exist on the development machine
  (whole files in other repositories). One is added as `fixtures4/pact-0.17/`
  **if its owner agrees and its agent names and paths may be committed**;
  it is not fabricated and not edited beyond what is stated in its README. If
  none can be committed, the gap is written down and the fallbacks are
  exercised with hand-written rows labelled as synthetic.
- **Refusals.** The fixture has a `refused` row with `holder_remaining_secs`
  and one without it.
- **Shared shape.** The figure type of the
  [evidence contract](#evidence-contract) is defined here, once, so R2–R7 emit
  it rather than each inventing one. The ledger's retention state
  ([ledger retention](#ledger-retention)) is computed here.
- **Compatibility.** Every new field is `#[serde(default)]`. The existing
  both-eras test (`the_real_ledger_carries_both_eras`) must still pass
  unchanged.
- **Tests.** The fixture parses with zero failures; each new field is `Some`
  on the row that should carry it and `None` on a 0.10-era row. A 0.18 ledger
  reports `bounded-retention`; a ledger without versions reports
  `completeness-unknown`; nothing reports `truncation-confirmed`.
- **Acceptance.** The fixture contains at least one row of each kind in
  section 3, `truth.json` covers every item above, and the tests do not need
  pact installed.
- **Depends on.** Nothing. **Parallel.** Must land first; it adds the fields
  R2–R7 read.

### R2 — Merges from the `merged` row (S)

- **Files.** `recount/src/friction/plan.rs` (`merge_acquire`,
  `merged_branches`, `BeadRow`).
- **Existing.** A bead's merge time is the `acquired` row on
  `.pact/internal/merge-to-*` whose note names its branch.
- **Expected.** Where a `merged` row names the bead or its branch, that row
  dates the merge. `BeadRow` gains `merged_from` (`merged-row` or
  `mutex-note`) and `verdict`. A `reverted` or `revert-failed` verdict is not
  a landing: `available` stays unset and the bead is not counted as merged.
- **Compatibility.** With no `merged` row for a bead, today's note parsing is
  used and `merged_from` says so.
- **Tests.** Fixture beads: one verified, one reverted, one unverified; a
  0.17-era ledger where the note is the only source; and a merge whose mutex
  note names a **different bead** from its `merged` row — the row decides the
  attribution and the output's `sources` say `merged-row`.
- **Acceptance.** On the fixture, every merge is dated from its row and the
  reverted branch is reported as not landed.
- **Depends on.** R1. **Parallel.** With R4, R5, R7.

### R3 — Verification reporting (S)

- **Files.** `recount/src/friction/plan.rs`, `recount/src/friction/mod.rs`
  (`Run`), `recount/src/cmd/friction.rs`.
- **Existing.** No verification outcome appears anywhere in the report.
- **Expected.** Per run: counts by verdict, and total and per-merge
  `verify_secs`. Two findings, both CONFIRMED because the row states them:
  `unverified-landing` (verdict `unverified`) and `reverted-merge`. The wording
  is fixed: "the merge verification command passed". No output and no
  document says the work is correct, complete or accepted; R9 greps for it.
  Verdicts are `observed`; `verify_secs` is `observed`; their sums are
  `derived`.
- **Compatibility.** A ledger with no `merged` rows reports verification as
  `null` with coverage `0` of the merges found through notes — not as zero
  verified.
- **Tests.** Counts on the fixture; the unknown case on an old ledger.
- **Acceptance.** `recount friction --json` on the fixture carries the verdict
  counts, and the text report says which merges were not verified.
- **Depends on.** R2. **Parallel.** No (same file as R2).

### R4 — Hold endings: reclaimed, expired, refused (S)

- **Files.** `recount/src/friction/ledger.rs`.
- **Existing.** `reclaimed` closes nothing. An expiry ends a hold at the
  sweep's `at`. A refusal's `holder_remaining_secs` is dropped.
- **Expected.** `reclaimed` ends the `displaced` agent's hold on the path and
  is reported as a recovery, distinct from `stolen`. An expired hold ends at
  its last acquire or renew plus `ttl_secs` when both are known, and the
  sweep's `at` is kept as when it was noticed. A `lease-wait` finding states
  how long the holder had left when the refusal was written, or `null` where
  the row does not say. Released, reclaimed, expired and refused are four
  distinct outcomes in the output.
- **Compatibility.** Without `ttl_secs` or `displaced`, today's behaviour and
  an "estimated" label.
- **Tests.** One fixture hold of each ending; a 0.10-era expiry with no TTL.
- **Acceptance.** No hold in the fixture is left open by a `reclaimed` row,
  and the expired hold's duration equals its TTL.
- **Depends on.** R1. **Parallel.** Yes.

### R5 — Plan additions and context rows (S)

- **Files.** `recount/src/pact_plan.rs` (`Plan`), `recount/src/friction/plan.rs`,
  `recount/src/friction/mod.rs`.
- **Existing.** A bead recorded by `pact plan add` is reported as unplanned.
  Context rows are ignored.
- **Expected.** `Plan` reads `additions` (`bead`, `from`, `depends_on`, `at`);
  an addition is planned work from its `at`, with its own edges. A context
  timeline — key, value, from, until — is built from `context` rows. Time
  under `fleet-state paused` is excluded from the ready-to-activity interval.
  The report header prints the context in force. The `dispatch-delay` finding
  and its figure are renamed `ready-to-first-activity` and
  `ready_to_first_observed_activity` ([time vocabulary](#time-vocabulary)),
  `derived`, with the limitation that the first ledger row is not the
  dispatch. No file list is read from anywhere.
- **Compatibility.** A snapshot without `additions` and a ledger without
  context rows read exactly as today.
- **Tests.** The fixture's added bead is planned; an interval spanning a
  declared pause is shortened by it; a pre-additions snapshot still parses;
  the string `dispatch-delay` no longer appears in the output.
- **Acceptance.** On the fixture, zero beads are reported unplanned that the
  snapshot records.
- **Depends on.** R1. **Parallel.** Yes.

### R6 — Closure semantics (S)

- **Files.** New `recount/src/beads_log.rs`; `recount/src/friction/plan.rs`.
- **Existing.** `closed` is the first handoff, else the last release, and the
  module comment equates a handoff with a close.
- **Expected.** A tolerant reader for `<repo>/.beads/interactions.jsonl`: rows
  where `extra.field` is `status` and `extra.new_value` is `closed`, keyed by
  `issue_id`, dated by `created_at`, last one wins — the rule pact's
  `beads::closed_at` applies. `closed_from` takes three values, in this order
  of preference: `bead-closed` (measured), `handoff` (estimated), and
  `last-release` (estimated). The handoff time is kept in its own field,
  `handed_off`, whatever `closed` comes from. A fourth value, `null`, means
  no closure evidence of any kind.
- **Coverage, prominently.** The export is optional and **off by default**:
  bd writes it only when its audit trail is enabled. Low coverage is the
  normal case, not an error. The report's summary — not a footnote — carries
  a closure-coverage figure: beads with a `bead-closed` source, out of beads
  in the plan snapshot, with the count per source beside it.
- **The note.** When the file is absent or has no status rows, the report
  says so and says what would change it: bd records closes only when
  `BD_AUDIT_ENABLED=1` is set in the environment bd runs in (or `bd config set
  audit.enabled true`), **before the work**. Enabling it afterwards recovers
  nothing: past closes were not recorded.
- **No promotion.** An estimate never becomes a close. Every figure that
  uses a close — lead time, merge lag — carries the closure source in
  `sources` and is `estimated` unless that source is `bead-closed`.
- **Compatibility.** Absent or unreadable means "no tracker data", never an
  error, and the two estimates apply as today.
- **Tests.** A bead closed in the tracker before its handoff; one handed off
  and never closed; one with neither; a missing file; a malformed line; a
  merge-lag figure whose kind changes with the closure source.
- **Acceptance.** No finding or field calls a handoff a close, and the
  closure-coverage figure is in the summary with its population stated.
- **Depends on.** R1. **Parallel.** With R4, R5, R7; after R2 and R3 if one
  agent holds `friction/plan.rs`.

### R7 — `explain` and `at` show what the row states (S)

- **Files.** `recount/src/cmd/explain.rs`.
- **Existing.** The digest prints agent, path, detail and a bead read from the
  detail.
- **Expected.** Kind-specific lines: for `merged`, the verdict, branches,
  beads, commits and verify time; for `context`, key and value; for
  `reclaimed`, the displaced holder; for `refused`, the holder and its
  remaining time; for any row, `head` and `pact_version` when present.
It prints what the row states and infers nothing the
  row does not contain. `--event-line` and line numbers keep their present
  meaning; annotations and diagnostics that cite lines are unaffected.
- **Tests.** One snapshot test per kind against the fixture.
- **Acceptance.** `recount explain` on the fixture's `merged` row prints its
  verdict without the reader parsing `detail`.
- **Depends on.** R1. **Parallel.** Yes.

### R8 — Usage characterization (S–M, documentation and fixture)

- **Files.** `recount/docs/format-notes.md` (a new section),
  `recount/tests/fixtures4/usage.jsonl`.
- **Existing.** `format-notes.md` mentions `usage` once, to say synthetic lines
  carry zeros. No code reads it.
- **Corpus.** Small and well characterized beats large: several real
  transcripts, at least two harness versions where they exist, top-level and
  subagent sessions, each recorded with its harness version and date.
- **Questions to answer with counts**, the first seven of
  [6. Usage schema](#6-usage-schema):
  1. Are repeated usage values on one `message.id` cumulative snapshots or
     increments?
  2. Which record is authoritative when several share an id?
  3. What happens when they conflict — how often, and in which direction?
  4. How are records without a `message.id` to be treated?
  5. Are a subagent's tokens included in its parent's totals?
  6. What does `turn_duration` measure?
  7. Is usage scoped to a model request, a turn, a session, or something else?
- **Rules for the answer.** Do not sum repeated records blindly; do not pick
  the first or the last blindly; describe ordering and update semantics from
  the data. Keep parent and subagent totals separate until their relation is
  shown.
- **OpenTelemetry cross-check, optional.** If Claude Code's own
  OpenTelemetry export can be captured for one session with a console or file
  exporter and no collector, capture it alongside that session's transcript
  and compare. It is **a second witness, not the truth**: the two differ in
  granularity (per request, per content block, per session), in aggregation,
  in how subagents are counted, and in the identifiers that would join them.
  Record each difference found. Where totals disagree, write the discrepancy
  down and look for the difference in scope; do not pick the larger or the
  smaller. Record the harness and telemetry versions. If capture needs
  standing infrastructure, skip it and say so. recount gains no OpenTelemetry
  reader and no dependency.
- **Expected.** The section in [6. Usage schema](#6-usage-schema), checked
  the way the rest of `format-notes.md` is, and a small sanitized fixture: a
  message split over several lines, a synthetic line, a line without
  `iterations`, a subagent file.
- **Acceptance.** Each question is answered with a count or still listed as
  open with what was tried. **No reader code is written.** Phase 1 token
  accounting does not start until questions 1–5 are answered.
- **Depends on.** Nothing. **Parallel.** Yes, fully independent.

### R9 — Acceptance test and documentation (S)

- **Files.** `recount/tests/pact_018.rs`; `recount/docs/friction.md`,
  `recount/docs/limitations.md`, `recount/CHANGELOG.md` by the usual release
  path.
- **Expected.** One end-to-end test over the fixture that reads
  `truth.json` and compares `friction --json` against it, item by item. The
  test must not use recount's own parser to build its expectations. It also
  asserts:
  - **the contract**: every figure has `value`, `unit`, `kind`, `sources`,
    `coverage`, `limitations`; `kind` and `sources` are from the two
    vocabularies; no coverage lacks a `population`; a multi-source figure
    names every source;
  - **null, not zero**: each value `truth.json` lists as unknown is `null`;
  - **closure**: the coverage figure and per-bead sources match the manifest,
    and no estimate is reported as `bead-closed`;
  - **retention**: the state is `bounded-retention`, never
    `truncation-confirmed`;
  - **wording**: the output contains no `dispatch-delay`, and neither the
    output nor recount's docs say a passing verification makes work correct;
  - **older ledgers**: the earlier fixtures produce the same findings as
    before, with figures added.
  `friction.md`'s "What pact would need to record" is updated: what pact now
  records and recount now reads comes off the list.
- **Depends on.** R2–R7.

## 5. Documentation already corrected

Made with this specification, in pact:

- `docs/reference/audit.md` said a refused acquire "writes no event". pact has written a
  `refused` row for every denied acquire since the change recorded in
  `CHANGELOG.md` (`08d30a6`), and pact's own ledger holds 71. Corrected.
- `docs/reference/plan.md` now states why the snapshot holds no file lists and where a
  dispatch-time overlap check gets them instead.
- The study and its supporting documents: the `closed` and `verified` rows and
  the `pact verify` command are withdrawn, and the `declared` field on
  `acquired` with them.

## 6. Usage schema

**Observed** in one Claude Code transcript on the development machine —
harness version 2.1.333, December 2026, 1613 assistant lines. This is a
single-file observation: R8 exists to check it against a corpus.

| Field | Where | Observation |
|---|---|---|
| `message.id` | assistant lines | 849 distinct ids over 1613 lines: **one API message is written as one line per content block** |
| `message.usage` | assistant lines | **Identical on every line sharing a `message.id`** (849 ids, 849 distinct usage tuples). Summing lines counts a message once per block |
| `input_tokens`, `output_tokens` | `usage` | Integers, on every line |
| `cache_read_input_tokens`, `cache_creation_input_tokens` | `usage` | Integers, on every line |
| `cache_creation.ephemeral_5m_input_tokens`, `.ephemeral_1h_input_tokens` | `usage` | A split of cache creation by lifetime |
| `iterations[]` | `usage` | On 1608 of 1613 lines; one entry observed, repeating the token counts |
| `output_tokens_details.thinking_tokens` | `usage` | On 1608 lines |
| `server_tool_use.*`, `service_tier`, `speed`, `inference_geo` | `usage` | Present; not token counts |
| `message.model` | assistant lines | Two real models and one `<synthetic>` in one session. Already read per turn (`format-notes.md` §11.1) |
| `turn_duration.durationMs`, `messageCount` | `system` lines | Present, one per turn |
| `thinkingDurationMs` | assistant lines, top level | On 544 of 1613 lines |
| A cost field | — | **None observed** |

**Measurable**, once deduplicated by `message.id`: input, output, cache-read
and cache-creation tokens per session, per model.

**Calculable**: sums per agent (through the keyed join), per run, and per bead
where every session joined to the bead served that bead alone.

**Not inferable**:

- Reasoning effort, difficulty or productivity. A token count is a count.
- Cost. recount holds no prices. A figure in a currency is printed only from a
  price table the user supplies, with the table's date printed beside it.
- A split of one session's tokens between two beads it served. That is
  unknown, not half each.

**Missing data** is `null` with a coverage figure — sessions with usage over
sessions joined. A synthetic line's zeros are not a measurement and are
excluded. Never zero for unknown.

**Open, for R8 to answer**:

1. Is the repeated `usage` the message's final total or a snapshot taken while
   it streamed?
2. Are a subagent's tokens also counted in its parent's transcript?
3. What does more than one `iterations` entry mean?
4. Does `turn_duration.durationMs` span the whole turn including tool time?
5. What does `thinkingDurationMs` measure? Until characterized it is not
   read at all. The study's rule stands: no figure
   is labelled reasoning time (`recount/docs/friction.md`).
6. How stable are these across harness versions?

**First metrics**, for Phase 1 and only after R8: output tokens per session;
input tokens per session, split uncached / cache-read / cache-creation; tokens
per verified task where attributable; and the coverage of each.

## 7. Test and compatibility strategy

- **One-way dependency.** recount reads pact's files by field name and links
  no pact code (`recount/docs/friction.md`). Nothing here changes that.
- **No pact upgrade is needed.** Every task has a fallback for a ledger that
  lacks the row or field, and prints which source it used.
- **Three eras under test**: pre-0.11 rows (no attribution, no `kind` on some
  lines — the existing fixtures), 0.11–0.17 (attribution, no `merged`), and
  0.18 (the new fixture). An old ledger's report must be byte-identical before
  and after Phase 0 except for added fields that are `null`.
- **Unknown stays unknown.** A missing source yields `null` and a note, never
  a zero or a default.
- **Budgets.** recount's two-second budget (`recount/tests/bench.rs`) and its
  dependency count are unchanged. No task adds a crate.

## 8. Acceptance criteria

On the 0.18 fixture, `recount friction --json` reconstructs:

| Fact | Check |
|---|---|
| Lease acquisition and release | Every hold has an opening row and one ending |
| Refused leases | Each wait names the holder and the holder's remaining time |
| Reclaimed leases | The displaced hold ends at the `reclaimed` row; reported as a recovery |
| Expired leases | Hold length equals the TTL; the sweep time is reported separately |
| Merges and verdicts | Each merge dated from its row; the reverted one not counted as landed |
| Verification outcomes | Verdict counts and verify seconds per run; unverified landings listed |
| Plan additions | The added bead is planned, with its recorded edge |
| Context changes | The context timeline is in the output; the declared pause is excluded from dispatch delay |
| Messages and reads | Read latency where a receipt exists; **unknown** where the file is absent |
| Bead closure | `bead-closed` where the tracker export says so; estimates labelled; closure coverage in the summary |
| Ready-to-activity | Named `ready_to_first_observed_activity`, `derived`, never called a dispatch delay |
| Provenance | Every figure satisfies the evidence contract |
| Retention | State and policy printed; no trim claimed |

Each row is checked against `fixtures4/truth.json`, not against recount's own
reading. And: every existing recount test passes unchanged; the older fixtures produce
the same findings as before; no new dependency; no pact source file changed.

## 9. Dependencies and parallelization

```mermaid
flowchart LR
    R1["R1 fixture + reader"] --> R2["R2 merges"]
    R2 --> R3["R3 verification"]
    R1 --> R4["R4 hold endings"]
    R1 --> R5["R5 additions + context"]
    R1 --> R6["R6 closure"]
    R1 --> R7["R7 explain"]
    R3 --> R9["R9 acceptance + docs"]
    R4 --> R9
    R5 --> R9
    R6 --> R9
    R7 --> R9
    R8["R8 usage characterization"]
```

- R1 first, alone: it carries the fixture, `truth.json` and the figure type.
  R8 any time, alone.
- R4, R5 and R7 touch different files and can run in parallel after R1.
- R2, R3 and R6 all edit `recount/src/friction/plan.rs`: one agent, or in that
  order. R5 touches it lightly; sequence it after R6 if it conflicts.
- No task needs a change in pact, so there is no cross-repository ordering.

## 10. Non-goals

- Any change to pact's runtime, event serialization or CLI.
- Stamping `id`, `run` or `attempt` (Phase 2).
- New ledger rows of any kind (Phase 2).
- Reading token usage in code, or any cost figure (Phase 1).
- Reading git history (Phase 1).
- An execution graph, run comparison, or new friction detectors beyond the two
  that fall out of `verdict` (Phase 1).
- An OpenTelemetry reader, collector or pipeline. R8 may capture one session
  by hand.
- A general telemetry schema. The evidence contract covers recount's JSON and
  nothing else.
- Any measurement of dispatch delay, departure, or model thinking time.
- `pact plan next` or any policy (Phase 3).
- A database, a daemon, a new dependency.
