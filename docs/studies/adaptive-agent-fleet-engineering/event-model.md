---
title: Event model — adaptive agent fleet engineering
description: The proposed event envelope, the six new ledger rows, the fields added to existing rows, the structured handoff, and the migration rules, each checked against pact 0.18.0's Event struct.
audience: contributors
---

# Event model

The reference for [the study](../adaptive-agent-fleet-engineering.md), section
8. The study argues *why*; this page is *what*, field by field. Everything here
is **proposed** unless a row says **exists**.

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
| `id` | **new** | string, 16 hex | hash of the row's canonical JSON (without `id` and `chain_hash`) plus a per-process nonce | Durable reference to this row. Replaces line numbers as the way to point at an event |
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

- Computed where `chain_hash` is, from bytes already serialized.
- Covered by the chain hash, so it cannot be altered without breaking the
  chain.
- Sixteen hex characters: at 5000 rows the collision probability is negligible,
  and the id stays short enough to type.
- Open decision: a content hash (deterministic, no new dependency) or a
  time-sortable random id. This page assumes the former.

### `run` and `attempt`

Both are **declared**, on the model of `PACT_MODEL` in `src/harness.rs`: the
spawner knows them, the agent cannot discover them, and pact will not guess.

```bash
export PACT_AGENT=worker-07 PACT_MODEL=sonnet-5 PACT_RUN=2026-12-10-auth PACT_ATTEMPT=1
```

An orchestrator that also runs `pact context set run 2026-12-10-auth` gives a
reader the same fact once, for rows written by agents that declared nothing.

### `cause`

Set only where the process writing the row knows the cause.

| Row | `cause` is the `id` of |
|---|---|
| `notified`, `watch-delivery-failed` | the `released` that triggered the delivery |
| `stolen` | the `displaced` or `expired` row written just before it |
| `acquired` after a `--wait` | the `waited` row |
| `reclaimed` | the opening `acquired` of the hold it ended |
| `merged` | the `acquired` of the merge mutex |
| `dispatched` with `attempt > 1` | the row that ended the previous attempt (`reclaimed`, `expired`), when the orchestrator passes it |

Everything else leaves it absent. recount infers further edges and never writes
them back.

## New rows

### `dispatched`

| | |
|---|---|
| Producer | The orchestrator: `pact plan dispatch <bead> --to <agent> [--attempt N] [--model M]` |
| Required | `bead`, `to` (the agent being spawned) |
| Optional | `attempt` (default: one more than the last `dispatched` for the bead), `model`, `detail` |
| Semantics | "I am about to start this agent on this bead." Records a decision; makes none. Needs a plan snapshot, like `plan add` |
| Already represented? | No. Inferred today from the bead's first lease row |
| recount | Dispatch delay becomes `dispatched.at − ready`, measured. Spawn latency is `first row by the agent − dispatched.at`. Attempts per bead become countable |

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

Reading over MCP still writes nothing: `docs/mcp.md` says an MCP read does not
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

### `closed`

| | |
|---|---|
| Producer | `pact handoff <bead>`, always |
| Required | `bead` |
| Optional | `confidence`, `dependents` (count), `handed_to` (list of bead ids) |
| Semantics | "This bead's work is finished, in its author's judgment." When there are dependents the handoff messages are still posted; when there are none, today's "no handoff sent" message stays and the row is still written |
| Already represented? | For beads with dependents, as a message. For leaf beads, not at all |
| recount | `BeadRow::closed` is recorded for every bead; `closed_from` gains the value `closed-row` |

### `verified`

| | |
|---|---|
| Producer | `pact verify [--bead <id>] -- <command>` |
| Required | `verdict` (`pass` or `fail`), `verify_secs` (both exist as fields) |
| Optional | `bead`, `head`, `exit_code`, `command_shape` (the program name only, never arguments — the rule `docs/telemetry.md` applies to `pact.beads.exec`) |
| Semantics | "This command was run at this commit and this is how it ended." Says nothing about whether the command is a good oracle |
| Already represented? | Only inside `merged` |
| recount | First-pass verification rate; verification failures as anchors for attribution |

## Fields added to existing rows

| Row | Field | Type | Source | Why |
|---|---|---|---|---|
| `expired` | `expired_at` | RFC 3339 | last acquire or renew `at` + `ttl_secs` | The row's own `at` is the sweep time, possibly hours later |
| `refused` | `holder_bead` | string | the holder's lock, where the note is | Joins a wait to a task dependency |
| `merged` | `conflicts` | integer | `git merge` result | Integration friction beyond pass/fail |
| `acquired` | `declared` | bool | whether the path is in the bead's plan `files` | Planned vs actual footprint, without recount reading the manifest |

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
| `policy.concurrency-cap` | integer | `plan next` |
| `policy.dispatch-max` | duration | `plan next`, `doctor` |
| `policy.merge-lag-max` | duration | `plan ready` |
| `policy.retry-max` | integer | `plan next` |
| `fleet-state` | `running`, `paused`, `done` | exists in the starter vocabulary; recount should stop counting a declared pause as dispatch delay |

`concurrency-cap` already exists in `docs/fleet-patterns.md` as a descriptive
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
`refused`, `waited`, `dispatched`, `closed`, `verified`, `merged`, `read`,
`left`) are carried through and ignored by detectors that do not know them.

A runtime converts its own log to this with a script; recount gains one
reader, not one connector per runtime. That is the same choice
`recount/docs/spec.md` made for transcripts with `generic_jsonl`.

## Migration

| Step | pact | recount |
|---|---|---|
| 1 | Stamp `id`, `run`, `attempt` | Read them; keep `--event-line`, add `--event-id` |
| 2 | Write `read`, `left`, `closed`, `waited`; add `expired_at`, `holder_bead` | Prefer a recorded row; fall back to today's inference when absent; say which in the finding |
| 3 | `pact plan dispatch`, `pact verify` | Read `dispatched`, `verified` |
| 4 | `cause` on the six row kinds above | Use recorded edges before inferred ones |
| 5 | Structured handoff flags | Report field presence |

At every step a ledger written by an older pact stays fully readable, and
`pact audit` reports how many rows predate each field, in the style of
`chain_untracked`.
