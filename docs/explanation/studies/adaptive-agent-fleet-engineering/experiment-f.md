---
title: Experiment F — a stale-copy warning that names the branch
description: Protocol and results of two controlled questions left open by Experiment E — whether the sync sentence works as the protocol block words it, and whether naming the last holder's branch in pact's stale-copy warning closes the window between a lease release and a landing.
audience: contributors
---

# Experiment F: a stale-copy warning that names the branch

Beads `pact-her` and `pact-560`. Follows
[Experiment E](experiment-e.md). Written before the first run with a model.

## What Experiment E left open

1. **The promoted sentence was not what the runs tested.** The protocol block
   says "merge the shared branch into yours before that commit, if it moved".
   Experiment E's prompt named the branch and spelled out the commands.
2. **A window the sync cannot see.** A lease released at commit hands the file
   to the next agent before the change has landed, so the shared branch has not
   moved when that agent checks.

A reading of the ten runs' worker transcripts, made after Experiment E, sharpens
the second point. pact already warns at `lease acquire` when your copy of a
path is not the copy the last holder released:

| First attempts on the shared registry file | Control | Sync arm |
|---|---|---|
| The warning fired | 14, of which **0 landed** | 15, of which 7 landed |
| No warning | 6, of which 5 landed | 5, of which 5 landed |
| Workers that merged a peer's branch | 0 | 0 |

The detection is exact and the advice is not usable: the warning said
"reconcile first (`git merge`/`git rebase` …)" without saying with what, and
the prompt of that experiment forbade merging. No worker merged a peer's
branch in either arm.

## The change under test

Commit `93fcc36`: when the last holder released on another branch than the
reader's, the warning names it, "Their change is on branch `<b>`, which may not
have landed yet: run `git merge <b>` now, before you edit". The branch comes
from the `released` row pact already reads. Nothing else changes.

## Arms

Both arms: workload v3 (`7e79d90`), harness `c38c67f`, cap 8,
`claude-sonnet-5-5`, `pact plan next`, one-at-a-time landing with
`pact merge --verify`, up to 3 reworks per bead. In both arms `pact init` runs
in the clone before the first spawn, so every worker has the protocol block in
its `AGENTS.md`, with the promoted sentence. The prompt gives no sync step. It
names the shared branch, points at `AGENTS.md`, says to act on what pact
prints, and forbids only merging *into* the shared branch.

| | Arm 1 | Arm 2 |
|---|---|---|
| pact binary | `83c949a`: master before the change | `93fcc36`: the warning names the branch |
| Context row | `pact-build pact-83c949a` | `pact-build pact-93fcc36` |

The one difference is the text of one warning.

## Questions and predictions

**Q1 (`pact-560`): does the sentence work as the block words it?** Arm 1
against Experiment E's two arms. These are different runs with a different
prompt and a longer context, so this is a comparison across experiments, at
most L2. Prediction: arm 1's registry first attempts land more often than
Experiment E's control (5 of 20). If they land no more often, the sentence does
not work as worded and is to be reworded or withdrawn.

**Q2 (`pact-her`): does naming the branch close the window?** Arm 2 against
arm 1, with `recount experiment --by pact-build`. Primary measure:
`run.time_to_last_verified_merge`, lower is better. Prediction: lower in arm 2,
ranges apart, no guardrail worse. Deciding secondary, named now: registry first
attempts that land, out of 20 per arm.

## Runs

One dry run of arm 2 (`pb-f00`), not analysed. Then ten runs, alternating: arm
1 for `pb-f01`, `03`, `05`, `07`, `09`; arm 2 for `pb-f02`, `04`, `06`, `08`,
`10`. A run is excluded only if the harness fails.

## Known in advance

- **Merging a peer's unlanded branch has a cost this workload may hide.** The
  merge brings all of that branch, not one file. If the peer's branch is later
  reworked or never lands, the reader has built on it. Here every branch lands
  eventually; a fleet where some do not would show the cost.
- **Workers now carry the whole protocol block.** Tokens per task will be
  higher than in Experiment E in both arms. That is the price of testing the
  block as agents receive it.
- **The semantic pairs are untouched by either arm**, as before.
- **Same workload as Experiment E**, built to contain the problem. A result
  says what helps when leases hand over a contended file between worktrees.
