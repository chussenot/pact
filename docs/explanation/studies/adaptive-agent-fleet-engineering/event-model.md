---
title: Event model — adaptive agent fleet engineering
description: The proposed event envelope, the four new ledger rows, the fields added to existing rows, the structured handoff, and the migration rules, each checked against pact 0.18.0's Event struct.
audience: contributors
---

# Event model

The reference for [the study](../adaptive-agent-fleet-engineering.md), section
8. The study argues *why*; this page is *what*, field by field. Everything here
is **proposed** unless a row says **exists**. None of it is implemented in
Phase 0, which changes recount only
([phase-0-implementation-spec.md](phase-0-implementation-spec.md)); the rows
and fields below are Phase 2.

**Status, 2026-12-10.** pact 0.19.0 writes every row and field on this page
except two: `dispatched` is deferred (`pact-892`, see D11) and `conflicts` on
`merged` is not adopted (see D17). recount 0.4.1 reads what is written.
"Proposed" below is the design as written before implementation; `docs/reference/audit.md`
is the reference for what pact writes.

Revised 2026-12-10: the `closed` and `verified` rows and the `declared` field
are withdrawn, and the `id` format is decided.

Baseline: `Event` in `src/events.rs` and `Record` in `src/msg.rs`, pact 0.18.0.

## Rules every addition follows

1. **Optional field or new `kind` string, nothing else.** `Event` derives
   `Default` and every newer field is `#[serde(default, skip_serializing_if =
   "Option::is_none")]`. `kind` is a `String` so an older binary shows an
   unknown kind instead of failing to parse.
2. **Absent is a value.** No `"unknown"`, no zero. A missing field dates the
   row to a pact that did not record it.
3. **The writer records what it knows at write time.** A fact parsed or decided
   once by the writer outranks one recomputed by a reader (`Event::bead`'s
   reasoning).
4. **No subprocess and no extra file read on append.** Environment variables
   and data already in hand.
