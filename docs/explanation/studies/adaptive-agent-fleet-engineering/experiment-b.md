---
title: Experiment B on pact-bench — plan next against oldest-ready-first, five runs per arm
description: The first run of Experiment B under the revised protocol (pact-2bn.4), on the pact-bench workload whose post-landing choice the NicoloBros pilot never reached. Protocol fixed before the first run; results follow.
audience: contributors
---

# Experiment B on pact-bench

**Result (2026-12-11, 5 runs per arm):** starting the first candidate of
`pact plan next` finished 18% sooner than oldest-ready-first, with ranges apart.
Promoted to the protocol block; see the
[policy record](policy-chain-first-dispatch.md).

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

[pact-bench](https://github.com/chussenot/pact-bench) at base commit `c03f73d`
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

Run on 2026-12-11, 10:49–11:19 CET, in the protocol's order. All ten runs
verified 15 of 15 beads; none was excluded or re-run. Total cost $27.38.

| Run | Arm | Makespan (s) | Chain done (s) | Idle slot-s | Output tokens | Cost ($) |
|---|---|---|---|---|---|---|
| pb-b01-A | A | 158.6 | 158.6 | 6.9 | 21877 | 3.15 |
| pb-b02-B | B | 198.2 | 198.3 | 80.1 | 23194 | 2.67 |
| pb-b03-B | B | 192.5 | 192.5 | 76.2 | 21960 | 2.66 |
| pb-b04-A | A | 163.0 | 135.0 | 11.0 | 21920 | 2.66 |
| pb-b05-B | B | 196.8 | 196.8 | 84.2 | 22027 | 2.64 |
| pb-b06-A | A | 159.0 | 139.1 | 10.9 | 21418 | 2.65 |
| pb-b07-A | A | 157.6 | 144.6 | 13.0 | 22069 | 2.67 |
| pb-b08-B | B | 193.1 | 193.1 | 76.4 | 22818 | 2.67 |
| pb-b09-B | B | 193.4 | 193.4 | 78.4 | 21587 | 2.65 |
| pb-b10-A | A | 158.5 | 140.3 | 11.0 | 22016 | 2.67 |

| | Arm A median (range) | Arm B median (range) |
|---|---|---|
| Makespan | **158.6 s** (157.6–163.0) | **193.4 s** (192.5–198.2) |
| Chain done | 140.3 s (135.0–158.6) | 193.4 s (192.5–198.3) |
| Idle slot-seconds | 11.0 (6.9–13.0) | 78.4 (76.2–84.2) |
| Cost | $2.67 | $2.66 |

**Makespan:** arm A was 34.8 s (18%) shorter at the median. The arms do not
overlap: A's slowest run (163.0 s) beat B's fastest (192.5 s). An exact two-sided
Mann–Whitney U over these ten runs gives U = 0, p = 2/252 ≈ 0.008. That describes
these runs, on this workload. Cost and tokens did not differ: both arms did the
same work, in a different order.

**Mechanism, from the dispatch order.** Every arm-B run dispatched
`c01 i01–i07 s01–s03 c02 c03 c04 c05`: once `c01` landed, B started the ten older
ready beads first. The last three chain beads then ran one after another with one
slot empty, which is where B's extra ~67 idle slot-seconds come from. Every
arm-A run started `c02`, `c03` and `c04` at their predecessor's landing,
interleaved with the independents. Its chain finished 135–159 s into the run, and
the last shared-file beads filled the second slot. The pilot's confound, the
t = 0 tie-break, is absent: both arms started `c01` and `i01` at t = 0 in every
run.

**Reading.** On a plan whose critical path is a chain, and with more independent
work than the cap absorbs, `pact plan next`'s chain-first choice shortened the
run by the time the chain would otherwise have spent alone at the end. That is
the prediction in §1, and it held in all five pairs. This says nothing about
plans without a dominant chain. There, the two policies can choose the same
order, as on NicoloBros.
