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

- **M** measured: both ends recorded. **E** estimated: one end inferred. **P**
  proxy: a recorded signal standing in for something unrecorded.
- **Status**: *now* (computable from pact 0.18 + recount 0.3 output), *reader*
  (data is on disk, recount does not read it yet), *new* (needs a proposed
  row).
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
| T1 Tasks landed | Tasks with a landing merge in the run | `count(task: merged.verdict ∈ {verified, landed-on-red, unverified, already-up-to-date})` | `merged` | M | reader | Invisible if merged without `pact merge` | Counts tasks of any size equally |
| T2 Verified tasks landed | Tasks landed with their merge verified | `count(task: merged.verdict = verified)` | `merged` | M | reader | "Verified" means the verify command passed, nothing more | A weak oracle inflates it |
| T3 Verified throughput | T2 per wall-clock hour | `T2 / run.wall_secs × 3600` | `merged`, run bounds | M | reader | Run bounds come from a silence gap unless `run` is declared | Rewards many small tasks; compare only on the same plan |
| T4 Task lead time | Dispatch to landing | `merged.at − dispatched.at` | `dispatched`, `merged` | M (E without `dispatched`, from the first lease row) | new | Lease-late agents shorten the estimate | Includes queueing the agent did not cause |
| T5 Critical-path duration | Span of the bead critical path | `last_available − first_start` along `PlanReport::critical_path` | plan edges, handoffs, merges | E | now | Blind to concurrency caps and unwritten dependencies | A long path may be a planning choice |
| T6 Run wall-clock | First to last row of a run | `run.end − run.start` | ledger | M | now | Includes fleet pauses unless `fleet-state` is read | Longer is not worse if more landed |

## Coordination efficiency

| Metric | Definition | Formula | Requires | Kind | Status | Limits | How it misleads |
|---|---|---|---|---|---|---|---|
| C1 Lease-wait time | Seconds agents spent refused before acquiring | `Σ waited.wait_secs` (today: refusal → acquire pairs) | `refused`, `acquired`; `waited` | M | now | A wait abandoned for other work is not a wait | Zero waits can mean a serialized plan, not a good one |
| C2 Blocked share | C1 over attempt time | `C1 / Σ attempt span` | as C1, attempts | M / bounded | new | Attempt span is first-to-last row, an upper bound on work | Small when spans are long for other reasons |
| C3 Dispatch delay | Ready to dispatched | `dispatched.at − ready` | `dispatched`, `merged`, plan | M (E today) | new | `ready` depends on recorded dependencies only | Says what was late, never why (`recount/docs/friction.md`) |
| C4 Merge lag | Tracker close (else last release) to landing | `merged.at − close` | `merged`, tracker export | M | reader | A merge outside the mutex is invisible | Deliberate batching looks like lag |
| C5 Merge-queue time | Time waiting on the merge mutex | `Σ waited.wait_secs where path is the mutex key` | `waited` | M | new | — | Bounded below by `verify_secs`; not fixable by agents |
| C6 Handoff coverage | Closed tasks with dependents that left a handoff | `handed_off / with_dependents` | exists (`HandoffCoverage`) | M | now | Says nothing about content | 100% of empty handoffs |
| C7 Handoff read rate | Handoffs read by the inheritor before starting | `count(read on bead thread before first row of dependent) / handoffs` | `read` | M | new (0.18 reports local reads as `HandoffReads`) | Reading is not using | — |
| C8 Read latency | Send to read | `read.at − message.at` | `read` | M | new (now, where `.pact/read/` is committed) | Coverage is the headline, not the median | A fast read of an ignored message |
| C9 Dead-letter rate | Messages sent after the recipient left | `count(message.at > left.at of recipient) / messages` | `left` | M (STRONG inference today) | new | An agent may resume after `left` | Mostly counts watch notices; split by kind |
| C10 Message follow-up lift | Recipient state change after a read, above base rate | `P(change in window | read) − P(change in window | no message)` | `read`, ledger | P | new | Correlation; messages are sent when change is imminent | Read as causation |
| C11 Duplicate discovery | Two attempts reading the same unwritten file close in time | `count(concurrent-discovery findings)` | keyed transcripts | P | now | Legitimate for shared interfaces | — |
| C12 Coordination overhead ratio | Waiting, queueing and dispatch delay over agent-time | `(C1 + C5 + Σ C3) / run agent-time` | above | mixed | new | Agent-time is a bound | Drops when agents idle for other reasons; always print the parts |

## Execution efficiency

