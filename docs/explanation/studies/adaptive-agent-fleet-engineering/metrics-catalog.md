---
title: Metrics catalog — adaptive agent fleet engineering
description: Every proposed fleet metric with its definition, formula, required events, aggregation level, whether it is measured or estimated, and how it can mislead.
audience: contributors
---

# Metrics catalog

The reference for [the study](../adaptive-agent-fleet-engineering.md), section
9. Row names such as `dispatched` and `verified` are defined in
[event-model.md](event-model.md).

## Conventions

- The **Kind** column uses the evidence taxonomy of the
  [Phase 0 evidence contract](phase-0-implementation-spec.md#evidence-contract):
  **O** observed — stated by a source. **D** derived — calculated from
  observed facts only. **E** estimated — at least one input is inferred.
  **P** proxy — a related signal stands in for the fact of interest. A metric
  takes the weakest kind among its inputs, so a **D** here becomes **E**
  whenever one input is an estimate — most often the close.
- **Status**: *now* (computable from pact 0.18 + recount 0.3 output), *reader*
  (data is on disk, recount does not read it yet), *new* (needs a proposed
  row). The column is the 2026-12-10 baseline and is kept as written. Since
  then pact 0.19.0 writes every Phase 2 row except `dispatched` and recount
  0.4.1 reads them, so a *new* metric that needs only `waited`, `read`, `left`,
  `expired_at`, `holder_bead`, `cause`, `id`, `run` or `attempt` is computable
  on a run made with them. Metrics that need `dispatched` (T4 measured, Q5,
  R8) stay estimated or absent: see D11.
- Aggregation is **run** or **task** unless stated. No metric here is defined
  per agent for the purpose of comparison between agents.
- Every metric is reported with its **coverage**: over how many of the
  eligible items it could be computed. An unknown is `null`, never zero.
- Token metrics follow the usage schema in the
  [Phase 0 specification](phase-0-implementation-spec.md#6-usage-schema). No
  metric converts tokens to money without a dated price table from the user.
- A *task* is a bead. An *attempt* is one try at it. `outcome(task)` is one of
  `verified-merged`, `merged-unverified`, `closed-unmerged`, `abandoned`,
  `open`.

## Fleet throughput

| Metric | Definition | Formula | Requires | Kind | Status | Limits | How it misleads |
|---|---|---|---|---|---|---|---|
| T1 Tasks landed | Tasks with a landing merge in the run | `count(task: merged.verdict ∈ {verified, landed-on-red, unverified, already-up-to-date})` | `merged` | D | reader | Invisible if merged without `pact merge` | Counts tasks of any size equally |
| T2 Verified tasks landed | Tasks landed with their merge verified | `count(task: merged.verdict = verified)` | `merged` | D | reader | "Verified" means the verify command passed, nothing more | A weak oracle inflates it |
| T3 Verified throughput | T2 per wall-clock hour | `T2 / run.wall_secs × 3600` | `merged`, run bounds | D | reader | Run bounds come from a silence gap unless `run` is declared | Rewards many small tasks; compare only on the same plan |
| T4 Task lead time | Dispatch to landing | `merged.at − dispatched.at` | `dispatched`, `merged` | D (E without `dispatched`, from the first lease row) | new | Lease-late agents shorten the estimate | Includes queueing the agent did not cause |
| T5 Critical-path duration | Span of the bead critical path | `last_available − first_start` along `PlanReport::critical_path` | plan edges, handoffs, merges | E | now | Blind to concurrency caps and unwritten dependencies | A long path may be a planning choice |
| T6 Run wall-clock | First to last row of a run | `run.end − run.start` | ledger | D | now | Includes fleet pauses unless `fleet-state` is read | Longer is not worse if more landed |

## Coordination efficiency

| Metric | Definition | Formula | Requires | Kind | Status | Limits | How it misleads |
|---|---|---|---|---|---|---|---|
| C1 Lease-wait time | Seconds agents spent refused before acquiring | `Σ waited.wait_secs` (today: refusal → acquire pairs) | `refused`, `acquired`; `waited` | D | now | A wait abandoned for other work is not a wait | Zero waits can mean a serialized plan, not a good one |
| C2 Blocked share | C1 over attempt time | `C1 / Σ attempt span` | as C1, attempts | D, bounded | new | Attempt span is first-to-last row, an upper bound on work | Small when spans are long for other reasons |
| C3 Ready-to-first-observed-activity | Ready time to the first ledger row naming the bead | `first row with the bead − ready` | plan, `merged`; `dispatched` turns it into a true dispatch delay | D; **not a dispatch delay** until `dispatched` exists | now (recount 0.3 calls it `dispatch-delay`) | `ready` depends on recorded dependencies only; an agent that leases late lengthens it | Read as how long the orchestrator took. It says what was late, never why (`recount/docs/friction.md`) |
| C4 Merge lag | Tracker close (else last release) to landing | `merged.at − close` | `merged`, tracker export | D | reader | A merge outside the mutex is invisible | Deliberate batching looks like lag |
| C5 Merge-queue time | Time waiting on the merge mutex | `Σ waited.wait_secs where path is the mutex key` | `waited` | D | new | — | Bounded below by `verify_secs`; not fixable by agents |
| C6 Handoff coverage | Closed tasks with dependents that left a handoff | `handed_off / with_dependents` | exists (`HandoffCoverage`) | D | now | Says nothing about content | 100% of empty handoffs |
| C7 Handoff read rate | Handoffs read by the inheritor before starting | `count(read on bead thread before first row of dependent) / handoffs` | `read` | D | new (0.18 reports local reads as `HandoffReads`) | Reading is not using | — |
| C8 Read latency | Send to read | `read.at − message.at` | `read` | D | new (now, where `.pact/read/` is committed) | Coverage is the headline, not the median | A fast read of an ignored message |
| C9 Dead-letter rate | Messages sent after the recipient left | `count(message.at > left.at of recipient) / messages` | `left` | D (E today) | new | An agent may resume after `left` | Mostly counts watch notices; split by kind |
| C10 Message follow-up lift | Recipient state change after a read, above base rate | `P(change in window | read) − P(change in window | no message)` | `read`, ledger | P | new | Correlation; messages are sent when change is imminent | Read as causation |
| C11 Duplicate discovery | Two attempts reading the same unwritten file close in time | `count(concurrent-discovery findings)` | keyed transcripts | P | now | Legitimate for shared interfaces | — |
| C12 Coordination overhead ratio | Waiting, queueing and ready-to-activity time over agent-time | `(C1 + C5 + Σ C3) / run agent-time` | above | weakest of its parts | new | Agent-time is a bound | Drops when agents idle for other reasons; always print the parts |

## Execution efficiency

| Metric | Definition | Formula | Requires | Kind | Status | Limits | How it misleads |
|---|---|---|---|---|---|---|---|
| X1 Tool failure rate | Failed tool results over results | `failed_calls / (calls − calls_without_result)` | transcript | D | now | Claude Code only | A failing test run *is* the work in TDD |
| X2 Blind-retry count | Same call failing again with no write between | `count(blind-retry)` | transcript | P | now | A transient failure is a valid reason | — |
| X3 Repeated-action rate | Identical call keys repeated without an intervening write | `repeated calls / calls` | transcript | P | now (as findings) | Verification repeats legitimately | Penalizes care |
| X4 Observable tool time | Union of call→result intervals | `Timing::tool_secs` | transcript | D | now | Harness-side wall time | Long builds dominate |
| X5 Unattributed time | Active span minus tool time | `Timing::unattributed_secs` | transcript | D, as a difference | now | **Not reasoning time, not idle time** | Any label put on it |
| X6 Waiting-in-tool time | Tool time in `--wait` or `sleep` | `Timing::waiting_tool_secs` | transcript | D | now | Only recognises two spellings | — |
| X7 Compaction count | Compaction boundaries per session | `Timing::compactions` | transcript | D | now | — | Long productive sessions compact too |
| X8 Rediscovery after compaction | Files re-read unchanged after a boundary | `count(reread-after-compaction)` | transcript | P | now | — | Some re-reading is correct |
| X9 Re-touch rate | Files changed again by a later attempt in the run | `files re-touched by a different attempt / files changed` | git (optional), trailers, `attempt` | P | new | Refactors and planned iteration look like rework | Low when nothing was reviewed |
| X10 Tokens after first stall signal | Share of a failed attempt's tokens spent after the first stall signal | `tokens after signal / tokens` (Li et al.) | usage, stall signal, outcome | P | new | Defined for failed attempts only | Depends entirely on the signal's precision |
| X11 Commit cadence | Commits under held paths per hour of hold | `commits in head range / hold hours` | `head`, trailers | D | reader | Policy-dependent (`commit-policy`) | **Never a target**: trivially gamed |

## Quality

| Metric | Definition | Formula | Requires | Kind | Status | Limits | How it misleads |
|---|---|---|---|---|---|---|---|
| Q1 First-pass verification rate | Tasks whose first verification passed | `count(task whose first merged row has verdict verified) / count(task with any merged row)` | `merged` | D | reader / new | Oracle strength | High with no tests |
| Q2 Integration success rate | Merges that landed without revert | `count(verdict ∈ landed) / count(merged rows)` | `merged` | D | reader | — | `landed-on-red` counts as landed by design |
| Q3 Regression rate | Merges reverted because they added a failure | `count(verdict = reverted) / count(merged rows)` | `merged` | D | reader | Only what `--verify` checks | — |
| Q4 Reopen rate | Closed tasks with more work after close | `count(attempt > 1 or a status change after the close) / count(closed)` | tracker export, `attempt` | D | new | Follow-up polish counts | — |
| Q5 Failed completion attempts | Attempts that ended without a landing | `count(attempt with no merged) / attempts` | `dispatched`, `merged` | D | new | An attempt superseded on purpose counts | — |
| Q6 Unverified landings | Tasks landed with no verification | `count(verdict = unverified) / T1` | `merged` | D | reader | — | — |
| Q7 Unplanned work share | Tasks with rows that the plan does not name | `unplanned / tasks seen` | plan, `additions` | D | reader | recount 0.3 does not read `additions`, so it over-reports | Discovered scope is not waste |

## Resource efficiency

| Metric | Definition | Formula | Requires | Kind | Status | Limits | How it misleads |
|---|---|---|---|---|---|---|---|
| R1 Peak concurrency | Most agents active at one instant | `friction::peak` | ledger | D (of ledger activity) | now | Activity means ledger rows | — |
| R2 Observed agent-time | Sum of first→last row per agent | `Run::agent_span_secs` | ledger | D, a bound | now | Bounds of activity, not work | Reads as "hours worked" |
| R3 Parallel efficiency | Agent-time over wall-clock × peak | `R2 / (T6 × R1)` | above | D, a bound | now | Inherits R2 | **Not utilization** |
| R4 Tokens per session | Sum of recorded usage | `Σ message.usage` over **distinct `message.id`** — one message spans several lines carrying the same usage | transcript | D from what the harness recorded | reader | Field shape to be characterized; synthetic lines carry zero usage (`recount/docs/format-notes.md` §11.2) | — |
| R5 Tokens per verified task | R4 over sessions joined to tasks, per T2 | `Σ R4(sessions of task) / T2` | keyed join, `merged` | D where keyed | new | Unknown where the join is inferred or shared | Cheap because the task was trivial |
| R6 Tool-call volume | Calls per attempt | `Timing::calls` | transcript | D | now | — | **Volume is not output** |
| R7 Cost | Tokens × a price table supplied by the user | `Σ tokens × price` | R4, prices | E | new | recount holds no prices and should not | Stale prices |
| R8 Attempts per verified task | Tries needed to land a task | `Σ attempts / T2` | `dispatched` | D | new | — | — |

## The figures Phase 0 reports

What recount can state from a 0.18 ledger, and how each must be read.

| Figure | Kind | Read it as |
|---|---|---|
| Hold duration | D from the opening and ending rows; E where the ending is inferred on an older ledger | How long a path was claimed, not how long it was worked on |
| Lease-wait time | D from a matched refusal and acquire | A lower bound: a wait abandoned for other work is not attributable |
| Expiry instant | D: last acquire or renew plus TTL | When the lease lapsed. The sweep's time is reported separately as when it was noticed |
| Ready-to-first-observed-activity | D | Not a dispatch delay |
| Verification outcome and time | O: the verdict and `verify_secs` | The merge verification command passed, or did not. Nothing about correctness |
| Successful delivery | D, composite: landed, verified, closed | Each part carries its own source; the whole is E unless the close is `bead-closed` |
| Integration delay (merge lag) | D with a tracker close; E with a handoff or last release | Its kind changes with the closure source, and so does its meaning |
| Unattributed time | D, as a difference | Elapsed time nothing accounts for. Never thinking, never idle |
| Closure coverage | D | How much of the above rests on a real close |

Deferred, and why: **token usage** waits for task R8 to settle deduplication
and parent/subagent scope. **Cost** is only ever tokens times a dated price
table the user supplies. **Rework candidates** are a git proxy, Phase 1.
**Coordination overhead** is a ratio whose parts and their coverage are
always printed with it: no aggregate is published that hides a weak
component.

Not metrics at all, by decision: agent count, raw message count, tool-call
count without an outcome, any per-agent ranking.

## Overlap is not rework

X9 is a proxy, and the words around it are not interchangeable.

| Term | Means | Evidence |
|---|---|---|
| File overlap | Two attempts touched one file, at any time | Ledger holds; git |
| Concurrent overlap | Their holds or commits overlapped in time | Ledger holds; pact's `ConcurrentWrite` audit check (`src/audit/checks/`) |
| Conflicting change | The merge could not combine them | No `merged` row is written; the attempt shows as a merge-mutex hold with no `merged` row. A `conflicts` count was proposed and not adopted (D17) |
| Repeated work | Two attempts did the same thing | Not derivable; needs a reader |
| Rework | Later work that exists because earlier work was wrong | Not derivable; needs a reader |

recount reports the first two and calls X9 a list of *candidates*. A file
edited by three beads in a planned sequence has a high re-touch rate and no
rework at all.

## Reading rules

1. **Start from T2/T3 and Q1.** Everything else explains them.
2. **Never compare runs on different plans** by T-metrics alone.
3. **A coordination metric at zero is a question.** Zero refusals is what a
   perfectly serialized schedule and a fleet that never used pact both
   produce (`docs/reference/audit.md`, "What the log cannot tell you").
4. **Check the `context` rows first.** A `commit-policy none` run has no
   commits to correlate by instruction.
5. **Per-agent rows are for finding a transcript to read**, not for ranking.

## Why there is no score

Three independent reasons, any one sufficient.

- **Activity is not progress.** A retry storm maximizes calls, tokens and
  apparent utilization. `src/activity.rs` states the limit: an mtime "says an
  agent ran a pact command, and nothing whatever about whether the agent is
  making progress".
- **Attribution is weak.** Per-agent figures rest on a join that
  `recount/docs/limitations.md` documents as wrong for 13 of 14 agents sharing
  a session before 0.3.0, and as a *lead* since.
- **A score is an instruction.** Anything summarized into one number and shown
  to the system being measured becomes its objective. The protocol block is
  that channel; it carries rules, not targets.
