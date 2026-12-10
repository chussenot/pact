---
title: Experiment B pilot — plan next against oldest-ready-first
description: The runnable protocol for a reduced Experiment B — an 8-task workload with a dependency chain and a scheduling choice, two arms that differ in one selection rule, the measurements defined before any run, the budget, and the approval gate. A pilot, not a conclusive experiment.
audience: contributors
---

# Experiment B pilot — `plan next` against oldest-ready-first

The study defines Experiment B in one table ([the study](../adaptive-agent-fleet-engineering.md),
§14, "B — Dependency-aware scheduling"); L4 there needs five or more runs per arm.
This page is a **reduced pilot** of it: 8 tasks, two arms, 3 runs each. Its kit
is in [`experiment-b-pilot/`](experiment-b-pilot/). Status, 2026-12-10:
**prepared, not run. Nothing below is a result.**

What prompted it: on the Lola run (NicoloBros, `2026-12-10-dash`) every `plan
next` recommendation matched the expected order, but the graph left no choice
that could change the outcome, and nothing was compared. That run says nothing
about whether `plan next` schedules better, and this pilot does not assume it does.

## 1. Hypothesis

Under a workload with meaningful scheduling choices and a concurrency cap of two,
Pact's recommended ordering may reduce completion time compared with a
deterministic oldest-ready-first baseline.

Neutral by design: a pilot that finds no difference, or the reverse, is as
reportable as one that finds the expected sign.

## 2. Workload and dependency graph

NicoloBros at commit `ac2d8f2` (the Lola increment merged), cloned fresh per run.
Eight tasks, defined in [`tasks.json`](experiment-b-pilot/tasks.json); the
manifest [`plan.jsonl`](experiment-b-pilot/plan.jsonl) is generated from it.
Each task names its objective, files, acceptance criterion and **one acceptance
test by its exact name**.

```mermaid
flowchart LR
  gis["xb-gis<br/>stats-core"] --> ebj["xb-ebj<br/>stats-wired"] --> w82["xb-82w<br/>stats-screen"] --> u0b["xb-u0b<br/>stats-cli"]
  g77["xb-77g dash-trail"]
  cds["xb-cds dash-edge"]
  lo4["xb-lo4 lola-budget"]
  t09["xb-t09 hud-head"]
```

| Bead | Task | Depends on | Files | Acceptance test |
|---|---|---|---|---|
| `xb-gis` | `RunStats` counts five event kinds | — | `src/game/stats.rs`, `src/game/mod.rs` | `game::stats::tests::record_counts_each_kind_once_and_ignores_the_rest` |
| `xb-ebj` | `Game` keeps and resets `RunStats` | `xb-gis` | `src/game/mod.rs`, `src/game/tests/{stats,mod}.rs` | `game::tests::stats::a_scripted_jump_is_counted_and_a_new_level_resets` |
| `xb-82w` | `stats_lines` drawn on LevelComplete | `xb-ebj` | `src/render/{screens,app}.rs` | `render::screens::tests::stats_lines_are_aligned` |
| `xb-u0b` | `--stats` prints those lines at exit | `xb-82w` | `src/render/{cli,app}.rs` | `render::cli::tests::the_stats_flag_parses` |
| `xb-lo4` | Lola within the level-1 tick budget | — | `src/game/tests/autopilot.rs` | `game::tests::autopilot::lola_finishes_level1_within_its_tick_budget` |
| `xb-77g` | the dash trail follows only a dashing player | — | `src/render/particles.rs` | `render::particles::tests::the_trail_follows_only_a_dashing_player` |
| `xb-cds` | a dash press reaches exactly one step | — | `src/render/input.rs` | `render::input::tests::a_dash_press_reaches_exactly_one_step` |
| `xb-t09` | the HUD's lives head follows the character | — | `src/render/{hud,art,sprites}.rs` | `render::hud::tests::the_lives_head_follows_the_character` |

**Verification, per task, identical in both arms:**
`cargo test -q && ! cargo build --all-targets 2>&1 | grep -q '^warning' && cargo test -q -- --exact <acceptance test> 2>&1 | grep -q "1 passed"`.
It runs inside `pact merge --verify`, so the verdict is pact's `merged` row.

Why this workload:

- **A chain of four and four independents, cap 2.** No two beads that can run
  at once share a file, so lease contention is not a variable.
