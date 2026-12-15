---
title: Policy record — dispatch the next chain bead first (pact plan next)
description: The first policy taken through the study's learning loop, from observation to hypothesis, controlled trial, comparison and a human promotion decision, with a persistence check. Records the evidence, its scope and the decision.
audience: contributors
---

# Policy record: dispatch the next chain bead first

The first record of the [learning loop](../adaptive-agent-fleet-engineering.md#the-loop),
bead `pact-bk9`. One page per policy: what was observed, what was predicted,
what the trial showed, who decided, and whether it held afterwards.

| | |
|---|---|
| **Policy** | When a slot frees, start the first candidate of `pact plan next --manifest <plan>`, which ranks a ready bead on the longest remaining dependency chain ahead of older ready beads |
| **Alternative** | Start the oldest ready bead |
| **Where it lives** | The protocol block (`src/agents_md.rs`, the orchestrator paragraph), since the decision below, and [fleet-patterns.md](../../../how-to/fleet-patterns.md#the-orchestrated-wave-pattern). It is not a `policy.*` key |
| **Level** | **L4 on one workload** |
| **Decision** | **Promoted to the protocol block** by the maintainer, 2026-12-11 |

## 1. Observation and hypothesis

Observed on the fleet runs of 2026-12-09 and 2026-12-10: worker execution was
short against run wall time, and wall time followed the order work was
dispatched and integrated in (the roadmap's first hypothesis, L1 to L2).
Hypothesis, written before the trial in [experiment-b.md](experiment-b.md) §1:
with a dependency chain and more independent work than the cap absorbs,
starting the chain's next bead as soon as its predecessor lands finishes the
plan sooner. Metric named in advance: makespan, first row to last verified
merge.

## 2. Trial

Experiment B: pact-bench `workload-v2`, cap 2, five runs per arm in a fixed
order, the arms differing only in the dispatcher's choice. Each run carries its
`experiment`, `arm` and `policy.*` context rows. A pilot on a plan without a
dominant chain had been inconclusive.

## 3. Comparison

`recount experiment runs/pb-b*/friction.json --metric
run.time_to_last_verified_merge --better lower`, over the exports committed in
[pact-bench](https://github.com/chussenot/pact-bench) (recount `07c294b` or later):

| | Arm A, `plan next` | Arm B, oldest ready |
|---|---|---|
| Runs | 5 | 5 |
| Makespan, median (range) | **158.6 s** (157.6–163.1) | **193.5 s** (192.6–198.4) |
| Verified tasks | 15 (15–15) | 15 (15–15) |
| First-pass verification rate | 1 (1–1) | 1 (1–1) |
| Output tokens per verified task | 1468 (1428–1671) | 1468 (1439–1546) |

Verdict `difference`, favouring A; no guardrail worse; level **L4**. Every
figure is derived from the ledger and the `merged` rows, with 15 of 15 beads
covered in every run. The dispatch logs show the mechanism in every run.

## 4. Scope

One plan, built with a dominant chain; one machine; one model; cap 2; runs of
about three minutes. On a plan without a dominant chain the two choices can
produce the same order, and then the policy changes nothing. Nothing here says
how large the effect is on a long-running fleet.

## 5. Persistence check

The same choice was in force in a later, separately run set: Experiment A's
five cap-2 runs, the same workload and cap, about an hour later. Their makespan
was 168.3 s at the median (161.8–178.1). All five are below every
oldest-ready-first run (192.6 s at the least). This is the same workload on the
same day, so it shows the effect repeating, not generalising. A check on an
unrelated fleet is still owed.

**Looked for on 2026-12-15, not found** (`pact-2th`). Ten repositories on the
maintainer's machine carry a pact ledger. One other than pact has a stored
plan: a four-bead diamond (one root, two beads on it, one on both). On that
shape the two rules dispatch the same beads in the same order at every cap:
the only moment with a choice offers two beads of equal remaining chain. No
existing ledger can run this check. It needs a fleet whose plan has chains of
unequal length and more ready beads than slots, which so far only pact-bench
has. The check stays owed.

## 6. Decision

**Promoted, 2026-12-11, by the maintainer.** Of three options put to him
(promote to the protocol block, keep as guidance in fleet-patterns.md, reject),
he chose the first. The orchestrator paragraph of the protocol block now tells
an orchestrator to start the first candidate of `pact plan next` when a slot
frees, with the measured effect in one clause. It reaches a repository's
`AGENTS.md` at its next `pact init`, from the first pact release after 0.23.0.

recount made no recommendation here and wrote nothing. The decision was a
person's, on the comparison in section 3 and with the scope in section 4 in
front of him.

**To revisit.** The promotion rests on one workload. If a fleet with no
dominant chain shows the ranking costing time, or the check owed in section 5
fails on an unrelated fleet, this record is reopened and the line comes out.
