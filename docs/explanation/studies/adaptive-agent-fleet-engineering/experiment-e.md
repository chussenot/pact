---
title: Experiment E — sync with the mainline before commit
description: Protocol and results of the controlled test of one repository-aware practice, a worker merging the mainline into its branch before it commits, on a workload seeded with textual and semantic conflicts. Includes why the merge-order experiment first planned was dropped before any run.
audience: contributors
---

# Experiment E: sync with the mainline before commit

**Result (2026-12-15, 5 runs per arm):** workers that merged the mainline before
committing finished in 108.1 s against 120.2 s, ranges apart, on a workload
built to conflict. Promoted to the protocol block the same day.

This is not the main study's "Experiment E" (communication effectiveness). The
letter continues the run series; the question comes from the gitoxide study.

Bead `pact-efb`. Gates B2 and B3 of the
[gitoxide study](../gitoxide-native-engine.md#13-recommendations-and-decision-gates).
This page was written before the first run with a model; the results section is
added after the last.

## The experiment first planned, and why it was not run

The study proposed comparing the order ready branches land in: as listed today,
against fewest predicted conflicts first. Building it showed it cannot produce
an effect, for three measured reasons:

- **A conflicting merge attempt costs 0.03 s.** `pact merge` aborts on the
  conflict, before the verify command runs (three attempts timed on the
  workload below).
- **Order does not remove a conflict.** Of two branches that conflict, one must
  be reworked whichever lands first.
- **So the most an order can save is the failed attempts**: about 0.1 s per
  run, against a run-to-run range of 5 s in Experiment B.

A prediction made at integration time arrives too late to matter: the worker
that could have resolved the conflict cheaply has already exited. The version
that can matter acts while the worker is alive. That is what this experiment
tests.

## Workload v3

[pact-bench](https://github.com/chussenot/pact-bench) tag `workload-v3`
(`7e79d90`), 12 beads, no dependency edges:

| Beads | What they do | Seeded property |
|---|---|---|
| `pb-a01` to `pb-a04` | each adds one function in its own file and one entry at the end of a list in `src/reg/mod.rs` | six pairs that **conflict textually** |
| `pb-m1a`, `pb-m1b` | one renames a helper; the other writes new code that calls it | **merge cleanly, fail to build together** |
| `pb-m2a`, `pb-m2b` | one changes a constant; the other asserts a value derived from it | **merge cleanly, fail a test together** |
| `pb-i01` to `pb-i04` | independent fillers from workload v2 | none |

`workload-v3/check.py` confirms the properties without a model, from reference
solutions: over the 28 pairs of the 8 seeded beads, `git merge-tree` predicts
exactly the six registry conflicts, and exactly the two semantic pairs merge
cleanly and fail verification. **Gate B2 passes**: the dry-run merge finds the
textual conflicts and, as designed, misses the semantic ones.

Two facts about how the conflicts arise, found while building it:

- **`pact plan lint` refuses the plan when the shared file is declared**: "claimed
  by 4 entries … they will contend". Declared scope plus the lint is pact's
  existing answer to this overlap. The conflicts exist only if the plan
  under-declares, so `plan.jsonl` lists each registry bead's own file only. The
  workers are still told about `src/reg/mod.rs` and lease it.
- **Leases serialise the edits and the branches still conflict.** Each worker
  waits its turn for the file, then edits a worktree forked before the others
  landed. A lease orders writes in time; it does not bring the other agent's
  change into your tree.

## Hypothesis

A worker that merges the mainline into its branch before it commits, when the
mainline moved while it worked, resolves in its own context the conflicts that
would otherwise fail at landing and need a new agent. Prediction to falsify:
makespan is lower in the treatment arm, with no fewer verified tasks.

## Arms

Same harness (`648e01b`), workload, model (`claude-sonnet-5-5`), cap 8,
dispatcher (`pact plan next`), one-at-a-time landing with
`pact merge --verify`, pact 0.23.0, and up to 3 reworks per bead in both arms.
A rework is a new agent on the same branch, told that the branch did not land
and to merge the mainline, resolve, and make the verify command pass.

| | Control | Treatment |
|---|---|---|
| Worker prompt | as in Experiments A and B | one more step before the commit: if `git log HEAD..xb-main` lists anything, `git merge xb-main`, resolve keeping both sides, verify again |
| Context row | `worker-sync none` | `worker-sync before-commit` |

The remedy is the same in both arms (merge the mainline, resolve, verify). The
arms differ in who applies it and when: the original worker before it exits, or
a new agent after a failed landing.

## Runs

One dry run of the control arm first (`pb-e00`), not analysed. Then ten runs,
alternating: control for `pb-e01`, `03`, `05`, `07`, `09`; treatment for
`pb-e02`, `04`, `06`, `08`, `10`. A run is excluded only if the harness itself
fails (no `end` row); a run where beads fail is kept.

## Measures

Compared with `recount experiment --by worker-sync`:

| | Measure | Source |
|---|---|---|
| Primary | `run.time_to_last_verified_merge`, lower is better | `merged` rows |
| Guardrails | verified tasks, first-pass verification rate, output tokens per verified task | recount |
| Also reported | failed landings and reworks per run; which beads; cost | harness log, telemetry |

**Success**: verdict `difference` favouring treatment, no guardrail worse: L4
on this workload. **Rejection**: overlapping ranges, or fewer verified tasks.

## Known in advance

- **The semantic pairs should be missed by both arms.** Both workers of a pair
  usually commit before either lands, so the mainline has not moved when the
  treatment worker checks. The check catches only what has already landed.
- **Treatment workers do more per task** (a merge and a second verify), so
  output tokens per task may rise even if the run is shorter.
- **The workload is built to contain the problem.** Four of twelve beads share
  one list. On pact's own history 4 of 67 merges conflicted. A result here says
  the practice works when the problem is present, not how often it is.
- **A scripted rehearsal already shows the mechanism**: with reference
  solutions and no model, the control arm needed four reworks and the treatment
  arm none. Scripts do not misread a conflict; agents may.

## Results, 2026-12-15

Run 11:06–11:28 CET as planned: the dry run `pb-e00`, then `pb-e01` to
`pb-e10`. No run was excluded. Every run landed 12 of 12 beads verified. Cost
$36.67 ($3.35 for the dry run, $17.44 control, $15.87 treatment). The records
are in pact-bench under `runs/pb-e*`.

`recount experiment … --by worker-sync --metric
run.time_to_last_verified_merge --better lower`:

| | Control (`none`) | Treatment (`before-commit`) |
|---|---|---|
| Runs | 5 | 5 |
| Makespan, median (range) | **120.2 s** (118.0–129.3) | **108.1 s** (90.0–111.2) |
| Verified tasks | 12 (12–12) | 12 (12–12) |
| First-pass verification rate | 0.857 (0.857–0.857) | 0.857 (0.857–0.857) |
| Output tokens per verified task | 1866 (1817–1884) | 1854 (1807–1910) |
| Failed landings per run | 6 to 7 | 4 to 5 |
| Cost per run | $3.35 to $3.57 | $3.07 to $3.24 |

Verdict `difference`, favouring treatment; no guardrail worse; level **L4 on
this workload**. The ranges do not overlap: the slowest treatment run (111.2 s)
is faster than the fastest control run (118.0 s). The median is 10% lower.

**The mechanism, per bead.** The effect is on the registry beads, as intended:

| First attempts of the four registry beads, over 5 runs | Control | Treatment |
|---|---|---|
| Landed | 5 of 20 | 12 of 20 |
| Failed, with an earlier peer committed but not yet landed | 10 | 5 |
| Failed, although every earlier peer had landed | 5 | 3 |

**The practice helps and does not close the gap.** The scripted rehearsal
predicted no failed registry landing under treatment; real workers still failed
8 of 20. Five of those eight are a window the check cannot see: the previous
holder of the file had committed and released, and had not landed yet, so
`git log HEAD..xb-main` was empty when the worker looked. The lease handed over
the file before the mainline had the change. The other three failed with every
earlier peer landed; the logs were not read closely enough to say whether the
worker skipped the step or the mainline moved between its check and its
commit.

**The semantic pairs behaved as stated in advance**: each failed once per run
in both arms (2 failed landings per run, 10 of 10 runs), and was repaired by a
rework. Neither a dry-run merge nor a sync before commit sees them. Only the
verify step did.

**Not what was predicted**: output tokens per task did not rise under
treatment. The extra merge and verify were offset by fewer reworks.

### What this supports, and what it does not

- **Supported, on this workload**: asking workers to merge the mainline before
  they commit shortens a run that contains textual conflicts, at no cost in
  verified tasks or tokens.
- **Not supported**: any claim about ordering ready branches. That experiment
  was not run, for the reasons at the top of this page.
- **Not shown**: how much this matters on ordinary work. The workload was built
  so that a third of its beads conflict. Where the plan declares its files,
  `pact plan lint` refuses the overlap before any agent starts.
- **Not shown**: anything about gitoxide. Every signal here came from `git`.

### What follows

- **Gate B3 of the gitoxide study passes for this practice**, not for the
  merge-order recommendation it was written for. Gate B4 (a recommendation in
  `pact plan ready`) stays closed: nothing here tests it.
- **Promoted to the protocol block, 2026-12-15, by the maintainer.** Asked
  whether to promote it, keep it as guidance or leave it, he chose promotion.
  The paragraph on reading the inbox before the final commit now also tells an
  agent in a worktree to merge the shared branch into its own if it moved, and
  to run its checks again, with the measured effect in one sentence. It reaches
  a repository's `AGENTS.md` at its next `pact init`, from the first pact
  release after 0.24.0. The evidence is L4 on one workload built to contain the
  problem; if a fleet shows the step costing time where nothing conflicts, the
  sentence is reopened.
- **The remaining window points at pact, not at agents.** A lease released at
  commit hands the file to the next agent before the change has landed. Two
  possible answers, neither tested: the next holder is told the last holder's
  branch is unlanded (pact knows the branch from the `released` row), or the
  sync step merges that branch and not only the mainline. *Later:*
  [Experiment F](experiment-f.md) tested the first and did not support it; the
  change was reverted.
- **recount's branch figures read the resolved state.** On these runs
  `branches` reports the four under-declared beads (`out_of_scope_beads` 4,
  with the manifest) and no hunk overlap, because a landed branch already
  contains the merge that resolved it. The conflicts themselves are visible as
  failed landings in the ledger, not in the landed trees.
