---
title: Implementation roadmap — adaptive agent fleet engineering
description: The incremental plan for evolving pact and recount — five phases with concrete changes per repository, new event types, CLI changes, tests, dependencies, risks, expected benefits and a definition of done for each.
audience: contributors
---

# Implementation roadmap

The plan behind [the study](../adaptive-agent-fleet-engineering.md), section
15. Rows and fields named here are specified in
[event-model.md](event-model.md); metrics in
[metrics-catalog.md](metrics-catalog.md).

Nothing here is implemented. Baseline: pact 0.18.0, recount 0.3.0.

## Shape of the plan

- **Phases 1 and 2 are independent** and can run in parallel after Phase 0.
- **Each phase ships value alone.** No phase exists only to enable the next.
- **Expected benefits are hypotheses.** Each names the metric that would show
  it; none is claimed.
- Effort: **S** up to a day, **M** a few days, **L** a week or more, for one
  contributor who knows the codebase.

## Phase 0 — Baseline and identity

**Goal.** recount reads everything pact already writes; every new row can be
referenced and grouped.

### recount

| Change | Where | Effort |
|---|---|---|
| Deserialize `merged`, `merge_commits`, `verdict`, `verify_secs`, `head`, `content_hash`, `context_key`, `context_value`, `holder_remaining_secs` | `recount/src/pact_events.rs` (`Row`, `Event`) | S |
| Date a merge from the `merged` row; keep the merge-mutex note as the fallback and say which was used | `recount/src/friction/plan.rs` | S |
| Read the plan's `additions`; stop reporting recorded late work as unplanned | `recount/src/pact_plan.rs` | S |
| Read `context` rows: `fleet-state paused` excluded from dispatch delay; `commit-policy` shown in the report header | `recount/src/friction/` | S |
| Recognise `reclaimed` as a recovery, distinct from `stolen` | `recount/src/friction/ledger.rs` | S |
| Read `id`, `run`, `attempt`; `--event-id` beside `--event-line`; split runs on `run` when present, on the silence gap otherwise | `recount/src/pact_events.rs`, `recount/src/cmd/explain.rs`, `recount/src/friction/mod.rs` | S |

### pact

| Change | Where | Effort |
|---|---|---|
| Stamp `id`, `run` (`PACT_RUN`), `attempt` (`PACT_ATTEMPT`) | `src/events.rs` (`Event`, `stamp_context`), `src/harness.rs` | S |
| Count rows predating each, in the audit summary | `src/audit/summary.rs` | S |
| Show the three in `pact whoami`; document the spawner pattern | `src/cli/commands/whoami.rs`, `docs/fleet-patterns.md` | S |
| Correct the "conflicts write no event" paragraph | `docs/audit.md` | S |

**Events.** No new kinds. Three new fields.
**CLI.** recount: `--event-id`. pact: none.
**Tests.** A fixture ledger written by 0.18 with `merged` rows
(`recount/tests/fixtures3/`); a both-eras test for `id` in the style of
`the_real_ledger_carries_both_eras`; pact `tests/events_log.rs` for stamping
and for an unset environment leaving the fields absent.
**Dependencies.** None.
**Risks.** `PACT_RUN` goes undeclared, as `PACT_MODEL` did at first. The
fallback covers it.
**Expected benefit.** Verified-landed (T2) and integration success (Q2) become
measurable on existing ledgers; merge lag stops depending on parsing a note.
**Done when** recount's friction report on pact's own committed ledger uses
`merged` rows for every merge that has one, the benchmark budget is unchanged,
and a 0.18-written ledger and a new one both parse with zero failures.

## Phase 1 — Execution intelligence (recount)

**Goal.** Cost, progress and rework are measured; runs can be compared.

| Change | Where | Effort |
|---|---|---|
| Token accounting: characterize `message.usage` in `format-notes.md` first, then read it | `recount/docs/format-notes.md`, `recount/src/activity.rs` | M |
| Characterize `turn_duration.durationMs`; use it only if its span is established | `recount/docs/format-notes.md` | S |
| Progress signal per attempt: commits in the hold's `head` range, files written, verifications | new `recount/src/friction/progress.rs` | M |
| Stall detector, retrospective: quiet tool activity or repeated failing calls with no progress signal | same | M |
| Rework from git: lines re-touched by a later attempt; commits after a `closed` | new `recount/src/git.rs`, behind a decision (study, open question 6) | M |
| `recount friction --compare <a.json> <b.json>` over `--json` exports, keyed by metric | `recount/src/cmd/friction.rs` | M |
| Per-task outcome (`verified-merged`, …) in `BeadRow` | `recount/src/friction/plan.rs` | S |
| Execution graph as an internal model; `recount graph --json` | new `recount/src/graph.rs` | L — start when the second analysis needs the join the first built |
| Every finding states measured / estimated / proxy and its coverage | `recount/src/friction/mod.rs` | S |

