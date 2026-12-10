---
title: Implementation roadmap — adaptive agent fleet engineering
description: The incremental plan for evolving pact and recount — five phases, with changes per repository, documentation, new events, CLI changes, tests, dependencies, risks and a definition of done for each.
audience: contributors
---

# Implementation roadmap

The plan behind [the study](../adaptive-agent-fleet-engineering.md), section
15. Rows and fields named here are specified in
[event-model.md](event-model.md); metrics in
[metrics-catalog.md](metrics-catalog.md); decisions in
[architecture-decisions.md](architecture-decisions.md).

Baseline: pact 0.18.0, recount 0.3.0. Revised 2026-12-10. The order changed:
recount first learns to read what pact already writes, and pact gains nothing
until that is true.

**Status, 2026-12-10.** Phases 0 to 2 are implemented on branches under review;
none is merged or released. Each phase below says what it left out.

| Phase | Repository | Branch | Base |
|---|---|---|---|
| 0 and 1 | recount | `feat/phase-1-execution-intelligence` | `master` |
| 2, recount's side | recount | `feat/phase-2-read-recorded-rows` | the Phase 1 branch |
| 2 | pact | `feat/phase-2-coordination-instrumentation` | `master` |

No released binary writes or reads the Phase 2 fields yet: pact 0.18.0 and
recount 0.3.0 are the latest releases, and the versions that carry this work
are cut after the merges.

## Shape of the plan

| Maturity | Means | Phases |
|---|---|---|
| Observable | What happened can be reconstructed | 0, 2 |
| Measurable | Patterns can be tied to outcomes | 1 |
| Adaptive | Validated evidence changes how the fleet is run | 3, 4 |

- **Phase 0 touches recount only**, plus documentation.
- **Phases 1 and 2 are independent** and can run in parallel after Phase 0.
- **Each phase ships value alone.**
- **Expected benefits are hypotheses.** Each names the metric that would show
  it; none is claimed.
- Effort: **S** up to a day, **M** a few days, **L** a week or more.

## Phase 0 — Baseline and evidence integrity

**Goal.** recount correctly reconstructs what pact 0.18 records, and the
semantics later phases depend on are written down.

The full specification, task by task, is
[phase-0-implementation-spec.md](phase-0-implementation-spec.md). In summary:

| | |
|---|---|
| pact changes | **None in code** |
| recount changes | Tasks R1–R9: a fixture written by the real 0.18 binary with a hand-written `truth.json`; an evidence contract on every figure (kind, sources, coverage, limitations); closure coverage; retention state; `dispatch-delay` renamed `ready_to_first_observed_activity`; merges, verdicts and verify time from the `merged` row; `reclaimed`, expiry and refusal detail in hold reconstruction; plan `additions`; `context` rows; closes from the tracker's export; `explain` showing what a row states; usage fields characterized |
| Documentation | Done with the specification: `docs/audit.md` (a refusal does write a row), `docs/plan.md` (why the snapshot holds no files), the study documents. In recount: `format-notes.md` gains the usage section; `friction.md` and `limitations.md` follow the code |
| New events | None |
| CLI changes | None |
| Tests | The 0.18 fixture end to end; three ledger eras; older fixtures unchanged |
| Dependencies | None |
| Risks | The fixture is generated, not harvested: no ledger found on disk holds a `merged` row. The tracker export is absent in many repositories. Usage semantics rest on one transcript until R8 checks a corpus |
| Done when | The acceptance table in the specification passes; an older ledger's report is unchanged apart from added `null` fields; no pact source file changed |

## Phase 1 — Execution intelligence (recount)

**Goal.** Time, tokens and re-work candidates are measured, with their
provenance, and two runs can be compared.

| Change | Where | Effort |
|---|---|---|
| Token accounting per session and model, with the deduplication and subagent rules R8 established; **blocked until R8 answers them**; coverage printed | `recount/src/activity.rs` | M |
| Time accounting stated once: tool time, waiting-in-tool time, unattributed time; `turn_duration` used only as R8 characterized it | `recount/src/friction/transcript.rs` | S |
| Per-task outcome in `BeadRow`: `verified-merged`, `merged-unverified`, `closed-unmerged`, `abandoned`, `open` | `recount/src/friction/plan.rs` | S |
| Progress signal per attempt: commits in the hold's `head` range, files written, test runs seen in the transcript | new `recount/src/friction/progress.rs` | M |
| Stall detector, retrospective, with a healthy long edit as the negative case | same | M |
| Git as optional evidence: file overlap, concurrent overlap, re-touch candidates (D18) | new `recount/src/git.rs` | M |
| `recount friction --compare <a.json> <b.json>` over `--json` exports, on a fixed list of metric keys | `recount/src/cmd/friction.rs` | M |
| Evidence provenance on every figure: measured / estimated / proxy, its source, its coverage | `recount/src/friction/mod.rs` | S |
| Execution graph as an internal model; `recount graph --json` | new `recount/src/graph.rs` | L — start when a second analysis needs the join the first built |

