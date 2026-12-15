---
title: Experiment E — sync with the mainline before commit
description: Protocol and results of the controlled test of one repository-aware practice, a worker merging the mainline into its branch before it commits, on a workload seeded with textual and semantic conflicts. Includes why the merge-order experiment first planned was dropped before any run.
audience: contributors
---

# Experiment E: sync with the mainline before commit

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