**Events.** None.
**CLI.** `recount friction --compare`, `recount graph`.
**Tests.** Fixture transcripts with usage; a stall fixture and a healthy long
single-file edit that must *not* fire; a compare test pinned to a fixed list of
metric keys, as `pact audit --compare`'s `COMPARED` is.
**Dependencies.** Phase 0. Reading git is a new input for recount and needs the
maintainer's decision.
**Risks.** The usage field's shape is unverified; the transcript format drifts.
Graph refactor churn — hence its trigger.
**Expected benefit.** Tokens per verified task (R5) and rework rate (X9)
exist; Experiments C and E can run on recorded history.
**Done when** two runs of the same plan can be compared with one command and
every number in the output carries its kind and coverage.

## Phase 2 — Coordination intelligence (pact)

**Goal.** Six inferences become records.

| Change | Where | Effort |
|---|---|---|
| `read` row on `msg read` / `msg thread` | `src/msg.rs`, `src/cli/commands/msg.rs` | S |
| `left` row on `lease release --all` | `src/lease/release.rs` | S |
| `closed` row on every `pact handoff` | `src/cli/commands/handoff.rs` | S |
| `waited` row at the end of `acquire --wait` | `src/lease/lifecycle.rs` | S |
| `expired_at` on `expired`; `holder_bead` on `refused` | `src/lease/context_stamp.rs`, `src/lease/lifecycle.rs` | S |
| `pact plan dispatch <bead> --to <agent>` → `dispatched` | `src/plan.rs`, `src/cli/commands/plan.rs` | M |
| `pact verify [--bead] -- <cmd>` → `verified` | new `src/verify.rs`, reusing `src/merge.rs`'s verify runner | M |
| `conflicts` on `merged` | `src/merge.rs` | S |
| `cause` on the rows where the writer knows it | call sites | M |
| Structured handoff flags | `src/cli/commands/handoff.rs`, `src/msg.rs` (`Record`) | S |
| Audit: coverage lines for each new row, in the style of handoff coverage | `src/audit/summary.rs` | S |
| Protocol block: one sentence each for `verify`, and for `handoff` on leaf beads | `src/agents_md.rs` | S |

recount, in step: prefer each recorded row, keep today's inference as the
fallback, and print which one a finding used.

**Events.** `read`, `left`, `closed`, `waited`, `dispatched`, `verified`.
**CLI.** `pact plan dispatch`, `pact verify`; four `pact handoff` flags. Each
must be added to `docs/cli.md` — `scripts/check-docs.sh` enforces it.
**Tests.** `tests/cli.rs` end to end for each row; `tests/events_log.rs` for
chain integrity with the new kinds; a repeat `msg read` writes one row, not
two; MCP reads write none (`tests/mcp.rs`); the OTel exporter is given no new
high-cardinality attribute.
**Dependencies.** Phase 0 for `id` (needed by `cause`).
**Risks.** Row volume against the 5000-line cap: `read` rows scale with
messages, and one run produced 369 deliveries. Write a `read` only for
authored mail and handoff threads, never for watch notices. `dispatched` and
`verify` are explicit steps and may be skipped; measure it.
**Expected benefit.** Dispatch delay and bead close become measured;
`*-after-exit` findings become confirmed; read latency is available on every
repository instead of one in eight.
**Done when** `recount friction` on a run made with the new pact reports zero
findings whose duration is "estimated" for dispatch delay, close time or
expiry, and `pact audit` prints compliance for `dispatched`, `closed` and
`verified`.

## Phase 3 — Advisory policies (pact)

**Goal.** The orchestrator is told what to start next, and why.

| Change | Where | Effort |
|---|---|---|
| `pact plan next`: the ready list ranked by critical path, then age; bounded by `policy.concurrency-cap`; each line prints its reason | `src/plan.rs`, `src/cli/commands/plan.rs` | M |
| Read `policy.*` context rows | `src/events.rs` (`active_context`) | S |
| File-overlap check against live holds at dispatch time | `src/plan.rs` — needs `files` kept in the snapshot, which today stores none | M |
| Age thresholds on `plan ready`'s unmerged list (`policy.merge-lag-max`) | `src/plan.rs` | S |
| Name the bead in `doctor`'s fleet-liveness line; flag attempts over `policy.retry-max` | `src/doctor.rs` | S |
| Lead a refusal with the exact `--wait` command | `src/lease/lifecycle.rs` | S |
| Expose `plan next` over the read-only MCP server | `src/mcp.rs` | S |