| | |
|---|---|
| pact changes | None |
| Documentation | `recount/docs/friction.md` (new figures and their limits), `recount/docs/cli.md`, `recount/docs/limitations.md` (git's blind spots) |
| New events | None |
| CLI changes | `recount friction --compare`, `recount graph` |
| Tests | Usage fixture with a multi-line message (must count once); a stall and a non-stall; a scripted git repository with an amend, a missing trailer and no git at all; `--compare` pinned to its key list |
| Dependencies | Phase 0 (R8 before any token code) |
| Risks | Transcript format drift; double counting between a subagent and its parent if R8 finds it; re-touch read as rework |
| Done when | Two runs of one plan compare with one command and every number carries its kind, source and coverage |

**Expected benefit.** Tokens per verified task (R5) and re-touch rate (X9)
exist; Experiments C and E can run on recorded history.

**Status.** Implemented except the execution graph, which by its own condition
waits for a second analysis that needs it.

## Phase 2 — Coordination instrumentation (pact)

**Goal.** Identity is durable, and the facts recount still has to infer are
recorded as by-products.

| Change | Where | Effort |
|---|---|---|
| Stamp `id` (D12), `run` (`PACT_RUN`), `attempt` (`PACT_ATTEMPT`) | `src/events.rs` (`Event`, `stamp_context`), `src/harness.rs` | S |
| `left` row on `lease release --all` | `src/lease/release.rs` | S |
| `read` row on `msg read` / `msg thread`, once per agent and message, never for watch notices | `src/msg.rs`, `src/cli/commands/msg.rs` | S |
| `waited` row at the end of `acquire --wait` | `src/lease/lifecycle.rs` | S |
| `expired_at` on `expired`; `holder_bead` on `refused` | `src/lease/` | S |
| `verify_command`, `head`, `conflicts` on `merged` (D17) | `src/merge.rs` | S |
| `pact plan dispatch <bead> --to <agent>` → `dispatched` | `src/plan.rs`, `src/cli/commands/plan.rs` | M |
| `cause` on the rows where the writer knows it | call sites | M |
| Structured handoff flags | `src/cli/commands/handoff.rs`, `src/msg.rs` (`Record`) | S |
| Audit: rows predating each field; coverage of `dispatched` and `left` | `src/audit/summary.rs` | S |

recount, in step: prefer each recorded row, keep the inference as the
fallback, print which one a finding used; `--event-id`.

| | |
|---|---|
| Documentation | `docs/cli.md` for the new command and flags (`scripts/check-docs.sh` enforces it); `docs/audit.md`; `docs/fleet-patterns.md` for the spawner pattern; one protocol sentence at most |
| New events | `dispatched`, `waited`, `read`, `left` |
| CLI changes | `pact plan dispatch`; four optional `pact handoff` flags |
| Tests | `tests/cli.rs` end to end per row; `tests/events_log.rs` for chain integrity, id stability across a forced trim, and an unset environment leaving fields absent; a repeat read writes one row; MCP reads write none; no new high-cardinality OTel attribute |
| Dependencies | Phase 0. `id` before `cause` |
| Risks | Row volume against the 5000-line cap — one recorded run delivered 369 notices, which is why `read` skips them. `PACT_RUN` goes undeclared at first, as `PACT_MODEL` did. `dispatched` is the one explicit step and may be skipped: measure it. Whether `plan dispatch` belongs in pact is still an open question |
| Done when | On a run made with the new pact, dispatch delay, departure and expiry are derived from recorded rows instead of estimated, and `pact audit` prints how many rows carry each new field. Closure still depends on the tracker's export and token figures on the transcript: Phase 2 does not make those exact |

No task closure row and no `pact verify` are in this phase: see D15 and D17.

**Status.** Implemented except two items:

- **`pact plan dispatch` and the `dispatched` row are deferred** (`pact-892`).
  Whether dispatch belongs in pact is the open question above, and the first
  real run on the new pact should show whether the inference is good enough.
  Until a `dispatched` row exists, recount reports
  `ready_to_first_observed_activity`, an inference from the bead's first row,
  and never a dispatch delay. The "done when" above is therefore met for
  departure and expiry, not for dispatch.
- **`conflicts` on `merged`** (D17) is not written. `verify_command` and `head`
  are.

recount reads every field that is written, prefers it to its inference, and
reads `cause` where the writer records one (step 4 of the event model's
migration) and the structured handoff fields as presence only (step 5).

## Phase 3 — Explainable advisory scheduling (pact)

**Goal.** The orchestrator is told what could start next, and why.

| Change | Where | Effort |
|---|---|---|
| `pact plan next` as specified in D16: ready set, dependency-aware order, reasons, missing information | `src/plan.rs`, `src/cli/commands/plan.rs` | M |
| Read `policy.*` context rows: `concurrency-cap`, `dispatch-max`, `merge-lag-max`, `retry-max` | `src/events.rs` | S |
| Lease-aware: with `--manifest`, mark candidates whose declared files are held (D19) | `src/plan.rs` | S |
| Age thresholds on `plan ready`'s unmerged list | `src/plan.rs` | S |
| Name the bead in `doctor`'s fleet-liveness line; flag attempts over `policy.retry-max` | `src/doctor.rs` | S |
| Expose `plan next` over the read-only MCP server | `src/mcp.rs` | S |

| | |
|---|---|
| recount changes | Read `policy.*` rows so a report states the policy in force |
| Documentation | `docs/plan.md`, `docs/cli.md`, `docs/fleet-patterns.md` |
| New events | None; policies are `context` rows |
| CLI changes | `pact plan next` |
| Tests | Ranking as a pure function, table-driven; no mutation — no `.pact/` created, no lease swept; without a manifest the output says overlap is unknown |
| Dependencies | Phase 2 (`dispatched`, to count attempts in flight) |
| Risks | A cap set too low costs wall-clock and nobody notices without Experiment A. Advice is taken for instruction |
| Done when | An orchestrator can run a wave with `plan next`, `plan dispatch` and `merge` alone, and Experiments A and B have each been run once |

No daemon, no spawning, no reassignment: `plan next` answers a question and
exits.

## Phase 4 — Validated learning loop

**Goal.** A change to how the fleet runs is a recorded experiment with a
recorded result, approved by a person.

| Change | Where | Effort |
|---|---|---|
| Recommendations as structured JSON: finding kinds, evidence, proposed `policy.*` change, validation level | `recount/src/cmd/friction.rs` | M |
| `recount experiment --repo . --id <e>`: group runs by `experiment` and `arm`, compare the metric named in advance and the guardrails | new `recount/src/cmd/experiment.rs` | L |
| Experiment workload: fixed commit, task list, verify command per task, seeded faults | **a separate repository** — the harness stays outside the two tools it evaluates | L |
| Promotion: a human or orchestrator runs `pact context set policy.<name> <value>`; recount never writes | — | — |
| A page per validated policy: the experiment and its numbers | `docs/studies/` | S each |
| Dependency-guided attribution over the graph | `recount/src/graph.rs` | L — after Experiment F's harness exists |
| Neutral ledger adapter | `recount/src/` | M — when a second runtime exists |

| | |
|---|---|
| pact changes | None beyond what Phase 3 reads |
| New events | None; `experiment` and `arm` are context rows |
| CLI changes | `recount experiment` |
| Tests | Ten small runs in two arms with one known difference and one known null: the command finds the first and not the second |
| Dependencies | Phases 1–3 |
| Risks | Cost of repeated runs; small samples over-read — the command refuses to state level 4 below its run count |
| Done when | One policy has gone from a recommendation to a recorded trial to a documented level-4 result, in either direction. A refuted recommendation counts |

## Priorities

| Rank | Item | Phase | Repo | Effort | Depends on |
|---|---|---|---|---|---|
| 1 | Fixture and reader coverage (R1) | 0 | recount | S | — |
| 2 | Merges, verdicts, verification from `merged` (R2, R3) | 0 | recount | S | 1 |
| 3 | Hold endings, additions, context, closure (R4–R6) | 0 | recount | S each | 1 |
| 4 | Usage characterization (R8) | 0 | recount | S | — |
| 5 | Token accounting; `--compare` | 1 | recount | M | 4 |
| 6 | `id`, `run`, `attempt` | 2 | pact | S | — |
| 7 | `left`, `read`, `waited`, `expired_at`, merge provenance | 2 | pact | M | 6 |
| 8 | `dispatched`, then `plan next` | 2–3 | pact | M | 6 |
| 9 | Git evidence; progress and stall | 1 | recount | M | 2 |
| 10 | Execution graph, explicit | 1 | recount | L | 9 |
| 11 | Structured handoff | 2 | pact | S | Experiment D |
| 12 | `recount experiment` | 4 | recount | L | 5, 8 |
| 13 | Attribution; neutral ledger adapter | 4 | recount | L | 10 |

## What not to build

- A daemon, a server, or a background watcher in either tool.
- A database or a persistent index.
- A scheduler that spawns or stops agents.
- A model call inside either binary.
- A per-agent score.
- A voluntary heartbeat.
- A `closed` row, a `verified` row, or a `pact verify` command.
- File lists in the plan snapshot.
- A third transcript connector before a second harness is in real use.
- A neutral ledger format before a second coordination runtime exists.
- An OpenTelemetry pipeline. OpenTelemetry is a cross-check for R8 and a
  possible export target later, never pact's event model.
