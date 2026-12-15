---
title: Experiment F — a stale-copy warning that names the branch
description: Protocol and results of two controlled questions left open by Experiment E — whether the sync sentence works as the protocol block words it, and whether naming the last holder's branch in pact's stale-copy warning closes the window between a lease release and a landing.
audience: contributors
---

# Experiment F: a stale-copy warning that names the branch

**Result (2026-12-15, 5 runs per arm):** naming the last holder's branch in the
warning did not help and was reverted. The protocol block's own sync sentence
does as well as Experiment E's explicit prompt on first-try landings. Nothing in
pact changes.

This is not the main study's "Experiment F" (failure attribution); the letter
continues the run series.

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

## Results, 2026-12-15

Dry run `pb-f00`, then `pb-f01` to `pb-f10`. **Seven runs were excluded and
rerun.** The first `pb-f04` to `pb-f10` (11:37–12:03 UTC) ran into the worker
account's usage limit: their logs end "You've hit your 5-hour limit", and from
`pb-f05` on not even the filler beads landed. That is a harness failure under
the exclusion rule. They were set aside unanalysed and the seven runs were made
again at 13:10–13:24 UTC with the same harness, binaries and alternation. The
ten runs below each landed 12 of 12 beads verified.

**Cost is not usable per arm.** The cost query attributes spend by run id, so
the rerun figures include the excluded attempts'. Total for everything with a
`pb-f` id: about $51, plus the dry run, whose cost was not recorded (its
binaries were built without telemetry; rebuilt before `pb-f01`).

### Q2: naming the branch in the warning — not supported

`recount experiment … --by pact-build --metric
run.time_to_last_verified_merge --better lower`:

| | Arm 1, `83c949a` | Arm 2, `93fcc36` (names the branch) |
|---|---|---|
| Runs | 5 | 5 |
| Makespan, median (range) | 105.9 s (84.2–126.1) | 102.1 s (79.4–117.6) |
| Verified tasks | 12 (12–12) | 12 (12–12) |
| Output tokens per verified task | 1902 (1595–2017) | 2001 (1628–2075) |
| Registry first attempts landed | **12 of 20** | **9 of 20** |
| Failed registry landings, 5 runs | 16 | 18 |

Verdict `no-difference-found`; the ranges overlap; level L2. The deciding
secondary measure points the other way.

The change did what it was built to do and that did not help:

| First attempts on the registry file | Arm 1 | Arm 2 |
|---|---|---|
| Warning fired | 14, of which 6 landed | 15, of which 4 landed |
| Merged a peer's branch | 0 | **15, of which 4 landed** |
| Merged the shared branch | 7, of which 7 landed | 4, of which 4 landed |

Every warned worker in arm 2 followed the new advice. Eleven of those fifteen
still failed to land. The cost named in advance is the likely reason, and it is
not verified branch by branch: the branch a worker merged was itself often
about to fail its landing and be reworked, so the worker had built on a state
that never reached the shared branch. Merging the shared branch, by contrast,
landed 11 times out of 11 across both arms.

**The change is reverted** (the commit after this page's). The warning keeps
its general advice. The window between a release and a landing stays open, and
this experiment says the fix is not on the reader's side. What remains
untested is on the releaser's side: a file not handed over until the change
that was made under the lease has landed.

### Q1: the sentence as the protocol block words it — holds, at L2

Arm 1 is the protocol block alone: no sync step in the prompt. Against
Experiment E, which is a comparison across experiments and prompts:

| | E control | E treatment (prompted) | F arm 1 (block only) |
|---|---|---|---|
| Makespan, median (range) | 120.2 s (118.0–129.3) | 108.1 s (90.0–111.2) | 105.9 s (84.2–126.1) |
| Registry first attempts landed | 5 of 20 | 12 of 20 | 12 of 20 |

The prediction (more than 5 of 20) holds, and the block's wording does as well
as the explicit prompt on first-try landings. The makespan range is wider than
either of E's arms and overlaps E's control, so nothing is claimed on time.
Seven of the twenty workers merged the shared branch; all seven landed.

### What this changes

- **Nothing in pact.** The sentence promoted after Experiment E stays as
  worded. The warning stays as it was.
- **A rule for this kind of advice**: tell an agent to merge what has landed,
  not what a peer has only committed.
- **Not shown**: anything on a workload that was not built to conflict.
