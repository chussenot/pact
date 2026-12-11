---
title: Experiment B on pact-bench — plan next against oldest-ready-first, five runs per arm
description: The first run of Experiment B under the revised protocol (pact-2bn.4), on the pact-bench workload whose post-landing choice the NicoloBros pilot never reached. Protocol fixed before the first run; results follow.
audience: contributors
---

# Experiment B on pact-bench

Bead `pact-2bn.4`. The [pilot](experiment-b-pilot.md) on NicoloBros found arm B
about 20 s slower, but traced the whole difference to the t = 0 tie-break by bead
id. The choice the experiment is about, which bead to start when a chain bead
lands, never arose, because the independents had finished by then. This run
changes the workload, not the arms. Everything in sections 1–5 was written before
the first run.

## 1. Hypothesis

With a dependency chain and more independent work than the concurrency cap can
absorb, starting the chain's next bead as soon as its predecessor lands (`pact plan
next`'s chain key) finishes the plan sooner than starting the oldest ready bead,
because the chain is the critical path.

**Prediction:** arm A has the shorter makespan and fewer idle slot-seconds. Under
arm B the chain's last four beads run one after another once everything else is
done, with one of the two slots empty.

## 2. Workload

pact-bench (a local repository, not yet published) at base commit `c03f73d`
(tag `workload-v2`), harness at `5c4d4c0`. It has 15 tasks: a chain `pb-c01` → `pb-c05`
(tokenize, parse, eval, show, run), three tasks each filling its own slot in
`src/text.rs` (`pb-s01`–`pb-s03`), and seven independent tasks (`pb-i01`–`pb-i07`). The ids sort the
chain head first, so both arms start it at t = 0. A stub run shows the contrast
the workload is built for:

```
A: c01 i01 i02 c02 i03 c03 i04 i05 c04 i06 i07 s01 s02 s03 c05
B: c01 i01 i02 i03 i04 i05 i06 i07 s01 s02 s03 c02 c03 c04 c05
```

## 3. Arms and controls

The same as the pilot's §3–§4: one harness, `run-arm.sh`, differing only in
`choose()`. **A** takes the first candidate of `pact plan next --manifest` not yet
dispatched. **B** takes the oldest ready bead, ties broken by id, computing
readiness from its own merges. Concurrency cap 2, merges one at a time
(`XB_BATCH` unset), retry-max 0. Workers are headless Claude Code 2.1.345 on
`claude-sonnet-5-5` with the same prompt, tools and budget. pact 0.23.0.

## 4. Runs and order

Five runs per arm, in an order fixed now and balanced across time:

`A B B A B A A B B A` — run ids `pb-b01-A`, `pb-b02-B`, … `pb-b10-A`.

A run that fails because of the harness or the infrastructure is recorded,
excluded, and re-run in the same slot (suffix `-r1`). A run where an agent fails
its bead is kept, reported, and left out of the comparison. Only 15/15 runs are
compared.

## 5. Measures and reading rules

- **Primary:** makespan, from the first dispatch to the last verified merge
  (`time_to_last_verified_merge_from_first_dispatch`).
- **Secondary:** the chain's completion (the `pb-c05` landing, from the run start),
  idle slot-seconds, cost and output tokens.
- **The mechanism, checked in the decision logs** (`next/*.json`, `next/*.txt`):
  whether A started each chain bead at its predecessor's landing, and whether B
  deferred it behind older beads. A result whose logs do not show this mechanism
  is not a result about it.
- **Reading:** per-arm medians and ranges, and an exact two-sided Mann–Whitney U
  over the compared runs, reported as a description of these runs, not as a claim
  about other workloads. recount's critical path is reported but not compared
  between arms, because it starts at the chain head (the pilot showed it can
  reverse the sign).

**Revision before any valid run (2026-12-11).** The protocol was first committed
with base `02fc2a1`, where the shared-file tasks appended to `src/text.rs` under
`merge=union`. The `pact-6di.15` field run on that base showed union merging two
appended blocks into code that does not compile (`pb-s02` reverted). Run
`pb-b01-A` had started on that base and was stopped before it finished; it is
recorded as aborted and not compared. The base changed to `c03f73d`; arms,
order, measures and reading rules did not.

## 6. Results

Pending.