**Events.** None; `policy.*` are `context` rows.
**CLI.** `pact plan next`.
**Tests.** Ranking is a pure function of a snapshot and a ledger: table-driven
unit tests. `plan next` must be read-only — the existing invariant "a question
must not mutate" gets a test that it creates no `.pact/` and sweeps no lease.
**Dependencies.** Phase 2 (`dispatched`, to count active attempts).
**Risks.** Keeping `files` in the snapshot reverses a choice `docs/plan.md`
states ("no files"). Decide explicitly, or drop that policy. A cap that is too
low costs wall-clock and nobody notices without Experiment A.
**Expected benefit.** Lower dispatch delay (22 beads waited ten minutes or more
on one recorded run) and shorter critical path. Measured by Experiment B.
**Done when** an orchestrator can run a wave using only `plan next`, `plan
dispatch` and `merge`, and Experiments A and B have each been run once.

## Phase 4 — Learning loop

**Goal.** A change to how the fleet runs is a recorded experiment with a
recorded result.

| Change | Where | Effort |
|---|---|---|
| Recommendations as structured JSON: finding kinds, evidence, proposed `policy.*` change, validation level | `recount/src/cmd/friction.rs` | M |
| `recount experiment --repo . --id <e>`: group runs by `experiment` and `arm`, compare the declared metric and the guardrails, report intervals and run counts | new `recount/src/cmd/experiment.rs` | L |
| Experiment workload: fixed commit, task list, verify command per task, seeded faults | extend `scripts/fleet-sim.sh` and `scripts/chaos.sh`, or a separate repository | L |
| Dependency-guided attribution over the graph | `recount/src/graph.rs` | L — after Experiment F's harness exists |
| A page recording each validated policy, its experiment and its numbers | `docs/studies/` | S per policy |
| Neutral ledger adapter | `recount/src/` | M — when a second runtime exists |

**Events.** None; `experiment` and `arm` are context rows.
**CLI.** `recount experiment`.
**Tests.** A fixture of ten small runs in two arms with a known difference and
a known null; the command must find the first and not the second.
**Dependencies.** Phases 1–3.
**Risks.** Cost of repeated runs. Overreading small samples — the command
refuses to state level 4 below its run-count threshold.
**Expected benefit.** The first default changed on evidence from a controlled
comparison rather than a retrospective.
**Done when** one policy has gone from a recount recommendation to a recorded
trial to a documented level-4 result, in either direction. A refuted
recommendation counts.

## Priorities

| Rank | Item | Phase | Repo | Effort | Value | Depends on |
|---|---|---|---|---|---|---|
| 1 | Read `merged`, `reclaimed`, `additions`, `context` | 0 | recount | S | High | — |
| 2 | `id`, `run`, `attempt` | 0 | both | S | High (enabler) | — |
| 3 | `read`, `left`, `closed`, `waited`, `expired_at` | 2 | both | M | High | 2 |
| 4 | Token accounting, `--compare` | 1 | recount | M | High | 1 |
| 5 | `dispatched`, `plan next` | 2–3 | pact | M | High | 2 |
| 6 | `verified`, `pact verify` | 2 | pact | S | Medium | 2 |
| 7 | Progress and stall, retrospective | 1 | recount | M | Medium | 4 |
| 8 | Execution graph, explicit | 1 | recount | L | Medium | 7 |
| 9 | Structured handoff | 2 | pact | S | Unknown until Experiment D | 3 |
| 10 | Rework from git | 1 | recount | M | Medium | decision |
| 11 | `recount experiment` | 4 | recount | L | High, late | 4, 5 |
| 12 | Attribution | 4 | recount | L | Unknown until Experiment F | 8 |
| 13 | Neutral ledger adapter | 4 | recount | M | Low today | a second runtime |

## What not to build

- A daemon, a server, or a background watcher in either tool.
- A database or a persistent index.
- A scheduler that spawns or stops agents.
- A model call inside either binary.
- A per-agent score.
- A voluntary heartbeat.
- A third transcript connector before a second harness is in real use.
