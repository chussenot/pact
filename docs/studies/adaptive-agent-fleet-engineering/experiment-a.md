---
title: Experiment A on pact-bench — agent scaling at caps 1, 2, 4 and 8, five runs per cap
description: The first run of Experiment A (pact-2bn.3), on the pact-bench workload under the study's §14 protocol, reduced to what a 15-bead plan can show. Protocol fixed before the first run; results follow.
audience: contributors
---

# Experiment A on pact-bench

Bead `pact-2bn.3`; protocol in the study's
[§14 A — Agent scaling](../adaptive-agent-fleet-engineering.md#a-agent-scaling).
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

Pending.
