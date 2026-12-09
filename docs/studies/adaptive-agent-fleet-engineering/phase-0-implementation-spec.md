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

### Run and attempt

Defined now so that recount's fallbacks and pact's later stamps mean the same
thing.

- **Run**: one execution of one plan by one fleet in one repository. Declared
  by whoever spawns the fleet. Proposed carrier (Phase 2): `PACT_RUN`, an
  opaque string matching `[A-Za-z0-9._-]{1,64}`, stamped as `run` on every
  row. **Until then**: recount keeps splitting on a silence gap
  (`friction::runs`) and says so.
- **Attempt**: one dispatch of one agent at one bead. Renewing a lease,
  resuming a session and re-acquiring after a wait are the same attempt. A
  different agent, or the same agent dispatched again after its holds ended
  without a landing, is a new one. Proposed carrier (Phase 2): `PACT_ATTEMPT`,
  an integer from 1, stamped as `attempt`. **Until then**: recount may count
  distinct agents per bead as a lower bound on attempts, labelled estimated.

### Event identity

- **Format**: 16 lowercase hex characters: FNV-1a 64 over the row's canonical
  JSON with `id` and `chain_hash` cleared. The function already exists
  (`events::chain_hash_of`); no dependency is added.
- **When**: at append, after `stamp_context`, before the chain hash. The chain
  hash covers the id.
- **Stability**: the id is a stored field. A trim rewrites the file by copying
  lines (`events::jsonl::append`), so ids survive it; line numbers do not.
- **Identity is not integrity.** `chain_hash` depends on the previous line and
  answers "was this file altered". `id` depends on the row alone and answers
  "which row is this". A row keeps its id when its neighbours change; it does
  not keep its chain hash.
- **Uniqueness**: `at` carries nanoseconds and the row carries the agent, so
  two rows with one id are the same statement by the same agent at the same
  instant. Accidental collision at 5000 rows is of the order of 10⁻¹²; the
  threat model is the one `chain_hash_of` already documents — accident, not an
  adversary.
- **Older rows**: no backfill. A row without `id` is referenced by line
  number, and a reader says that the reference is positional.
- **UUIDv7 and ULID were rejected**: both need a random source, which means a
  dependency or a read of `/dev/urandom` on the lease hot path, and their one
  advantage — time ordering — is already given by `at`.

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
| `refused`: `holder`, `holder_remaining_secs` | `src/lease/lifecycle.rs` | `holder` read, with a prose fallback. Remaining time dropped | Read the remaining time; compare it with the observed wait | R4 |
| `context` rows: `context_key`, `context_value` | `pact context set` | Dropped; the kind appears only in tests | A context timeline; exclude a declared pause from dispatch delay; show active context in the report header | R5 |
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
- **Compatibility.** Every new field is `#[serde(default)]`. The existing
  both-eras test (`the_real_ledger_carries_both_eras`) must still pass
  unchanged.
- **Tests.** The fixture parses with zero failures; each new field is `Some`
  on the row that should carry it and `None` on a 0.10-era row.
- **Acceptance.** The fixture contains at least one row of each kind in
  section 3, and the tests do not need pact installed.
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
  0.17-era ledger where the note is the only source; a row and a note that
  disagree, where the row wins.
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
  is fixed: "the verify command passed", never "the work is correct".
- **Compatibility.** A ledger with no `merged` rows reports verification as
  unknown, not as zero.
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
  how long the holder had left when the refusal was written.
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
  under `fleet-state paused` is excluded from dispatch delay. The report
  header prints the context in force.
- **Compatibility.** A snapshot without `additions` and a ledger without
  context rows read exactly as today.
- **Tests.** The fixture's added bead is planned; a dispatch delay spanning a
  declared pause is shortened by it; a pre-additions snapshot still parses.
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
  `handed_off`, whatever `closed` comes from.
- **Compatibility.** The file is absent in most repositories and may be empty
  where bd's audit trail is off. Absent or unreadable means "no tracker data",
  never an error, and the two estimates apply as today.
- **Tests.** A bead closed in the tracker before its handoff; one handed off
  and never closed; one with neither; a missing file; a malformed line.
- **Acceptance.** No finding or field calls a handoff a close.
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
- **Tests.** One snapshot test per kind against the fixture.
- **Acceptance.** `recount explain` on the fixture's `merged` row prints its
  verdict without the reader parsing `detail`.
- **Depends on.** R1. **Parallel.** Yes.

### R8 — Usage characterization (S, documentation and fixture)

- **Files.** `recount/docs/format-notes.md` (a new section),
  `recount/tests/fixtures4/usage.jsonl`.
- **Existing.** `format-notes.md` mentions `usage` once, to say synthetic lines
  carry zeros. No code reads it.
- **Expected.** The section in [6. Usage schema](#6-usage-schema), checked
  against the wider corpus the way the rest of `format-notes.md` is — counts,
  harness versions, dates — and a small sanitized fixture: a message split
  over several lines, a synthetic line, a line without `iterations`.
- **Acceptance.** Each open point in section 6 is either answered with a
  count or still listed as open. No reader code is written; that is Phase 1.
- **Depends on.** Nothing. **Parallel.** Yes, fully independent.

### R9 — Acceptance test and documentation (S)

- **Files.** `recount/tests/pact_018.rs`; `recount/docs/friction.md`,
  `recount/docs/limitations.md`, `recount/CHANGELOG.md` by the usual release
  path.
- **Expected.** One end-to-end test over the fixture asserting section 8, and
  the same run over an older fixture asserting nothing regressed.
  `friction.md`'s "What pact would need to record" is updated: what pact now
  records and recount now reads comes off the list.
- **Depends on.** R2–R7.

## 5. Documentation already corrected

Made with this specification, in pact:

- `docs/audit.md` said a refused acquire "writes no event". pact has written a
  `refused` row for every denied acquire since the change recorded in
  `CHANGELOG.md` (`08d30a6`), and pact's own ledger holds 71. Corrected.
- `docs/plan.md` now states why the snapshot holds no file lists and where a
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
5. What does `thinkingDurationMs` measure? The study's rule stands: no figure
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
| Bead closure | `bead-closed` where the tracker export says so; estimates labelled |

And: every existing recount test passes unchanged; the older fixtures produce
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

- R1 first, alone. R8 any time, alone.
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
- `pact plan next` or any policy (Phase 3).
- A database, a daemon, a new dependency.
