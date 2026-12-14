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

**Status, 2026-12-10 (Phase 1 closure and Phase 2 audit).** Phases 0 to 2 are
merged and released. Phase 1 is **closed** against its definition of done,
with the [acceptance record](#phase-1-acceptance-record) below; the two recount
commits that closed it merged in recount PR #23. Phase 2 is complete except `dispatched`, deferred on purpose.
Phase 3 has not started.

**Status, 2026-12-10 (Phase 3 split).** Phase 3 is split by D20 into 3A, without
dispatch instrumentation, and 3B, only on evidence. 3A is implemented on pact
`feat/phase-3a-advisory-scheduling` and recount `feat/policy-in-force`, not yet
merged or released; its definition of done also needs a real wave and one run
each of Experiments A and B, so Phase 3A (below)
is not complete.

**Status, 2026-12-11 (Phase 3A closed).** Phase 3A is **complete** against its
definition of done; the [closure record](#phase-3a-closure-record) below gives
each criterion, the experiments' results and what they do not show. It is
released in pact 0.23.0 and recount 0.7.0. Phase 3B stays unopened. Phase 4 has
not started: its work is tracked as recount `recount-e16` and pact `pact-bk9`.

**Status, 2026-12-11, evening (Phase 4, first loop).** recount gained the
makespan figure, `recount experiment` and structured recommendations
(`recount-e16`, unreleased, on master). The first policy went through the whole
loop: [chain-first dispatch](policy-chain-first-dispatch.md), L4 on one
workload, promoted to the protocol block by the maintainer. That meets Phase
4's "Done when". Experiment D ran under control and did not support structured
handoffs on that workload ([experiment-d.md](experiment-d.md)). Still open in
Phase 4: a persistence check on an unrelated fleet, seeded faults in the
workload, attribution, and the neutral ledger adapter.

| Phase | Released in | Merged as |
|---|---|---|
| 0 and 1 | recount 0.4.0 | recount PRs #19, #21 |
| 2, recount's side | recount 0.4.1 | recount PR #20; aborted merges and removed worktrees in PR #22 |
| 2 | pact 0.19.0 | pact PR #42 and its predecessors |
| 1, closure | recount 0.5.0, tagged; release workflow did not publish | recount PR #23 |
| 2, audit | pact 0.20.0, tagged; release workflow did not publish | pact PR #43 |
| 3A | pact 0.21.0 to 0.23.0, recount 0.6.0 and 0.7.0 | pact master through `17e6d40`; recount master through `dea0395` |

A development build stamps the version it was cut from, so tell what a row
records by its fields, never by `pact_version` (`docs/reference/audit.md`).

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
| Documentation | Done with the specification: `docs/reference/audit.md` (a refusal does write a row), `docs/reference/plan.md` (why the snapshot holds no files), the study documents. In recount: `format-notes.md` gains the usage section; `friction.md` and `limitations.md` follow the code |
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
| Documentation | `recount/docs/friction.md` (new figures and their limits), `recount/docs/reference/cli.md`, `recount/docs/limitations.md` (git's blind spots) |
| New events | None |
| CLI changes | `recount friction --compare`, `recount graph` |
| Tests | Usage fixture with a multi-line message (must count once); a stall and a non-stall; a scripted git repository with an amend, a missing trailer and no git at all; `--compare` pinned to its key list |
| Dependencies | Phase 0 (R8 before any token code) |
| Risks | Transcript format drift; double counting between a subagent and its parent if R8 finds it; re-touch read as rework |
| Done when | Two runs of one plan compare with one command and every number carries its kind, source and coverage |

**Expected benefit.** Tokens per verified task (R5) and re-touch rate (X9)
exist; Experiments C and E can run on recorded history.

**Status.** **Closed 2026-12-10.** Every row of the table above is implemented
except the execution graph, which is conditionally deferred (below) and was
never a condition of the definition of done.

### Phase 1 acceptance record

Audited 2026-12-10 against recount `master` at 9f981ad, then against
`cc/zen-knuth-fgolc0`. **At 9f981ad the definition of done was not met:**
`friction --compare` carried a value per key and a kind on 4 of its 19 keys,
and no source or coverage on any; the five outcome counts were bare integers.
Two commits close it:

- **9f7afae** — every compared number carries `kind`, `sources` and
  `coverage`; a delta between unlike evidence carries a `caution`; outcome
  counts become figures (`plan.outcome_figures`). Refs `recount-7m4`.
- **4784e2c** — found by dogfooding 9f7afae on recount's own ledger: a tracker
  export committed in August and never updated was read as evidence that
  December's beads were not closed. An export now speaks for a bead only if it
  reaches the bead's first activity; otherwise the close-dependent counts are
  `estimated` and say why.

| Criterion | Evidence (recount tests) |
|---|---|
| Two runs of one plan compare with one command, every number with kind, source and coverage | `tests/pact_018.rs::two_runs_of_one_plan_compare_with_every_number_carrying_its_evidence`; `compare::tests::every_known_number_carries_kind_sources_and_its_coverage` |
| Unknowns stay unknown | `compare::tests::a_sum_with_one_unknown_row_is_unknown_not_partial`; `tokens_without_usage_lines_are_unknown_not_zero` |
| Missing evidence is never zero | `incomplete_transcripts_are_unknown_not_zero`; `a_missing_receipt_is_unknown_never_unread`; no git yields `null` (`progress.rs`) |
| Partial coverage is visible | coverage `o/e` on every figure and in the compare digest; the fixture compare asserts `tool_secs` coverage 0 |
| Observed, derived, estimated and proxy stay distinct | `Kind` in `figure.rs`; `outcome_figures_estimate_what_rests_on_a_missing_record`; re-touch rate is `proxy` (`progress.rs`) |
| No git or no transcripts breaks nothing else | `trailers_files_and_an_amend_are_read_once_each` and the no-git case; dogfood on pact's ledger with no transcripts and a shallow clone |
| Re-touch is never proven rework | `overlap_is_a_fact_and_retouch_a_candidate`; the digest prints "re-touch candidates (not rework)" |
| Parent and subagent tokens are not double-counted | `parent_and_subagent_are_summed_apart_and_each_request_once`; `the_same_transcript_twice_counts_nothing_twice` |
| Stall detection has negative cases | `a_busy_quiet_stretch_is_a_stall_and_a_long_edit_is_not`; `a_long_single_build_is_not_a_stall` |

Verification on `cc/zen-knuth-fgolc0` at 01618a8: `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, 273 tests passed and 0 failed
(4 benchmarks ignored), `scripts/check-docs.sh` clean; `scripts/check-lines.sh` warnings are
the ones `master` already had. Dogfood: on pact's ledger (fresh tracker export)
outcomes stay `derived`; on recount's (stale export) they become `estimated`
with the export's last row named.

### The execution graph: conditionally deferred

Not built, and not a Phase 1 blocker. D4 already fixes what it would be — derived
in memory, never persisted — and the joins it would hold exist today in the
analyses that need them (plan edges for the critical path, the transcript join,
git overlap), each with its own tests. A graph module would be a third copy of
the plan join with no reader. **Reopen** when a second analysis needs a join
the first one built: concretely, dependency-guided attribution (Phase 4) or a
question no single report answers, such as "which waits sat on the critical
path".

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
| Documentation | `docs/reference/cli.md` for the new command and flags (`scripts/check-docs.sh` enforces it); `docs/reference/audit.md`; `docs/how-to/fleet-patterns.md` for the spawner pattern; one protocol sentence at most |
| New events | `dispatched`, `waited`, `read`, `left` |
| CLI changes | `pact plan dispatch`; four optional `pact handoff` flags |
| Tests | `tests/cli.rs` end to end per row; `tests/events_log.rs` for chain integrity, id stability across a forced trim, and an unset environment leaving fields absent; a repeat read writes one row; MCP reads write none; no new high-cardinality OTel attribute |
| Dependencies | Phase 0. `id` before `cause` |
| Risks | Row volume against the 5000-line cap — one recorded run delivered 369 notices, which is why `read` skips them. `PACT_RUN` goes undeclared at first, as `PACT_MODEL` did. `dispatched` is the one explicit step and may be skipped: measure it. Whether `plan dispatch` belongs in pact is still an open question |
| Done when | On a run made with the new pact, dispatch delay, departure and expiry are derived from recorded rows instead of estimated, and `pact audit` prints how many rows carry each new field. Closure still depends on the tracker's export and token figures on the transcript: Phase 2 does not make those exact |

No task closure row and no `pact verify` are in this phase: see D15 and D17.

**Status, audited 2026-12-10.** Released in pact 0.19.0 except two items,
each now an explicit decision:

- **`pact plan dispatch` and the `dispatched` row stay deferred** (`pact-892`).
  The one fleet run on 0.19 (`2026-12-10-p2fleet`) gives no evidence that
  `ready_to_first_observed_activity` misleads: each of its four worker beads'
  first row is that worker's own acquire, within three seconds of the others
  in its wave (pact-59j, gated on pact-r69, five minutes later), and no
  finding needed the spawn decision. recount
  reports that figure, an inference from the bead's first row, and never a
  dispatch delay. **Reopen** when a run shows a bead whose first row is not
  its agent's first act (an orchestrator leasing on a worker's behalf, as in
  `tests/fixtures3/plan/`), or when an experiment needs spawn latency or
  attempts per bead (T4, Q5, R8) as measured rather than estimated.
- **`conflicts` on `merged` is not adopted** (D17, revised). A merge git cannot
  combine is aborted and writes **no** `merged` row, so the field would always
  be 0. A failed attempt is already visible as a merge-mutex hold with no
  `merged` row, which recount reads (`352b80e`). Evidence: one such attempt in
  five on the only run with `merged` rows, a textual conflict on
  `tests/cli.rs` whose contention recount had already reported as a lease
  wait; the collision that cost real runs produced no conflict marker at all
  ([field-runs.md](../field-runs.md)).

The definition of done is met for departure, expiry, waits and reads, and
`pact audit` prints the coverage of every new field — `cause` included since
this audit — over the rows it belongs on. It is not met for dispatch, by the
decision above.

Regression tests for the fleet-run fixes: directory holds credited in
`commit-correlation` (`a_directory_hold_is_credited_with_commits_under_it`,
`…_does_not_cover_a_sibling_sharing_its_name_prefix`); `--wait` retries not a
storm (`refusals_inside_a_waited_window_are_not_a_storm`); bare-repository
limits (`doctor_says_the_logs_cannot_be_committed_from_a_bare_repository_worktree`);
takeover attribution (`takeover_row_keeps_the_takers_bead`); and the unleased
file blind spot, pinned as documented rather than fixed
(`a_commit_to_a_never_leased_path_is_never_flagged`).

recount reads every field that is written, prefers it to its inference, and
says which it used: a `waited` row's `cause` ties it to its acquire before the
time window does; a `stolen` row's `cause` decides a takeover even when the
row it names was trimmed, and a missing one falls back to the expiry written
just before; `read` rows count as read receipts; an aborted merge is not a
landing; transcripts of removed worktrees are recovered from the ledger. The
structured handoff fields are read as presence only (step 5). `holder_bead` is
shown by `recount explain` but not yet used to name the contended bead in a
lease-wait finding.

**Experiment D is ready to run** — protocol, measures and pilot record in
[experiment-d.md](experiment-d.md). recount gained the one figure it lacked,
the handoff as an edge with its receiver's read and first activity
(`plan.handoffs`, 01618a8). The two pilots so far were uncontrolled and support
no finding.

## Phase 3 — Explainable advisory scheduling (pact)

**Goal.** The orchestrator is told what could start next, and why.

**Split, 2026-12-10 (D20).** Phase 3 depended on Phase 2's `dispatched`, which
the Phase 2 audit deferred. Every capability below except an exact in-flight
count is grounded in rows pact already writes, so Phase 3 is two increments:
**3A**, built, and **3B**, which exists only if evidence asks for it.

### Phase 3A — Advisory scheduling without dispatch instrumentation

| Change | Where | Effort | State |
|---|---|---|---|
| `pact plan next` (D16): ready set, order, reasons, `blocked`, `missing`; ranking a pure function | `src/plan.rs` (`rank`, `next`), `src/cli/` | M | Done |
| Read `policy.*` context rows: `concurrency-cap`, `dispatch-max`, `merge-lag-max`, `retry-max`; absent is reported, never defaulted | `src/events.rs` (`Policies`) | S | Done |
| Lease-aware: with `--manifest`, a candidate whose declared files are held goes last, holder named (P5, D19) | `src/plan.rs` | S | Done |
| Concurrency cap (P4) over attempts in flight **estimated from live leases**, stated as an estimate | `src/plan.rs` | S | Done |
| Age thresholds on `plan ready`: `over_dispatch_max`, `over_merge_lag_max` (P3, P6) | `src/plan.rs` | S | Done |
| Name the bead in `doctor`'s fleet-liveness line; `retry budget` check against `policy.retry-max` (P7, P8) | `src/doctor.rs` | S | Done |
| `pact_plan_next` on the read-only MCP server; manifest confined to the repository | `src/mcp.rs` | S | Done |
| recount reports the policy in force, its history and its provenance | recount `src/friction/policy.rs` | S | Done |
| `stalled`: plan beads started, not landed, no live lease, no unmerged branch, with `attempt` against `policy.retry-max` | `src/plan.rs` | S | Done, on `feat/plan-next-stalled` |
| Telemetry joinable to a run and a transcript: `pact.run` / `pact.attempt` on the root span; adopt `TRACEPARENT` (D21) | `src/main.rs`, `src/otel.rs` | S | Done, on `feat/plan-next-stalled` |

| | |
|---|---|
| Documentation | `docs/reference/plan.md`, `docs/reference/cli.md`, `docs/how-to/fleet-patterns.md`, `docs/reference/mcp.md`, `docs/reference/tui.md`; recount `docs/friction.md`, `docs/reference/cli.md` |
| New events | None; policies are `context` rows |
| CLI changes | `pact plan next [--manifest <file>] [--limit N]`; two fields on `plan ready --json`; a `retry budget` doctor check |
| Tests | `rank` table-driven (order, chain, cap, overlap, cycles, absent and invalid policies); `plan next` writes nothing, sweeps no expired lease and answers the same twice; MCP byte-identical with the new tool; doctor names the bead and the retry budget |
| Dependencies | Phase 2's `attempt` and `context` rows. Not `dispatched` |
| Risks | The in-flight estimate misses an agent between spawn and first acquire: its bead is still offered and the cap under-counts. Advice is taken for instruction. A cap set too low costs wall-clock and nobody notices without Experiment A |
| Done when | (1) All of the above merged and released. (2) An orchestrator has run one real wave choosing its spawns from `plan next` and landing them with `merge`, and recount reported that run's policy. (3) Experiments A and B have each been run once under the revised protocol in the study, §14 |

**Status, 2026-12-10, late.** (1) is met for the rows marked Done: merged and
released in pact 0.21.0 and recount 0.6.0 tags (recount's 0.6.0 binaries are not
published: its release build failed installing `musl-tools`). The `stalled` and
telemetry rows are merged to master, unreleased. **(2) is met**: run
`2026-12-10-pvwave` on NicoloBros, five real headless workers spawned from
`plan next` under `concurrency-cap 2`, three verified `pact merge`s, the policy
reported by recount, realised concurrency never above the cap, `stalled` empty
throughout, 204 s and 1.23 USD for five verified tasks
(`docs/plan-next-validation.md` in NicoloBros). It produced no D20 evidence: the
spawn-to-first-lease window was 5–9 s, measured from telemetry. (3) is not met: neither experiment has been run. **Phase 3A is
not complete.**

#### Phase 3A closure record

2026-12-11. Each "Done when" criterion, as it stands:

| Criterion | State | Evidence |
|---|---|---|
| (1) Merged and released | Met | pact 0.23.0, recount 0.7.0; `stalled` and the telemetry join included |
| (2) One real wave chosen from `plan next`, landed with `merge`, policy reported by recount | Met | `2026-12-10-pvwave` on NicoloBros (above); again on every arm-A run below |
| (3) Experiments A and B each run once under the revised protocol | Met, with 5 runs per arm | [experiment-a.md](experiment-a.md), [experiment-b.md](experiment-b.md) |

**What the experiments showed**, on pact-bench `workload-v2` (15 beads: a chain
of 5, 3 sharing a file, 7 independent), every run 15 of 15 verified:

- **B, critical-path dispatch.** `plan next` against oldest-ready-first at cap 2,
  5 runs per arm: median makespan 158.6 s against 193.4 s, ranges not
  overlapping. The dispatch logs show the mechanism: oldest-ready-first ran the
  last three chain beads alone at the end.
- **A, concurrency cap.** Caps 1, 2, 4, 8, 5 runs each: median verified tasks
  per hour 178, 321, 477, 446. Throughput stops rising after 4.

**Scope of those findings. They are not general results.**

- One plan, built to have a dominant chain. B says nothing about plans without
  one: on NicoloBros the two policies chose the same order and the
  [pilot](experiment-b-pilot.md) was inconclusive.
- A's knee is this plan's: it cannot fill more than about four slots after the
  first wave. The study's second plan, wide and independent, was not run.
- One machine, one model (`claude-sonnet-5-5`), one harness, runs of 2 to 5
  minutes, where the cold build and the merge verification weigh more than in
  an hour-long run. At cap 8, eight builds compete for the same CPU.
- The primary metric, first dispatch to last verified merge, was computed by
  the harness (`measure.py`), not by recount, which has no makespan figure yet
  (`recount-e16.1`).
- recount's `peak_concurrency` read cap + 1 in every Experiment A run, because
  it counts the orchestrator's merge-mutex hold (`recount-90g`). From worker
  holds the peak equalled the cap in all 20 runs.
- Tool time and unattributed time were unknown in these exports; no finding
  rests on them.

**Reproducing them.** The workload, the harness at the commit each run used,
and every run's ledger, plan, dispatch log, recount export and derived
measures are in [pact-bench](https://github.com/chussenot/pact-bench) under
`runs/`. With recount `07c294b` or later each experiment is one
`recount experiment` command, given in that directory's README.

**3B stays unopened.** D20's reopening evidence did not appear: no bead's first
row was another agent's act, and no experiment needed spawn latency as a
measurement.

### Phase 3B — Dispatch-dependent scheduling (not scheduled)

| Would add | Needs |
|---|---|
| An exact in-flight count for the cap | `dispatched` |
| Spawn latency; dispatch delay as measured instead of `ready_to_first_observed_activity` | `dispatched` |
| Attempts that were spawned and never acquired | `dispatched` |

Opened only by the evidence listed in D20, which also reopens `pact-892`. Until
then the cost is stated in every `plan next` answer, and an orchestrator that has
each worker acquire as its first act keeps the window to the agent's start-up.

No daemon, no spawning, no reassignment: `plan next` answers a question and
exits.

## Phase 4 — Validated learning loop

**Goal.** A change to how the fleet runs is a recorded experiment with a
recorded result, approved by a person.

| Change | Where | Effort |
|---|---|---|
| Recommendations as structured JSON: finding kinds, evidence, proposed `policy.*` change, validation level | `recount/src/cmd/friction.rs` | M |
| `recount experiment --repo . --id <e>`: group runs by `experiment` and `arm`, compare the metric named in advance and the guardrails | new `recount/src/cmd/experiment.rs` | L |
| Experiment workload: fixed commit, task list, verify command per task, seeded faults | **a separate repository** — the harness stays outside the two tools it evaluates. Exists as pact-bench (`pact-2bn.6`), without seeded faults | L, done except faults |
| Promotion: a human or orchestrator runs `pact context set policy.<name> <value>`; recount never writes | — | — |
| A page per validated policy: the experiment and its numbers | `docs/explanation/studies/` | S each |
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

### Phase 4 preparation (no code)

What exists for Phase 4 before any of the above is built, and what each step
of the loop reads:

| Loop step | Evidence available now | Missing |
|---|---|---|
| 1. Observe | ledger, transcripts, git; SigNoz traces and Claude Code tokens per `agent_id` (D21) | a run where telemetry was on from the first spawn |
| 2. Reconstruct | `recount friction`, per run | runs split by fleet, not by silence: a run today also takes in the orchestrator's interactive work |
| 3. Bottlenecks | findings by category, `plan next`'s `stalled`, age flags; a concurrency curve on one plan (Experiment A) | the same curve on a wide-independent plan |
| 4. Hypothesis | written by hand, in the study | — |
| 5–6. Recommend, validate | `pact context set policy.*` by a person | recommendations as structured JSON |
| 7–8. Compare, record | the workload (pact-bench) and its harness; `friction --compare` for two runs | `recount experiment` over arms (`recount-e16.2`) |
| 9–10. Promote, re-compare | `context` rows keep history and provenance (recount's policy report) | an L4 result |

**First hypothesis on record, level L1–L2.** Across the fleet runs in pact's
ledger, worker execution is short against run wall time: on `2026-12-09` six
workers of 6–9 minutes each ran one after another although peak concurrency
reached 3; on `2026-12-10-p2fleet` four workers finished within eight minutes and
integration took the rest. Mechanism proposed: wall time is bound by the
orchestrator's dispatch and integration, not by agent count. Not attributed (L3):
the runs are not split at fleet boundaries and no run was designed to test it.
It is what Experiment A must be able to falsify, so its arms hold dispatch and
merge procedure fixed and vary only the cap.

**Experiment record.** Each trial is two context rows before the first spawn,
`experiment=<id>` and `arm=<name>`, plus the `policy.*` rows of the arm, so the
ledger alone says which run belongs to which arm. Telemetry adds token cost per
`agent_id` when tracing was on; a run without it reports tokens from transcripts
or as unknown, never estimated from the other arm.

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
| 8 | `plan next` and policy rows (3A); `dispatched` only on evidence (3B, D20) | 3 | pact | M | 6 |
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
  correlation layer (D21), never pact's event model, and never read by
  `plan next` or by recount.
