---
title: gitoxide as a native Git engine
description: Whether gitoxide (gix) should replace pact's Git subprocesses, and whether native access to Git data would let pact understand what agents actually change — an inventory of every Git call, measurements against gix 0.91, an offline prototype over 41 controlled runs, and two separate recommendations.
audience: contributors
---

# gitoxide as a native Git engine

**Question.** pact calls the `git` program for everything it needs from a
repository. [gitoxide](https://github.com/GitoxideLabs/gitoxide) (`gix`, 0.91.0
of 2026-11-22) is a Git implementation in Rust that could run inside the pact
process. Two questions follow, and this study keeps them apart:

1. **Performance.** Would `gix` make pact faster?
2. **Repository intelligence.** Would native access to commits, trees and diffs
   let pact understand what agents are really changing, and coordinate a fleet
   more smoothly?

**Answer.**

1. **Performance: no migration.** `gix` is 6 to 8 times faster than a spawn for
   the two calls on the lease path (measured). But those calls are 5 ms of a
   16 ms round trip that [performance.md](../performance.md) already calls
   "not anybody's bottleneck", and two changes with no new dependency recover
   most of the same time. `gix` would take pact from 34 crates to about 150.
2. **Repository intelligence: worth pursuing, and it does not need `gix`.** A
   60-line prototype using plain `git` commands analysed 505 worker branches
   from 41 controlled runs in 16 seconds. The useful signals (declared scope
   against actual changes, hunk overlap, a dry-run merge) all come from Git
   commands pact could call off the hot path. Whether those signals make a
   fleet more fluid is **unknown**: in the data that exists, textual conflicts
   are rare (4 in 131 real merges, 0 in 3,260 controlled branch pairs).

So the central question (can pact come to understand what happens in the
repository, and use it?) gets a qualified yes, and gitoxide is not what unlocks
it. Section 13 gives the decision gates.

**Status, 2026-12-15.** No migration to `gix`. On repository signals, gates B1
to B3 were worked through with the `git` CLI, B3 in a redesigned form
([Experiment E](adaptive-agent-fleet-engineering/experiment-e.md)); B4 stays
closed because the merge-order recommendation it depends on was never tested.

Every conclusion below carries one of five labels: **Verified** (read in the
code or upstream source), **Measured** (timed or counted here), **Inferred**
(reasoned from measured parts), **Proposed** (a design, not built), **Unknown**.

This study changes no runtime behaviour. Its measurement sources are in
[gitoxide-native-engine/](gitoxide-native-engine/overlap.py): `bench.rs`,
`overlap.py` and the two result files.

## 1. Executive summary

| Finding | Label |
|---|---|
| pact runs 19 distinct Git operations from 5 source files; repository discovery and topology are already native file reads | Verified |
| The lease round trip is 16.1 ms today; three Git spawns account for about 5.2 ms of it | Measured |
| `gix` resolves HEAD in 0.28 ms against 1.67 ms for `git rev-parse`, and writes a blob in 0.22 ms against 1.84 ms | Measured |
| A 15-line reader using only `std` resolves HEAD in 0.008 ms | Measured |
| One `git hash-object` call for 20 paths takes 3.0 ms; 20 calls take 38.9 ms. pact makes 20 calls | Measured |
| `gix` walks history with changed paths in 26 to 43 ms where `git log --name-only` takes 21 ms | Measured |
| `gix` has no `reset`, no hook execution, no merge-in-progress state or abort, and no reftable support | Verified |
| A minimal `gix` adds about 120 crates and 13 s of clean build; pact has 34 crates and builds in 11.6 s | Measured |
| Plain `git` gives scope, hunk-overlap and dry-run-merge signals for a 15-branch run in 0.4 s | Measured |
| Whether those signals improve verified throughput | Unknown |

## 2. Current Git usage inventory

All of it is `std::process::Command` running `git -C <root>`. There is no Git
library among pact's seven direct dependencies, and no wrapper type: each module
has a small helper. (Verified, by `rg '"git"' src`.)

**Not Git calls at all** (Verified): repository discovery walks up to a `.git`
entry; linked worktrees, submodules and bare layouts are classified by reading
the `.git` file, `commondir` and the `worktrees/` directory
([repo.rs](../../../src/repo.rs)). This is the path every command runs, and it
costs 5.6 µs.