| Metric | Definition | Formula | Requires | Kind | Status | Limits | How it misleads |
|---|---|---|---|---|---|---|---|
| X1 Tool failure rate | Failed tool results over results | `failed_calls / (calls − calls_without_result)` | transcript | M | now | Claude Code only | A failing test run *is* the work in TDD |
| X2 Blind-retry count | Same call failing again with no write between | `count(blind-retry)` | transcript | P | now | A transient failure is a valid reason | — |
| X3 Repeated-action rate | Identical call keys repeated without an intervening write | `repeated calls / calls` | transcript | P | now (as findings) | Verification repeats legitimately | Penalizes care |
| X4 Observable tool time | Union of call→result intervals | `Timing::tool_secs` | transcript | M | now | Harness-side wall time | Long builds dominate |
| X5 Unattributed time | Active span minus tool time | `Timing::unattributed_secs` | transcript | M as a difference | now | **Not reasoning time, not idle time** | Any label put on it |
| X6 Waiting-in-tool time | Tool time in `--wait` or `sleep` | `Timing::waiting_tool_secs` | transcript | M | now | Only recognises two spellings | — |
| X7 Compaction count | Compaction boundaries per session | `Timing::compactions` | transcript | M | now | — | Long productive sessions compact too |
| X8 Rediscovery after compaction | Files re-read unchanged after a boundary | `count(reread-after-compaction)` | transcript | P | now | — | Some re-reading is correct |
| X9 Re-touch rate | Files changed again by a later attempt in the run | `files re-touched by a different attempt / files changed` | git (optional), trailers, `attempt` | P | new | Refactors and planned iteration look like rework | Low when nothing was reviewed |
| X10 Tokens after first stall signal | Share of a failed attempt's tokens spent after the first stall signal | `tokens after signal / tokens` (Li et al.) | usage, stall signal, outcome | P | new | Defined for failed attempts only | Depends entirely on the signal's precision |
| X11 Commit cadence | Commits under held paths per hour of hold | `commits in head range / hold hours` | `head`, trailers | M | reader | Policy-dependent (`commit-policy`) | **Never a target**: trivially gamed |

## Quality

| Metric | Definition | Formula | Requires | Kind | Status | Limits | How it misleads |
|---|---|---|---|---|---|---|---|
| Q1 First-pass verification rate | Tasks whose first verification passed | `count(task whose first merged row has verdict verified) / count(task with any merged row)` | `merged` | M | reader / new | Oracle strength | High with no tests |
| Q2 Integration success rate | Merges that landed without revert | `count(verdict ∈ landed) / count(merged rows)` | `merged` | M | reader | — | `landed-on-red` counts as landed by design |
| Q3 Regression rate | Merges reverted because they added a failure | `count(verdict = reverted) / count(merged rows)` | `merged` | M | reader | Only what `--verify` checks | — |
| Q4 Reopen rate | Closed tasks with more work after close | `count(attempt > 1 or a status change after the close) / count(closed)` | tracker export, `attempt` | M | new | Follow-up polish counts | — |
| Q5 Failed completion attempts | Attempts that ended without a landing | `count(attempt with no merged) / attempts` | `dispatched`, `merged` | M | new | An attempt superseded on purpose counts | — |
| Q6 Unverified landings | Tasks landed with no verification | `count(verdict = unverified) / T1` | `merged` | M | reader | — | — |
| Q7 Unplanned work share | Tasks with rows that the plan does not name | `unplanned / tasks seen` | plan, `additions` | M | reader | recount 0.3 does not read `additions`, so it over-reports | Discovered scope is not waste |

## Resource efficiency

| Metric | Definition | Formula | Requires | Kind | Status | Limits | How it misleads |
|---|---|---|---|---|---|---|---|
| R1 Peak concurrency | Most agents active at one instant | `friction::peak` | ledger | M (of ledger activity) | now | Activity means ledger rows | — |
| R2 Observed agent-time | Sum of first→last row per agent | `Run::agent_span_secs` | ledger | bound | now | Bounds of activity, not work | Reads as "hours worked" |
| R3 Parallel efficiency | Agent-time over wall-clock × peak | `R2 / (T6 × R1)` | above | bound | now | Inherits R2 | **Not utilization** |
| R4 Tokens per session | Sum of recorded usage | `Σ message.usage` over **distinct `message.id`** — one message spans several lines carrying the same usage | transcript | M of what the harness recorded | reader | Field shape to be characterized; synthetic lines carry zero usage (`recount/docs/format-notes.md` §11.2) | — |
| R5 Tokens per verified task | R4 over sessions joined to tasks, per T2 | `Σ R4(sessions of task) / T2` | keyed join, `merged` | M where keyed | new | Unknown where the join is inferred or shared | Cheap because the task was trivial |
| R6 Tool-call volume | Calls per attempt | `Timing::calls` | transcript | M | now | — | **Volume is not output** |
| R7 Cost | Tokens × a price table supplied by the user | `Σ tokens × price` | R4, prices | E | new | recount holds no prices and should not | Stale prices |
| R8 Attempts per verified task | Tries needed to land a task | `Σ attempts / T2` | `dispatched` | M | new | — | — |

## Overlap is not rework

X9 is a proxy, and the words around it are not interchangeable.

| Term | Means | Evidence |
|---|---|---|
| File overlap | Two attempts touched one file, at any time | Ledger holds; git |
| Concurrent overlap | Their holds or commits overlapped in time | Ledger holds; pact's `ConcurrentWrite` audit check (`src/audit/checks/`) |
| Conflicting change | The merge could not combine them | Not recorded today; a `conflicts` count on `merged` is proposed |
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
   produce (`docs/audit.md`, "What the log cannot tell you").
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