5. **A name, never a path.** The ledger is committed and travels
   (`Event::worktree`'s contract).
6. **No backfill.**

## The envelope

Fields common to every row. Flat, as today.

| Field | Status | Type | Source | Semantics |
|---|---|---|---|---|
| `at` | exists | RFC 3339 | clock | When the row was written |
| `agent` | exists | string | `PACT_AGENT` / `--agent` | Who ran the command. On `expired` and `displaced`, the holder whose claim ended |
| `kind` | exists | string | call site | Event type |
| `id` | **new** | string, 16 hex | FNV-1a 64 of the row's canonical JSON with `id` and `chain_hash` cleared | Durable reference to this row. Replaces line numbers as the way to point at an event |
| `run` | **new** | string | `PACT_RUN` | The workflow this row belongs to. Declared by the spawner |
| `attempt` | **new** | integer ≥ 1 | `PACT_ATTEMPT` | Which try at `bead` this is |
| `cause` | **new** | string | call site, when known | `id` of the event that made this one happen |
| `bead` | exists | string | parsed from the lease note | The task. Only on kinds whose `detail` is the note |
| `path` | exists | string | argument | The leased path or reserved key |
| `detail` | exists | string | argument / pact prose | Free text |
| `harness`, `model` | exists | string | `PACT_HARNESS` / `CLAUDECODE`, `PACT_MODEL` | What drove the agent; the model is *declared* |
| `harness_session`, `harness_subagent` | exists | string | `PACT_HARNESS_SESSION` / `CLAUDE_CODE_SESSION_ID`, `PACT_HARNESS_SUBAGENT` | The conversation; the transcript key |
| `branch`, `worktree`, `invoked_from` | exists | string | git files | Where the command ran |
| `pact_version`, `protocol_hash`, `scope` | exists | string | build / repo | What wrote the row, under which protocol |
| `chain_hash` | exists | string | `append_bounded` | Binds the row to the one before it |

Not added, with the reason in the study: `schema_version`, `fleet_id`,
`parent_event_id`, a generic `correlation_id`, a nested `payload`.

### `id`

- **Content-derived**: plain FNV-1a 64 over the row's serialized bytes with
  `id` and `chain_hash` absent. Deterministic, no dependency, no random source
  on the lease hot path. The exact canonical form, its behaviour under schema
  change and the test vectors are in D12 of
  [architecture-decisions.md](architecture-decisions.md).
- **Scope**: one ledger's lineage. Not globally unique, not cryptographic.
- **Stamped once, stored, never recomputed.** Computed after `stamp_context`
  and before the chain hash, which therefore covers it. A trim copies lines,
  so the id survives it; a line number does not.
- **Identity, not integrity.** `chain_hash` binds a row to its predecessor and
  changes if the neighbourhood does. `id` names the row wherever it sits —
  after a trim, in another clone, in a ledger merged by union.
- **Uniqueness** rests on `at` (nanoseconds) and `agent` being in the hashed
  bytes. Two rows with identical bytes share an id and are treated as one
  row; whether they were one real-world event is not something an id can say.
  Collision by accident at 5000 rows is of the order of 10⁻¹².
- **Older rows get none.** They are referenced by line number, and a reader
  says the reference is positional.
- UUIDv7 and ULID were considered and rejected: both need randomness, and the
  ordering they offer is already in `at`.

### `run` and `attempt`

Both are **declared**, on the model of `PACT_MODEL` in `src/harness.rs`: the
spawner knows them, the agent cannot discover them, and pact will not guess.

```bash
export PACT_AGENT=worker-07 PACT_MODEL=sonnet-5 PACT_RUN=2026-12-10-auth PACT_ATTEMPT=1
```

A **run** is one execution of one plan by one fleet in one repository; the
value is opaque and matches `[A-Za-z0-9._-]{1,64}`. An **attempt** is one
dispatch of one agent at one bead: a renewal, a resumed session or a
re-acquire after a wait is the same attempt; a different agent, or a new
dispatch after the previous holds ended without a landing, is the next one.

An orchestrator that also runs `pact context set run 2026-12-10-auth` gives a
reader the same fact once, for rows written by agents that declared nothing.

### `cause`

Set only where the process writing the row knows the cause.

| Row | `cause` is the `id` of |
|---|---|
| `notified`, `watch-delivery-failed` | the `released` that triggered the delivery |
| `stolen` | the `expired` row written just before it (a takeover) |
| `displaced` | the `stolen` that overrode the live claim — written after it, so the link runs this way |
| `waited` ending in an acquire | the `acquired` that ended it — written first, so the link runs this way |
| `reclaimed` | the opening `acquired` of the hold it ended — not written: the lock never learns that id (see `docs/reference/audit.md`) |
| `merged` | the `acquired` of the merge mutex |
| `dispatched` with `attempt > 1` | the row that ended the previous attempt (`reclaimed`, `expired`), when the orchestrator passes it |

Everything else leaves it absent. recount infers further edges and never writes
them back.

## New rows

### `dispatched`

**Deferred** (`pact-892`): not written by pact 0.19.0. See D11 for the evidence
that would bring it forward.

| | |
|---|---|
| Producer | The orchestrator: `pact plan dispatch <bead> --to <agent> [--attempt N] [--model M]` |
| Required | `bead`, `to` (the agent being spawned) |
| Optional | `attempt` (default: one more than the last `dispatched` for the bead), `model`, `detail` |
| Semantics | "I am about to start this agent on this bead." Records a decision; makes none. Needs a plan snapshot, like `plan add` |
| Already represented? | No. Inferred today from the bead's first lease row |
| recount | Dispatch delay becomes computable for the first time: `dispatched.at − ready`, derived from two observed rows. Until this row exists recount reports only `ready_to_first_observed_activity`. Spawn latency is `first row by the agent − dispatched.at`. Attempts per bead become countable |

### `waited`

| | |
|---|---|
| Producer | `pact lease acquire --wait`, when the wait ends either way |
| Required | `path`, `wait_secs`, `outcome` (`acquired` or `timed-out`) |
| Optional | `holder`, `holder_bead` |
| Semantics | One row per wait, however many internal retries. Written by the waiter |
| Already represented? | Partly: `.pact/waits/` breadcrumbs, local and uncommitted (`src/lease/store.rs`) |
| recount | `lease-wait` reads `wait_secs` directly instead of pairing a refusal with a later acquire |

### `read`

| | |
|---|---|
| Producer | `pact msg read <id>` and `pact msg thread <key>` |
| Required | `message_id` (exists as a field) or `thread` |
| Optional | `read_count` for a thread read |
| Semantics | "This agent opened this message or thread." Written once per (agent, message): a repeat read writes nothing. `.pact/read/<agent>.json` stays the local cursor |
| Already represented? | Locally only |
| recount | Read latency on every repository. A `read` on `bead:<id>` by the agent that then starts `<id>` is handoff acceptance |

Reading over MCP still writes nothing: `docs/reference/mcp.md` says an MCP read does not
mark a message read, and that must stay true.

### `left`

| | |
|---|---|
| Producer | `pact lease release --all` |
| Required | — |
| Optional | `released` (count), `unread` (count of unread mail addressed to the agent — 0.18 already computes this for its release warning) |
| Semantics | "This agent says it is done." Not proof the process exited |
| Already represented? | No |
| recount | `mail-after-exit` and `notice-after-exit` move from STRONG to CONFIRMED where a `left` precedes the send |

### Withdrawn: `closed` and `verified`

Neither row is proposed any more.

| Fact | Recorded where | Why no new row |
|---|---|---|
| The bead was closed | `.beads/interactions.jsonl`, a `status → closed` change, read by `beads::closed_at` | `pact handoff` is optional and independent of `bd close`; a row written by it would be a handoff mislabelled as a close |
| Findings were handed on | The message store, `kind: "handoff"`, `handoff_from` | Exists |
| A command passed at integration | The `merged` row: `verdict`, `verify_secs` | Exists; a `pact verify` command would repeat `pact merge --verify` |
| A command passed before the merge | The agent's transcript | recount reads tool calls and results; pact does not sit on that path |

## Fields added to existing rows

| Row | Field | Type | Source | Why |
|---|---|---|---|---|
| `expired` | `expired_at` | RFC 3339 | last acquire or renew `at` + `ttl_secs` | The row's own `at` is the sweep time, possibly hours later |
| `refused` | `holder_bead` | string | the holder's lock, where the note is | Joins a wait to a task dependency |
| `merged` | `conflicts` | integer | `git merge` result | **Not adopted** (D17): a conflicting merge is aborted and writes no `merged` row, so the count would always be 0 |
| `merged` | `verify_command` | string | the program name of the `--verify` command, never its arguments (the rule `docs/reference/telemetry.md` applies to `pact.beads.exec`) | A verification should say what ran |
| `merged` | `head` | string | the target branch's commit after the merge | A verification should say at which commit |

## Structured handoff

Fields on the message `Record` (`src/msg.rs`), beside `handoff_from`. All
optional.

| Field | Flag | Meaning |
|---|---|---|
| `handoff_state` | `--state` | What is done and where it lives |
| `handoff_evidence` | `--evidence` | What was run, what it showed |
| `handoff_remaining` | `--remaining` | What is left |
| `handoff_acceptance` | `--accept` | How the inheritor checks it |

Each accepts `@path` like `--findings`. The rendered body keeps showing all of
them in prose, so `pact msg thread` reads the same for a human; the fields
exist so a program does not have to parse that prose.

## Policy and experiment rows

No new kind. `context` rows with reserved key prefixes:

| Key | Value | Read by |
|---|---|---|
| `run` | run id | recount (run boundaries) |
| `experiment` | experiment id | recount (grouping) |
| `arm` | arm name | recount (comparison) |
| `policy.concurrency-cap` | integer | `plan next`; recount (policy in force) |
| `policy.dispatch-max` | duration | `plan next`, `plan ready`; recount |
| `policy.merge-lag-max` | duration | `plan ready`; recount |
| `policy.retry-max` | integer | `doctor` (`retry budget`); recount |
| `fleet-state` | `running`, `paused` | exists in the starter vocabulary; recount should exclude a declared pause from the ready-to-activity interval |

`concurrency-cap` already exists in `docs/how-to/fleet-patterns.md` as a descriptive
key. `policy.concurrency-cap` is the same number, promoted to something a
command reads.

## What is deliberately not an event

| Suggested | Where it lives instead |
|---|---|
| `tool.started` / `.completed` / `.failed` | The harness transcript; `recount/src/activity.rs` |
| `context.compacted` | Transcript `compact_boundary` lines |
| `file.changed` | git; `content_hash` at acquire and release; `head` at hold boundaries |
| `progress.reported` | Derived: commits under held paths, activity touches, verification results |
| `task.created` | `.pact/plan.json` and its `additions` |
| `task.blocked` / `.unblocked` | `refused` and `waited` |
| `task.completed` | The tracker: `.beads/interactions.jsonl` |
| `verification.completed` / `.failed` | The `merged` row |
| `task.failed` / `.cancelled` | Derived by recount from the absence of a landing `merged` row |
| `dependency.resolved` / `.blocked` | Derived, as `plan::ready` does |
| `message.delivered` | An append to a shared file is the delivery |
| `handoff.accepted` | A `read` on the bead's thread by the agent that starts it |
| `handoff.rejected` | Not modelled |
| `retry.scheduled` | Nothing schedules |
| `verification.started`, `integration.started` | A duration on the completion row |
| `agent.failed` | Derived: a hold that expired or was reclaimed with no `left` |
| `run.started` / `.completed` | `context` rows |

## The neutral ledger format

For recount to analyse a runtime that is not pact, it needs a contract smaller
than pact's schema. The proposal is the envelope above, reduced to what
recount's analyses actually key on:

```json
{"at": "…", "agent": "…", "kind": "…", "id": "…",
 "task": "…", "attempt": 1, "run": "…", "cause": "…",
 "resource": "…", "session": "…", "detail": "…"}
```

`task` is pact's `bead`; `resource` is pact's `path`; `session` is
`harness_session`. Kinds outside a small core (`acquired`, `released`,
`refused`, `waited`, `dispatched`, `merged`, `read`,
`left`) are carried through and ignored by detectors that do not know them.

A runtime converts its own log to this with a script; recount gains one
reader, not one connector per runtime. That is the same choice
`recount/docs/spec.md` made for transcripts with `generic_jsonl`.

## Migration

| Step | Phase | pact | recount |
|---|---|---|---|
| 0 | 0 | Nothing | Read and use what 0.18 already writes; the line number stays the row reference |
| 1 | 2 | Stamp `id`, `run`, `attempt` | Read them; keep `--event-line`, add `--event-id` |
| 2 | 2 | Write `read`, `left`, `waited`; add `expired_at`, `holder_bead`, `verify_command`, `head` on `merged` | Prefer a recorded row; fall back to today's inference when absent; say which in the finding |
| 3 | 2 | `pact plan dispatch` — **deferred** | Read `dispatched`; until then report `ready_to_first_observed_activity` |
| 4 | 2 | `cause` on the row kinds above | Use recorded edges before inferred ones |
| 5 | 2 | Structured handoff flags | Report field presence |

At every step a ledger written by an older pact stays fully readable, and
`pact audit` reports how many rows predate each field, in the style of
`chain_untracked`.