| # | Location | Operation | Purpose | Frequency | Criticality | Cost | `gix` alternative | Migration risk |
|---|---|---|---|---|---|---|---|---|
| 1 | [git_history.rs](../../../src/git_history.rs) `head_short` | `rev-parse --short HEAD` | stamp `head` on `acquired`, `stolen`, `released`, `force-released`, and on watch notices | once per process (cached) | **hot** | 1.67 ms (Measured) | `head_id().shorten()`, 0.28 ms | low: output matched here; abbreviation length follows `core.abbrev` in both |
| 2 | `hash_objects` | `hash-object -w -- <path>` | `content_hash` on acquire and release, so a watcher can be sent a diff | once per path per acquire and per release | **hot** | 1.84 ms (Measured) | `write_blob`, 0.22 ms | medium: `git hash-object` applies clean filters and line-ending conversion for the path; `write_blob` does not unless the filter pipeline is wired in |
| 3 | `diff_blobs` | `diff --no-color <old> <new>` | the diff in a watch notice | once per release of a watched path that changed | normal | one spawn, about 2 ms (Inferred) | line diff through `imara-diff`; a `UnifiedDiff` type exists | medium: upstream lists text patches as not done; byte equality with `git diff` is untested |
| 4 | `commits_since` | `log --name-only --format=… [--since]` | commit correlation, the audit summary, `doctor`, `lease sweep --suspect` | once per audit or sweep | diagnostic | 20.6 ms for 699 commits (Measured) | revision walk plus a tree diff per commit, 26 to 43 ms | high: not equivalent as written (section 4) |
| 5 | `commits_in_range` | `log --name-only --pretty=format: A..B` | paths committed inside one hold | once per hold in commit correlation | diagnostic | one spawn per hold (Unknown total) | same as 4 | same as 4 |
| 6 | [repo.rs](../../../src/repo.rs) `reach` | `ls-files --error-unmatch`, `ls-files --others --ignored --exclude-standard` | is a path tracked, ignored or untracked | per `doctor` and `init` check | diagnostic | Unknown | index lookup; excludes stack | medium: ignore rules have many sources |
| 7 | `commit_paths` | `add`, `diff --cached --name-only`, `commit -m … -- <paths>` | `pact init` commits the files it wrote | once per `init` that changed something | normal | Unknown | index write and commit exist; **hooks do not run** | high: silently skipping hooks and signing |
| 8 | [merge.rs](../../../src/merge.rs) `dirty_tracked` | `status --porcelain --untracked-files=no` | refuse or protect a dirty tree before a merge | 1 to 3 per `pact merge` | normal | 2.4 ms (Measured) | `is_dirty()`, 1.1 ms | medium: answers yes or no, not the path list pact uses |
| 9 | `protect_coordination_state` | `show HEAD:<path>` | keep rows appended to the logs across a reset | per dirty log file per merge | normal | one spawn | object lookup by path | low |
| 10 | merge core | `merge --no-ff --no-commit <branch>` | the merge itself | once per branch | normal | dominated by the verify command | in-memory tree merge only | **blocking**: no worktree or index application |
| 11 | | `merge --abort` | back out a conflicted merge | on conflict | normal | one spawn | none | **blocking**: listed as not done upstream |
| 12 | | `rev-parse -q --verify MERGE_HEAD` | is a merge in progress | once per branch | normal | one spawn | reading a file | low |
| 13 | | `commit -m … --trailer Pact-Agent=…` | record the merge | once per landed branch | normal | one spawn | commit creation exists; **hooks and signing do not** | high |
| 14 | | `reset --hard <before>` | revert a merge whose verification failed | on a red verdict, and to take the baseline | normal | one spawn | none | **blocking**: `reset` is listed as not done upstream |
| 15 | | `rev-parse --verify --quiet <ref>`, `rev-parse HEAD` | does the branch exist; what is HEAD | a few per merge | normal | 1.7 ms each | reference lookup | low |
| 16 | | `worktree list --porcelain` | find a branch's worktree | once per merge | normal | one spawn | worktree listing exists | low |
| 17 | [scripts/](../../../scripts/fleet-sim.sh) | `git worktree add`, `commit`, and others | the fleet simulator, the canary, the bench budget | per script run | not shipped | — | not applicable | — |
| 18 | tests and fixtures | `init`, `add`, `commit`, `checkout`, `branch` | build repositories for tests | per test | not shipped | — | not applicable: tests should build repositories the way users do | — |
| 19 | [whoami.rs](../../../src/cli/commands/whoami.rs) | `git --version` | report the Git in use | per `whoami` | diagnostic | one spawn | none: the point is to report the CLI | — |