- **A scheduling choice that does not depend on names.** Each time a chain bead
  lands, its successor becomes ready *now*, while independents have been ready
  since the start. `plan next` ranks by the longest unlanded chain first, so it
  takes the successor; oldest-ready-first takes an older independent and delays
  the chain. This happens three times per run.
- **A second choice that does depend on names, stated rather than hidden.** At
  t=0 all five roots are ready at once, and the baseline breaks the tie by id. Ids
  are `xb-` plus three base-36 digits of the SHA-1 of the task's slug, derived,
  not chosen. That puts the chain head third among the roots (`xb-77g`, `xb-cds`,
  `xb-gis`, …), so the arms also differ at t=0. [`simulate.py`](experiment-b-pilot/simulate.py)
  separates the two effects (below).
- **Bounded, objectively verified, no external service.** Every task is one
  small module or one test; `cargo test` takes about 2 s warm. Two candidate
  tasks were dropped while preparing this because the behaviour they would test
  is already tested (`being_hurt_ends_the_dash_and_respawn_clears_the_cooldown`).
  `xb-lo4` was checked to be satisfiable at the base commit: Lola finishes level
  1 at tick 6,101 against a budget of 7,500.

**Is the choice meaningful?** `simulate.py` replays both rules over the tasks'
guessed durations (`est_min`, 1.2–2.5 min, from the Lola run's session lengths),
with cap 2 and serial merges. These are predictions from guesses, not data:

| | Arm A, last merge | Arm B, last merge |
|---|---|---|
| Pre-registered ids | 9.10 min | 10.45 min |
| Ids permuted so the chain head sorts first (t=0 tie removed) | 9.10 min | 10.45 min |

The predicted gap is the same with the t=0 tie removed, so it comes from the
post-landing choice, not from the hash. With each run drawing its own durations
(lognormal noise, σ 0.4), a 3-against-3 comparison shows the predicted sign in
about 88% of simulated pilots and the wrong sign in about 12%; at σ 0.6, about
30% wrong. **A pilot of this size cannot settle the question even if the model
is right.** What it can do: show whether the mechanism appears in real runs
(each arm's decision log shows the choice it made), size the noise, and say how
many runs a real test needs.

## 3. The arms

Both arms run [`run-arm.sh`](experiment-b-pilot/run-arm.sh); they differ in one
function, `choose()`. The orchestrator is that script, not a model: no
orchestration tokens, and no orchestrator judgement that could favour an arm.

- **Arm A — pact scheduling.** On every decision, `pact plan next --manifest
  plan.jsonl --json`; take its first candidate not already dispatched. Its whole
  output is saved (`next/<n>.json`).
- **Arm B — naive baseline.** Ready = every dependency verified-merged by this
  run; ready time = the latest of those merges (the run start for a root). Take
  the oldest ready bead; ties by bead id. pact's ranking is never read. The
  sorted list is saved (`next/<n>.txt`).

Shared by both: cap 2, counted from the script's own running workers (not from
leases, so a worker not yet holding a lease still counts); a decision is taken
only when something changed (a dispatch or a merge); merges are serial, in the
order workers exit; `policy.retry-max 0`, so a failed bead is not retried and
its dependents never start; a run ends when nothing runs and nothing can start.

## 4. Controlled variables

| Variable | Fixed at |
|---|---|
| Workload | NicoloBros `ac2d8f2`, fresh `git clone --no-hardlinks` per run, branch `xb-main` |
| Tasks, ids, dependencies, acceptance tests | `tasks.json` and `plan.jsonl` in this kit, copied into each run's directory |
| Build state | a per-run `CARGO_TARGET_DIR`, warmed with `cargo test --no-run` before the clock starts |
| Cap, retries, verification | 2, 0, the command above |
| pact | 0.22.0, by absolute path; the script refuses any other version |
| recount | a build with `basis`/`accounting` on the critical path (after 0.6.0); `collect.sh` refuses an older one |
| Agents | headless `claude -p`, one worktree each, model `claude-sonnet-5-5`, tools `Bash Read Edit Write Grep Glob`, `--max-budget-usd` per task, 30 min timeout, the same prompt template ([`worker.sh`](experiment-b-pilot/worker.sh)) |
| Recorded | context rows `run`, `experiment=xb-pilot`, `arm`, `workload`, `policy.concurrency-cap`, `policy.retry-max` |

Not controlled, and stated: model latency and rate limits vary across the day;
there is no blinding (the arm is a script argument, and the agents are never
told it); the machine's other load.

## 5. Runs and order

Six runs, alternating so neither arm always goes first or last:
`xb-p1-A`, `xb-p2-B`, `xb-p3-B`, `xb-p4-A`, `xb-p5-A`, `xb-p6-B`. One run at a
time; each starts from a fresh clone; a run id is used once (the script refuses
an existing directory). A run that aborts for an infrastructure reason (no
network, an API outage) is recorded as aborted, kept, and re-run under a new id
(`-r1` suffix) in the same slot of the order.

## 6. Measurements

Defined here before any run; [`measure.py`](experiment-b-pilot/measure.py)
computes exactly these from what a run leaves (`harness.jsonl`, `friction.json`,
`cost.tsv`). Every figure carries `value`, `unit`, `kind` (observed, derived,
estimated, proxy), `sources`, `coverage` and `limitations`; it takes the weakest
kind among its inputs; unknown is `null`, never 0.

| Measure | Definition | Kind | Sources |
|---|---|---|---|
| **Primary: elapsed time** | first ledger row naming a workload bead → last `merged` row with verdict `verified` | derived | ledger, merged-row |
| Time to last verified merge | the kit's first dispatch → last verified merge | derived | harness-log, merged-row |
| Verified merges | workload beads verified-merged, of 8 | observed | merged-row |
| Ready to first observed activity | Σ over beads of recount's figure (first row − ready, less pauses) | recount's kind | recount |
| Critical-path work, wait, unattributed, duration | recount's `critical_path.accounting` for the run, with its `basis` | estimated | recount |
| Start delay, merge delay on the critical path | the same block | estimated | recount |
| Merge delay, all beads | Σ recount `merge_lag` (merged − close; the close estimated from the last release, as bd is not used) | estimated | recount |
| Idle slot-seconds | Σ (free slots × time) over intervals where the kit **recorded** a free slot and nothing startable | observed | harness-log |
| Output tokens | recount's transcript figure | recount's kind | transcript |
| Cost | Σ Claude Code `cost_usd` over the run's worker sessions | estimated | Claude Code api_request logs |
| Unattributed time | the critical path's unattributed figure | estimated | recount |
| Failed or repeated verifications | merges with a verdict other than verified, plus beads merged more than once | observed | harness-log, merged-row |

**The critical-path figures cannot replace the primary measure here.** recount's
path starts at the chain head's first activity, so a chain head the baseline
starts late is invisible to it: in the stub dry run both arms show a 57 s path
while the primary measure differs by 8 s. Recount reads it as designed; the
late start shows in the primary measure and in idle slot-seconds, and a reader
must not compare arms on the critical path alone.

Never used: session duration as productive time; a gap as waiting; file
overlap as rework; passing tests as code quality; any per-agent score.

**Reading the pilot** (fixed now, so it cannot drift after the data): per arm,
report every run's primary figure and verified-merge count, and the per-arm
median and range. Report the decision logs for the three post-landing choices.
Compare arms only on runs with 8 of 8 verified, and say how many were excluded.
Do not compute a p-value or call a difference significant: three runs per arm
cannot carry one (§2). Recommend either a properly sized run (from the observed
spread) or stopping.

## 7. Data collection

Per run, in order (the checklist):

1. Preflight: `XB_SRC` points at a NicoloBros checkout that has `ac2d8f2`; the local
   SigNoz is up if cost is wanted (`docker ps` shows `signoz-telemetrystore-clickhouse-0-0`);
   `claude` is on PATH and logged in; nothing else is running a fleet.
2. `XB_SRC=… XB_OUT=<results> ./run-arm.sh <A|B> <run-id>` and wait for `done`.
3. `XB_RECOUNT=<recount with plan-edges> ./collect.sh <results>/<run-id>`.
4. Keep the whole run directory: clone with its ledger, worktrees, worker logs,
   `harness.jsonl`, `next/`, `friction.json`, `cost.tsv`, `measures.json`.
   Transcripts stay where Claude Code wrote them; recount finds them through the
   worktrees. Nothing is exported beyond figures: no prompt, no source, no tool
   input or output.
5. Before the next run: confirm the previous run's directory has `measures.json`
   and its `harness.jsonl` ends with an `end` row.

**Reproducing a run's setup**: the kit at this commit, NicoloBros `ac2d8f2`,
pact 0.22.0 and the recount build above. `--stub` replaces every agent by
[`stub-worker.sh`](experiment-b-pilot/stub-worker.sh), which leases, sleeps
`est_min × XB_STUB_SCALE` minutes and commits a marker: a free end-to-end test
of the harness, never data.

## 8. Known limitations

- **Too small to decide.** See §2: about one simulated pilot in eight gets the
  sign wrong at moderate noise. It is a pilot.
- **One workload, one graph shape.** A chain of four beside four independents is
  where a critical-path rule should help most; a wide independent graph would
  show no difference by construction. Nothing here generalises beyond the shape.
- **The t=0 tie-break depends on bead ids.** Disclosed and separated in §2; the
  post-landing choice does not.
- **No dispatch row (D20).** Ready-to-first-activity includes the agent's own
  start-up, equally in both arms.
- **Duration guesses.** `est_min` comes from the Lola run's session lengths on
  different tasks; the simulation is only as good as those guesses.
- **The baseline is one rule.** Oldest-ready-first, ties by id. It is close to
  what `plan next` does minus its chain key (pact ranks held, then chain, then
  age, then id), so the pilot isolates that one key. It is not a strong scheduler,
  and beating it would not show `plan next` is good, only that the chain key matters here.
- **The workload is NicoloBros**, which the study calls a regression workload
  (pact-2bn.6 wants a dedicated benchmark repository with ≥ 12 tasks). Fine for
  8; not for Experiment A.

## 9. Budget

Worker sessions on the Lola run cost 0.48–0.77 USD each, on larger tasks than
these. Assumed here: 0.45–0.80 USD per chain task, 0.25–0.50 per independent,
so 2.80–5.20 USD per run and **17–31 USD for six runs** (central ≈ 24). The
orchestrator and recount cost nothing (scripts). Hard ceiling from the per-task
`--max-budget-usd` caps (2, 2, 2, 2, 1, 1, 1, 2): 13 USD per run, **78 USD for
six**, reached only if every agent ran to its cap. These are planning figures;
Claude Code's `cost_usd` per run is the measure.

## 10. Approval gate

Nothing in this kit has been run with a model. Running it needs an explicit
approval naming: the six runs in §5, at an expected 17–31 USD and at most 78 USD.
After the first run (`xb-p1-A`) the orchestrator stops and reports its cost and
`measures.json` before continuing, so a budget assumption that turns out wrong
costs one run, not six.

## Preparation record

Stub dry runs (`--stub`, `XB_STUB_SCALE=0.1`, no model, no cost), 2026-12-10.
They test the scheduler, merges, verdict reading, records and collection, not
the agents, and their timings are not data.

| Run | Arm | Starts, in order | First start → last verified merge | Verified | Idle slot-s |
|---|---|---|---|---|---|
| `dry4-stub-A` | A | gis, 77g, ebj, cds, lo4, 82w, t09, u0b | 56.8 s | 8/8 | 14.1 |
| `dry4-stub-B` | B | 77g, cds, gis, lo4, t09, ebj, 82w, u0b | 65.2 s | 8/8 | 32.4 |

Both arms took the decisions §2 predicts; the simulator, scaled the same way,
predicts 54.6 s and 62.7 s. Four harness defects were found and fixed on the
way; each would have corrupted a paid run:

1. The fresh clone had no git identity (the source's comes from a
   directory-scoped include), so every commit failed. The clone now copies the
   source checkout's `user.name` and `user.email`.
2. "Nothing startable" returned a non-zero status, which `set -e` turned into
   an exit mid-run. `choose` now always returns 0.
3. uutils `date` 0.10 drops the leading zeros of `%3N` (2 ms prints as `237`),
   so log times went backwards and **arm B's ready-time ordering would have been
   wrong**. Times are now sliced from `%N`.
4. The cost join attributed the launching session's own spend ($219, this
   preparation session) to a stub run, because stubs inherit their launcher's
   session id. `cost.sql` now drops any session that also ran a non-worker pact
   command, and stub runs record no cost.
