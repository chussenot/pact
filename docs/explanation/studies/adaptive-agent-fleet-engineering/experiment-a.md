---
title: Experiment A on pact-bench — agent scaling at caps 1, 2, 4 and 8, five runs per cap
description: The first run of Experiment A (pact-2bn.3), on the pact-bench workload under the study's §14 protocol, reduced to what a 15-bead plan can show. Protocol fixed before the first run; results follow.
audience: contributors
---

# Experiment A on pact-bench

**Result (2026-12-11, 20 runs):** throughput rose up to a cap of 4 agents and
stopped; cap 8 sits inside cap 4's range on this coupled plan. A measurement
only: no default was changed.

Bead `pact-2bn.3`; protocol in the study's
[§14 A — Agent scaling](../adaptive-agent-fleet-engineering.md#a--agent-scaling).
Everything in sections 1–4 was written before the first run.

## 1. Hypothesis and scope

Verified tasks per hour rises with the concurrency cap, then flattens, where merge
and lease waits outweigh what parallelism saves. Success is the measurement, a
curve with its spread and a knee located to within one step, not a particular
shape.

**Reduced from the study's design, and why:**

- **Caps 1, 2, 4, 8; no 12.** pact-bench has 15 beads and never more than 10 ready
  at once, so a twelfth slot can never be filled. 8 already exceeds the widest
  wave after the first merge.
- **One plan, not two.** pact-bench is the coupled plan: a 5-bead chain on the
  critical path, 3 beads contending for one file. The study's wide-independent
  plan is not run, so the knee reported here is this plan's knee, not a general
  one.

## 2. Setup

pact-bench `workload-v2` (`c03f73d`), harness `5c4d4c0` frozen by copy, pact
0.23.0, recount 0.7.0. Arm A dispatch (`pact plan next --manifest`), merges one
at a time (`XB_BATCH` unset), retry-max 0, the same worker prompt, tools, model
(`claude-sonnet-5-5`) and budget as Experiment B. `XB_CAP` is the only variable.
The run context records it as `policy.concurrency-cap`.

## 3. Runs and order

Five runs per cap, 20 in all, in a fixed order that rotates the caps so no cap
sits at one end of the session: `1 2 4 8 | 8 4 2 1 | 2 8 1 4 | 4 1 8 2 | 1 2 4 8`.
Run ids `pb-a01-c1` … `pb-a20-c8`. Harness or infrastructure failures are
recorded, excluded and re-run in the same slot. Runs where an agent fails a bead
are kept, reported, and their verified-tasks-per-hour counts only verified merges.

## 4. Measures

- **Primary:** verified tasks per hour, `verified_merges / makespan`, with makespan
  measured from the first dispatch to the last verified merge.
- **Secondary:** makespan; realised peak concurrency from holds (recount
  `peak_concurrency`) beside the cap; merge delay total; idle slot-seconds; lease
  refusals (`lease-wait` findings); tokens and cost per verified task.
- **Reading:** per-cap medians and ranges; the knee is the first cap whose median
  verified tasks per hour is within the run-to-run range of the cap before it.
  No significance test across four levels with five runs each; the ranges are
  shown instead.

## 5. Results

Run on 2026-12-11, 11:20–12:19 CET, in the protocol's order. All 20 runs
verified 15 of 15 beads; none was excluded or re-run. Total cost $53.77.

| Cap | Tasks/h median (range) | Makespan median | Merge delay median | Idle slot-s median | Cost median |
|---|---|---|---|---|---|
| 1 | **178** (170–191) | 302.9 s | 92.1 s | 0.0 | $2.65 |
| 2 | **321** (303–334) | 168.3 s | 94.6 s | 13.0 | $2.66 |
| 4 | **477** (424–501) | 113.2 s | 100.9 s | 116.7 | $2.71 |
| 8 | **446** (422–475) | 121.1 s | 116.4 s | 532.1 | $2.72 |

**The curve.** Throughput rose from cap 1 to cap 2 (+80%) and to cap 4 (+49%),
then stopped: cap 8's median, 446 tasks/h, sits inside cap 4's run-to-run range
(424–501). By the reading rule fixed in §4 the knee is at **cap 4 → 8**: on this
plan, past four agents, added agents bought nothing.

**Where the time went past the knee.** At cap 8 the plan cannot use the slots.
After the first wave, at most ten beads are ready, and the chain admits one at a
time, so idle slot-seconds jump from ~117 at cap 4 to ~532 at cap 8. Merge delay
also rose with the cap (92 s at cap 1, 116 s at cap 8), because merges stay one
at a time and more branches queue for the mutex together. Lease waits on the
shared file appeared from cap 2 (0–2 per run). Cost per run rose slightly with the
cap ($2.65 → $2.72, about 3%), from more concurrent builds and longer waits in the
workers' sessions. Tokens did not move.

**Realised concurrency.** Counted from worker holds, the peak equalled the cap in
every run; no run exceeded it. recount's `peak_concurrency` reads cap + 1,
because it also counts the orchestrator (`xb-orch`), which holds the merge mutex
while a worker holds its files. Beside `policy.concurrency-cap`, that reads as a
breach that did not happen (filed as `recount-90g`).

**Limits.** One plan, the coupled one. A wide-independent plan would move the
knee to the right. The makespans are short (2–5 minutes), so fixed costs such as
the cold build and the merge verification weigh more than they would in an
hour-long run. All runs were on one machine, where eight concurrent cargo builds
compete for the CPU, which is part of what the cap-8 runs measured.

### Per run

| Run | Cap | Makespan (s) | Tasks/h | Merge delay (s) | Idle slot-s | Lease waits | Cost ($) |
|---|---|---|---|---|---|---|---|
| pb-a01-c1 | 1 | 303.7 | 178 | 90.1 | 0.0 | 0 | 2.65 |
| pb-a02-c2 | 2 | 178.0 | 303 | 97.7 | 13.0 | 1 | 2.67 |
| pb-a03-c4 | 4 | 113.2 | 477 | 106.3 | 75.2 | 1 | 2.73 |
| pb-a04-c8 | 8 | 125.5 | 430 | 119.4 | 542.4 | 2 | 2.78 |
| pb-a05-c8 | 8 | 127.8 | 422 | 122.8 | 581.3 | 2 | 2.70 |
| pb-a06-c4 | 4 | 124.8 | 433 | 102.1 | 129.3 | 2 | 2.76 |
| pb-a07-c2 | 2 | 161.8 | 334 | 87.8 | 13.0 | 0 | 2.67 |
| pb-a08-c1 | 1 | 301.6 | 179 | 92.5 | 0.0 | 0 | 2.64 |
| pb-a09-c2 | 2 | 174.1 | 310 | 99.1 | 13.0 | 0 | 2.66 |
| pb-a10-c8 | 8 | 119.3 | 453 | 113.8 | 532.1 | 1 | 2.73 |
| pb-a11-c1 | 1 | 317.7 | 170 | 94.7 | 0.0 | 0 | 2.66 |
| pb-a12-c4 | 4 | 107.8 | 501 | 88.5 | 116.7 | 0 | 2.68 |
| pb-a13-c4 | 4 | 109.0 | 495 | 96.8 | 84.6 | 2 | 2.69 |
| pb-a14-c1 | 1 | 282.8 | 191 | 84.3 | 0.0 | 0 | 2.63 |
| pb-a15-c8 | 8 | 113.7 | 475 | 108.1 | 502.4 | 2 | 2.72 |
| pb-a16-c2 | 2 | 168.3 | 321 | 93.5 | 10.9 | 1 | 2.65 |
| pb-a17-c1 | 1 | 302.9 | 178 | 92.1 | 0.0 | 0 | 2.67 |
| pb-a18-c2 | 2 | 166.9 | 324 | 94.6 | 11.0 | 0 | 2.66 |
| pb-a19-c4 | 4 | 127.5 | 424 | 100.9 | 138.9 | 2 | 2.71 |
| pb-a20-c8 | 8 | 121.1 | 446 | 116.4 | 527.3 | 1 | 2.72 |