**recount** (Verified): 10 call sites, all read-only (`log`, `rev-parse
--is-shallow-repository`, worktree listing) in
[`src/git.rs`](https://github.com/chussenot/recount/blob/master/src/git.rs) and
`src/worktree.rs`. It runs after the fact, once per analysis. It has no Git
library either.

Three facts shape everything after this table:

- **Only rows 1 and 2 are on a hot path.** Everything else runs once per merge,
  audit or diagnosis. (Verified)
- **The write operations pact depends on are exactly those `gix` lacks**: rows
  10, 11 and 14. (Verified, section 4)
- **`git_history.rs` is already the seam.** Its header says it is the only place
  that shells out for history. (Verified)

## 3. Existing performance baseline

[performance.md](../performance.md) holds the reference figures, from
[`benches/lease.rs`](../../../benches/lease.rs) under Criterion. Three of them were
re-run for this study on 2026-12-11, on the same kind of machine.

| Benchmark | Documented | Re-run today | Label |
|---|---|---|---|
| `lease/roundtrip_acquire_release` (the budgeted number) | 20.3 ms | 16.1 ms | Measured |
| `lease/with_subprocess/acquire_hashes_an_existing_file` | 6.0 ms | 5.6 ms | Measured |
| `events/append/head_cache/cold` | 2.77 ms | 1.91 ms | Measured |
| `events/append/head_cache/warm` | 0.40 ms | 0.28 ms | Measured |

The cold-minus-warm difference isolates one `git rev-parse`: 1.63 ms today. The
scratch benchmark in section 5 times the same call at 1.67 ms, so the two
methods agree. (Measured)

The bottleneck the document names is still there: the round trip spawns Git
three times (two `rev-parse`, one `hash-object`). The same document also states
the limit of its importance: 49 round trips per second against a p90 lease hold
of 24 minutes. Nothing found here changes that. (Verified)

One thing the document does not say (Verified in
[`lifecycle.rs`](../../../src/lease/lifecycle.rs)): `acquire_many` resolves HEAD
once but calls `hash_objects` **once per path**, so a batch of 20 still spawns
Git 20 times. The HEAD cache halved the batch cost; the hashing half was left.

## 4. gitoxide technical capability assessment

Source: `gix` 0.91.0 from crates.io, its
[`crate-status.md`](https://github.com/GitoxideLabs/gitoxide/blob/main/crate-status.md)
as of 2026-12-11, and the scratch program. "Works" below means it compiled and
ran here; "listed" means the status page says so.

| Capability | State in `gix` 0.91 | Label |
|---|---|---|
| Open a repository, read configuration | works; 0.16 ms, or 0.10 ms ignoring user configuration | Measured |
| Resolve HEAD and references, loose and packed, in linked worktrees | works; listed complete | Measured, Verified |
| Shorten an object id as Git does | works; equal to `rev-parse --short` on this repository | Measured |
| Write a loose blob | works; id equal to `git hash-object` here | Measured |
| Apply clean filters and line-ending conversion when hashing | a filter pipeline exists; not exercised here | Unknown |
| Revision walk | works; 5.1 ms for 699 commits against 8.4 ms for `git rev-list` | Measured |
| Tree-to-tree diff | works | Measured |
| Line diff of two blobs | works through `imara-diff`; a unified-diff type exists; text patches are listed as not done, and "diff heuristics match Git perfectly" is unchecked | Verified |
| Working-tree status | `is_dirty()` works; rename tracking and untracked files listed; sparse and split index not | Measured, Verified |
| Three-way merge of two commits **in memory** | works; agreed with `git merge-tree` on the one pair tried | Measured |
| Apply a merge to the index and working tree | not available | Verified |
| `MERGE_HEAD` state, `merge --abort`, `--continue` | listed as not done | Verified |
| `reset`, `switch`, `restore`, `checkout` of changes | listed as not done | Verified |
| Hook discovery and execution | listed as not done (`gix-hook` is all unchecked) | Verified |
| Commit signing | not found in the status page as done | Unknown |
| reftable | listed as not done | Verified |
| SHA-256 repositories | a `sha256` feature exists; "Git 3.0 compatibility" is listed as not done | Verified |
| Alternates, multi-pack indices, `git replace` | listed complete | Verified |
| Partial clones (promisor remotes) | listed as not done | Verified |
| Blame | single file; "not competitive with Git" by its own note | Verified |
| Submodules in checkout and merge | listed as not done | Verified |

Two cautions about reading this table:

- **A primitive is not a workflow.** `gix` can compute a merged tree. pact's
  merge needs the result in the working tree, a recorded merge state it can
  abort, hooks, and a reset. None of those exist yet.
- **Equivalence has to be proven per call.** The history walk written for this
  study reported 3,749 changed paths where `git log --name-only` printed 2,061
  for the same 699 commits. The gap is expected (the walk diffs merge commits
  against their first parent, and `git log` shows nothing for them), and it is
  exactly the kind of difference that would silently change
  `commit-correlation` findings. (Measured)

The API also moves quickly: 0.88 to 0.91 were published between 2026-09-25 and
2026-11-22, four breaking releases in two months. (Verified, crates.io)

## 5. Performance opportunity analysis

All figures are medians from
[`bench.rs`](gitoxide-native-engine/bench.rs), run against a clone of pact (699
commits, one pack, 4,003 packed objects). Each case opens the repository
itself, because one pact command is one process. This is a plain timing loop,
not Criterion, and it is not pact's own code path.

| Operation | `git` CLI | `gix` (one open) | `std` only | Label |
|---|---|---|---|---|
| Short HEAD | 1.67 ms | 0.28 ms | 0.008 ms | Measured |
| Blob write, object already present | 1.84 ms | 0.22 ms | — | Measured |
| Blob write, new object (first run) | 2.79 ms | 0.49 ms | — | Measured |
| HEAD plus one blob | 3.51 ms (two spawns) | 0.32 ms | — | Measured |
| 20 blobs | 38.9 ms (20 spawns), **3.0 ms (one spawn)** | not measured | — | Measured |
| Dry-run merge of two commits | 2.28 ms | 0.52 ms | — | Measured |
| Clean or dirty | 2.41 ms | 1.11 ms | — | Measured |
| All commit ids | 8.39 ms | 5.14 ms | — | Measured |
| All commits with changed paths | **20.6 ms** | 42.7 ms; 26.1 ms with an object cache | — | Measured |

**Spawn cost against Git computation.** `gix` opening a repository costs 0.16
ms; `git` printing HEAD costs 1.67 ms. So about 1.4 ms of each small call is
process start and Git's own initialisation, not work. That is the saving
available, and it is per call. (Inferred from measured parts)

**Where `gix` loses.** For history with paths, Git is faster. It has had fifteen
years of tuning on exactly that loop. Audit and commit correlation, the heavy
readers, would get slower. (Measured)

### The whole operation, not the call

| Scenario | Today | With `gix` | Without `gix` | Label |
|---|---|---|---|---|
| Round trip (acquire, release) | 16.1 ms, of which about 5.2 ms is three spawns | about 11.7 ms (−27%) | about 12.8 ms (−21%) with a `std` HEAD reader | Inferred |
| Batch of 20 | 85.9 ms documented, of which about 39 ms is 20 hash spawns | about 49 ms | **about 50 ms** by passing all 20 paths to one `hash-object` | Inferred |
| Watch release with a diff | one extra spawn | about 1.5 ms saved | — | Inferred |
| Audit and commit correlation | one `git log`, 21 ms on this repository | slower | unchanged | Measured |

**The ceiling.** Removing every Git cost from the round trip leaves about 11 ms
of pact's own work: two parses of the event log, the append, the lock. `gix`
cannot touch that. The best case is a round trip about a quarter faster.
(Inferred)

**The two changes that need no dependency** (Proposed, not implemented):

1. Hash a batch in one call. `hash_objects` already takes a slice of paths.
2. Read HEAD from the files. The reader in `bench.rs` handles a symbolic HEAD,
   a detached HEAD, a loose reference and `packed-refs`. It does **not** handle
   reftable, and it cuts at seven characters where Git lengthens the
   abbreviation in large repositories. It could not be a drop-in replacement
   without a fallback to the CLI for those cases.

None of these estimates was produced by pact's Criterion suite, because nothing
was implemented. They are sums of measured parts and must be treated as such.

## 6. Repository intelligence opportunity analysis

### What Git can tell pact, and what it cannot

| Level | Signal | Who provides it | Label |
|---|---|---|---|
| Repository, branch | is branch B's work already contained in A | Git: ancestry test | Verified |
| Commit | which commits fall inside a lease window | pact already: `commit-correlation` | Verified |
| Tree, file | which files a branch changed since it forked | Git: tree diff | Measured |
| Hunk | which line ranges of a file two branches both changed | Git: zero-context diff, then interval overlap | Measured |
| Hunk | would the two branches merge cleanly | Git: `merge-tree --write-tree`, or `gix` in memory | Measured |
| Change | did two agents write the same patch | Git: `patch-id` | Measured |
| Symbol | which function or type a hunk belongs to | **not Git**: needs a parser (tree-sitter or `ast-grep`) | Verified |
| Module, dependency | does a change break a caller elsewhere | **not Git**: needs the build, or a language server | Verified |
| Semantics | do two clean merges break each other's tests | **not Git**: only running the tests answers it; `pact merge --verify` does that today | Verified |

The six distinctions the brief asks about:

| Distinction | Detectable from Git alone? |
|---|---|
| Different files | yes |
| Different parts of one file | yes |
| Overlapping hunks | yes |
| Equivalent changes made independently | only if textually identical (`patch-id`); a near-duplicate is invisible |
| Textual against semantic conflict | Git sees only the textual one |
| Independent in Git, coupled in the application | no |

**Git-level independence is not semantic independence.** Two branches that
merge cleanly can still fail together. pact's protection against that is the
verify step, and nothing here replaces it.

### An offline prototype, on existing data

[`overlap.py`](gitoxide-native-engine/overlap.py) reads a finished run's
repository and task list and, with plain `git` commands, computes for every
pair of worker branches: shared files, overlapping hunks, a dry-run merge when
both forked from the same commit, identical patches, and each branch's changed
files against its bead's declared `files`.

| Over 41 pact-bench runs | Count | Label |
|---|---|---|
| Worker branches | 505 | Measured |
| Branch pairs | 3,260 | Measured |
| Pairs changing a common file | 90 | Measured |
| …of which overlap at hunk level | 0 | Measured |
| …of which fail a dry-run merge | 0 | Measured |
| Identical patches | 0 | Measured |
| Branches that changed a file outside their declared scope | 0 of 505 | Measured |
| Time for all 41 runs | 16.1 s, about 0.4 s per 15-branch run | Measured |

What this shows, and what it does not:

- **File-level overlap is a poor predictor.** All 90 file overlaps are the
  three beads that fill separate slots of `src/text.rs`. A warning at file
  level would have been wrong 90 times out of 90. Hunk overlap and the dry-run
  merge were right every time: no conflict was predicted and none happened.
- **Recall is unmeasured.** The workload contains no conflict, so the prototype
  was never asked to find one.
- **A first version of this script was wrong.** It attributed earlier branches'
  commits to later ones and reported 91% of pairs overlapping. Fork-point logic
  is easy to get wrong, with any Git engine.

**How often does the problem occur at all?** Replaying every two-parent merge
in history through `git merge-tree`: 4 of 67 merges in pact conflicted, 0 of 64
in recount. Three of pact's four are from 2026-08-07, before worktree fleets.
(Measured) On this evidence textual conflicts are uncommon in pact-coordinated
work, which is what leases are for.

### Suitable and unsuitable datasets

| Dataset | Suitable for | Lacks |
|---|---|---|
| pact-bench raw runs (41, local; exports [published](https://github.com/chussenot/pact-bench)) | scope, overlap, dry-run merge, timing | any conflict; any scope violation; the raw repositories are not published |
| pact and recount histories | base rate of conflicts; lease windows against commits | worker branches (deleted after merging), so no pairwise analysis |
| The four field-run repositories ([field-runs.md](field-runs.md)) | ledger and commits | not examined here: Unknown whether branches survive |
| Any run without a `files:` declaration per bead | overlap only | declared scope |

### State: on demand, or stored?

Everything above was computed on demand from the repository and the ledger in
under half a second per run. The object database is already a content-addressed
index of every tree and blob. No derived store is justified. (Measured)

A persistent structure would be justified only by a query that is both
frequent and slow, for example pairwise overlap across hundreds of live
branches on every `lease acquire`. Nothing in pact asks that today. (Inferred)

## 7. Fleet fluidity scenarios

Four levels are kept apart throughout:

```mermaid
flowchart LR
  O["Observation<br/>what the repository shows"] --> P["Prediction<br/>what will probably happen"]
  P --> R["Recommendation<br/>what pact suggests, with its reason"]
  R --> A["Automated action<br/>only under existing governance"]
```

Nothing below proposes the fourth level. Each entry lists the current
behaviour, its limit, the new signal, the possible behaviour (all Proposed),
the expected effect (all Unknown until measured), how recount would measure it,
and how it goes wrong.

**1. Two agents change overlapping code.**
Today: leases prevent it on leased paths; `interleaved-edits` and
`concurrent-discovery` report it afterwards.
Limit: nothing looks at unleased or wrongly leased overlap before the merge.
Signal: hunk overlap and a dry-run merge between live branches (observation).
Behaviour: `pact plan ready` annotates a branch "does not merge cleanly with
`<branch>`" (prediction).
Effect: fewer aborted merges.
Measure: `remerge` and conflict counts per run.
Risk: uncommitted work is invisible to a branch comparison; a clean dry run
says nothing about the tests.

**2. An agent holds a lease but changes files outside its declared scope.**
Today: `commit-correlation` finds commits no hold covered, after the fact.
Limit: the plan's `files:` list is never compared with what the branch changed.
Signal: branch diff against declared files (observation).
Behaviour: a finding at merge time naming the extra files.
Effect: unknown; 0 of 505 branches did this in the data.
Measure: count of beads with out-of-scope files, with coverage of beads that
declare a scope.
Risk: a `files:` list is an estimate. Lockfiles, generated files and tests
fall outside it legitimately.

**3. An agent finishes work another is waiting for.**
Today: `plan next` and the handoff tell the orchestrator.
Limit: "finished" is known from the tracker or a release, not from the branch.
Signal: the dependency's commits are, or are not, reachable from the waiter's
base (observation).
Behaviour: `plan next` says a ready bead's base is missing its dependency.
Effect: fewer starts on a stale base.
Measure: `started-before-dependency`, already a recount finding.
Risk: low; ancestry is exact.

**4. Several branches are ready, with different conflict risks.**
Today: `plan ready` lists them; the orchestrator picks.
Limit: no ordering information.
Signal: pairwise dry-run merges among the ready set (prediction).
Behaviour: a suggested order, with the pairs behind it shown (recommendation).
Effect: shorter integration.
Measure: makespan and merge lag, with `recount experiment`.
Risk: cost grows with the square of the ready set: 105 dry runs for 15
branches, about 0.25 s by CLI. Clean pairs can still fail verification.

**5. A merge queue builds up behind one problematic branch.**
Today: a red verdict reverts and holds the mutex; others wait.
Limit: nothing says which waiting branches are independent of the stuck one.
Signal: file and hunk disjointness from the stuck branch (observation).
Behaviour: name the branches that could land first.
Effect: less queue delay.
Measure: `merge-lag`, per bead.
Risk: this is the scenario where textual independence is most tempting and
least sufficient.

**6. An agent duplicates work already done.**
Today: `concurrent-discovery` flags two agents reading the same unwritten file.
Limit: nothing compares the results.
Signal: identical `patch-id`, or containment (observation).
Behaviour: a finding.
Effect: probably small: 0 identical patches in 3,260 pairs.
Measure: count of duplicate patches.
Risk: real duplicates are rarely identical text, so this misses most of them.

**7. Actual changes reveal a dependency the plan did not have.**
Today: undetected until a merge or a build fails.
Signal: branch B changes lines branch A's bead also changed, with no edge
between their beads (observation).
Behaviour: a finding proposing the edge, for the next plan.
Effect: better later plans, not a faster current run.
Measure: unplanned overlaps per run.
Risk: overlap is not dependency; a parser is needed for anything better.

**8. A handoff where the next agent must know exactly what changed.**
Today: `pact handoff` carries text; watch notices carry a diff of one file.
Limit: the receiver reconstructs the change set from the branch by hand.
Signal: the sender's commits and changed paths since its fork point
(observation).
Behaviour: `pact msg thread bead:<id>` appends the commit range and file list
to the handoff.
Effect: unknown, and Experiment D found no effect of a richer handoff on small
tasks ([experiment-d.md](adaptive-agent-fleet-engineering/experiment-d.md)).
Measure: receiver span and tokens, per edge.
Risk: more text for the receiver to read, for no gain on simple work.

## 8. Relationship with recount

recount stays what it is: offline, read-only, outside pact. Repository signals
fit it better than they fit pact, because they are evidence about a finished or
running fleet, not coordination.

| Measurement | Status | Kind | Sources | Main limitation |
|---|---|---|---|---|
| Time from close to landing | exists: `merge-lag` | derived | ledger | — |
| Integration attempts per merge | exists: `remerge`, `merge_count` | observed | `merged` rows | — |
| Rework after integration | exists: `reverted-merge` | observed | `merged` rows | only when a verify command ran |
| Conflicts at merge | partly: `conflicts` on `merged` rows | observed | ledger | only merges made by `pact merge` |
| Declared scope against actual changes | **new** | derived | plan, Git | null without a `files:` list or without the branch |
| Change overlap between agents | **new** | derived | Git | null once branches are deleted; committed work only |
| Predicted conflicts, and how many came true | **new** | derived | Git, `merged` rows | needs both branch tips to survive |
| Duplicate changes | **new** | derived | Git | identical text only: a proxy for duplication |
| Changes that block downstream work | **new** | derived | plan, Git | ancestry only |
| Time saved by early detection | not measurable in one run | — | — | only a controlled comparison can state it |

Each new figure follows the existing contract: `value`, `unit`, `kind`,
`sources`, `coverage`, `limitations`, and `null` when the branch, the plan or
the scope is missing. The largest coverage problem is concrete: **worker
branches are usually deleted after landing**, and then pairwise signals cannot
be reconstructed. A merge commit still records both parents, so per-branch
change sets survive; concurrent overlap does not, unless the tips are recorded
at merge time.

recount reads Git by CLI today and can keep doing so; it runs once per
analysis, where a spawn costs nothing that matters.

## 9. Architecture proposal

**No `GitBackend` trait.** (Proposed) The reasons:

- A trait with two implementations is justified when both will be used. The
  recommendation is to add none.
- The seam already exists as functions: `git_history.rs` for history and
  hashing, `merge.rs::git` for the merge. A future native reader for one call
  goes behind the existing function, with the CLI as its fallback.
- A second backend doubles the test surface for every layout pact supports
  (linked worktrees, bare repositories, submodules, shallow clones), and those
  are the cases where two Git implementations differ.

If repository signals are built, they belong in one small read-only module
that takes a repository and returns facts, called by `plan`, `merge` and
`audit`, and never on the lease path:

```mermaid
flowchart TB
  subgraph pact
    L["lease path<br/>HEAD, blob hash"] --> G["git CLI"]
    M["merge<br/>merge, commit, reset"] --> G
    S["repository signals (proposed)<br/>scope, overlap, dry-run merge"] --> G
    P["plan next / plan ready"] -.reads.-> S
  end
  subgraph recount
    F["friction export"] --> G2["git CLI"]
    X["recount experiment"] --> F
  end
  P -. "recommendations, with reasons" .-> O["orchestrator (a person or an agent)"]
  F -. "did it help?" .-> O
```

**Compatibility considerations**, each against the CLI pact uses now:

| Concern | With the CLI | With `gix` |
|---|---|---|
| Linked worktrees, bare repositories | handled by Git; pact's own topology code is tested on four layouts | supported for refs; pact's tests would need re-running on each |
| Submodules | Git handles them | not handled in checkout or merge |
| Shallow and partial clones | Git handles them | shallow supported; promisor remotes not |
| Configuration, attributes, ignore rules | exactly Git's | reimplemented; small differences are the documented risk |
| Hooks and signing | run | not run |
| reftable, SHA-256 | whatever the installed Git supports | not yet |
| Concurrent access by several agents | Git's own locking | loose-object writes are atomic by rename, as in Git (Inferred); reference transactions take the same lock files (Verified upstream) |
| Ordinary Git clients alongside | identical by definition | must be proven per operation |

## 10. Migration matrix

| Operation | `gix` readiness | Expected benefit | Complexity | Risk | Recommendation |
|---|---|---|---|---|---|
| Short HEAD | ready | 1.4 ms per command | low | low | **do not migrate**; if wanted, a `std` reader with CLI fallback |
| Blob hash and write | ready, filters unverified | 1.6 ms per path | low | medium (filters) | **do not migrate**; batch the CLI call first |
| Blob diff for watch | partial | 1.5 ms per notice | medium | medium (output differs) | keep CLI |
| History with paths | works, slower | negative | medium | high (not equivalent) | keep CLI |
| Status | partial | 1.3 ms per merge | medium | medium | keep CLI |
| Tracked or ignored | ready in parts | negligible | medium | medium | keep CLI |
| Dry-run merge | ready | 1.8 ms per pair | low | low to medium | keep CLI (`merge-tree`); revisit only if pairs number in the thousands |
| Merge into the working tree | not available | — | — | blocking | keep CLI indefinitely |
| Merge abort, reset | not available | — | — | blocking | keep CLI indefinitely |
| Commit with hooks and trailer | hooks not available | — | — | high | keep CLI indefinitely |
| Worktree listing | ready | negligible | low | low | keep CLI |

Against the five options in the brief: replace hot-path operations only — not
with `gix`; replace all reads — no; replace selected writes — no; keep the CLI
for merges — yes; own a native integration engine — no, and nothing measured
here argues for it.

## 11. Experimental plan

**Experiment 1, native lease hot path.** Partly done here, outside pact. If the
gate in section 13 opens: implement the `std` HEAD reader and the batched hash
behind the existing functions, then run `lease/roundtrip_acquire_release` and
`lease/acquire_many/{1,5,20}` before and after. Success: the batch of 20 falls
by 30% or more and no test in `tests/lease.rs` changes. A `gix` arm is only
worth adding if those two changes fall short.

**Experiment 2, native repository inspection.** Done for timing; failed for
equivalence. Before any reader replaces `git log`, a test must compare its
output with the CLI's on pact, recount and one repository with octopus merges,
renames and a shallow boundary, byte for byte after sorting. Rejection: any
difference not explained and accepted in writing.

**Experiment 3, repository-aware intelligence.** Done as a prototype
(section 6). Next step (Proposed): the same signals as recount figures, with
coverage, then run them over the field runs to learn the base rates.

**Experiment 4, fleet fluidity.** Not runnable yet, for one reason: no workload
contains conflicts.

| | |
|---|---|
| Hypothesis | With several branches ready, landing them in an order chosen from dry-run merges reduces integration time against the current order, without lowering verified tasks |
| Prediction to falsify | Makespan is lower in the treatment arm and the ranges do not overlap |
| Control | `pact plan ready` order as today |
| Treatment | the same, reordered by the fewest predicted conflicts first; the recommendation is shown, the orchestrator script follows it |
| Workload | pact-bench with a new tag: at least 4 pairs of beads that overlap at hunk level and at least 2 pairs that merge cleanly but fail tests together, so that textual prediction can be wrong |
| Sample | 5 runs per arm at the least, in a fixed alternating order |
| Constants | model, cap, machine, verify command, pact and recount versions, recorded as context rows |
| Primary metric | `run.time_to_last_verified_merge` |
| Guardrails | verified tasks, first-pass verification rate, output tokens per verified task |
| Also reported | conflicts per run, `remerge`, `reverted-merge`, predicted against actual conflicts |
| Confounders | merge order also changes which branch pays for a conflict; resolving a conflict is a model's work, and varies |
| Success | `recount experiment` returns `difference` in favour of treatment with no guardrail worse: L4 on that workload only |
| Rejection | overlapping ranges, or any guardrail worse. Then the signal stays an observation and no recommendation is built on it |

One dogfood run validates nothing, in either direction.

## 12. Risks and limitations

**Of adopting `gix`:**

| Risk | Evidence | Label |
|---|---|---|
| Dependency count | 34 crates today; a minimal `gix` resolves 121, the feature set used in the benchmark 161 | Measured |
| Build time | 13.2 s clean (98 CPU-seconds) for the minimal program; pact builds in 11.6 s (71 CPU-seconds) | Measured |
| Binary size | the minimal program is 3.0 MB (2.2 MB stripped); pact is 4.8 MB | Measured |
| It contradicts a standing practice | the `otel` and `mcp` features were written by hand to add no dependency ([Cargo.toml](../../../Cargo.toml)) | Verified |
| API churn | four breaking releases in two months | Verified |
| A second, incomplete Git inside pact | writes would stay on the CLI, so both would ship forever | Inferred |
| Divergence from the user's Git | hooks, filters, reftable, partial clones | Verified |
| Runtime memory | not measured | Unknown |

**Of repository intelligence:**

- **It may solve a rare problem.** 4 conflicts in 131 merges; none in the
  controlled runs. The frictions recount actually finds are waits, merge lag
  and late dispatch.
- **False confidence.** "Merges cleanly" will be read as "safe". It is not.
- **False alarms.** File-level overlap was wrong 90 times in 90.
- **Blind spots.** Uncommitted work, deleted branches, near-duplicates and
  everything semantic.
- **Cost growth.** Pairwise analysis is quadratic. It is cheap at 15 branches
  and unmeasured at 100.

**Of this study:** one machine; one repository of 699 commits (large
repositories were not tested, and both Git and `gix` behave differently there);
timing loops, not Criterion; `gix` code written in an afternoon, so its history
walk may be improvable; no conflict in the controlled dataset; filters, signing
and memory were not exercised.

## 13. Recommendations and decision gates

The two decisions are separate.

### A. Performance

**Recommendation: do not add `gix`. Do not build a backend abstraction.**
(Proposed)

| Gate | Opens when | Then |
|---|---|---|
| A1 | a field run shows lease latency or batched acquires costing a fleet measurable time | batch `hash-object`; consider the `std` HEAD reader with CLI fallback; measure with the existing Criterion suite |
| A2 | A1 was done and the lease path is still a measured problem | a `gix` arm for HEAD and blob writes only, behind a Cargo feature that is off by default, as `ui` is |
| A3 | upstream ships worktree-applying merge, reset, abort and hooks | reassess the merge path. Not before |

No bead is filed for A. Gate A1 has no evidence behind it today, and
performance.md already records why.

### B. Repository intelligence

**Recommendation: pursue it in small steps, as observation first, with the
`git` CLI, and mostly in recount.** (Proposed)

| Gate | Step | Passes when |
|---|---|---|
| B1 | recount reports declared scope against actual changes, branch overlap and dry-run merge results, as figures with coverage | the figures reproduce `overlap.py` on the 41 runs and are null, not zero, where branches are gone |
| B2 | a pact-bench workload with seeded hunk overlaps and seeded semantic conflicts | a dry-run merge predicts the textual ones and, as designed, misses the semantic ones |
| B3 | Experiment 4 | L4 on that workload |
| B4 | a recommendation in `pact plan ready` | only after B3, and only as a recommendation with its reason shown |

**Status, 2026-12-15.** B1 is done (recount `recount-e16.4`): the figures
reproduce the prototype on the 41 runs. B2 passes: on workload v3 a dry-run
merge predicts the six seeded textual conflicts and misses the two semantic
pairs. B3 was redesigned before any run, because a conflicting merge attempt
costs 0.03 s and order removes no conflict; the experiment that replaced it (a
worker merging the mainline before it commits) reached L4 on that workload. See
[Experiment E](adaptive-agent-fleet-engineering/experiment-e.md). B4 stays
closed.

B1 was tracked as recount `recount-e16.4`; B2 and B3 as pact `pact-efb`. B4 has no
bead and gets one only if B3 passes.

Nothing in B acts automatically, and nothing in B needs `gix`. If B3 passes and
pair counts later make CLI spawns a measured cost, gate A2 is where `gix`'s
in-memory merge would be considered: it was 4 times faster per pair here.

### The central question

Could gitoxide help pact move from knowing what agents declare to
understanding what happens in the repository? The understanding is reachable,
and worth testing. gitoxide is not what makes it reachable: Git already
answers these questions, quickly enough, through the interface pact uses now.
What is missing is not an engine. It is a workload that contains the problem,
and an experiment that shows the knowledge helps.
