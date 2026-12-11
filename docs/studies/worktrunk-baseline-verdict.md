---
title: A baseline-aware verify verdict for worktrunk's pre-merge hook
description: Design spike pact-02v.3 — how pact merge's "did this merge add a failure" verdict can be offered as a command a wt pre-merge hook calls, without pact calling wt and without a second copy of merge.rs.
audience: contributors
---

# A baseline-aware verify verdict for `pre-merge`

**Question** ([`pact-02v.3`](worktrunk.md#follow-ups)). `wt merge` verifies before
it advances the target. Its `pre-merge` hook runs on the rebased candidate in the
agent's own worktree, and the fast-forward is a compare-and-swap. That keeps the
shared branch at a tested state. But its gate is absolute: on a branch that is
already red, every landing blocks. That is the livelock `src/merge.rs` records:
three regressions in 15 minutes, then 25 minutes with no merge landing.
`pact merge --verify` escapes it by re-running the verification on the pre-merge
base and landing when the candidate's failures are a subset of the base's. Can
that verdict be offered to a hook?

**Answer: yes, as one small command, `pact verify`.** The rest of this page is its
design: the interface, where the baseline runs, what it costs, how unattributable
output stays conservative, and how it shares `merge.rs`'s code. Building it waits
on [`pact-02v.1`](worktrunk.md#follow-ups), the field run that decides whether
fleets land with `wt land` at all.

## Interface

```sh
pact verify --against <rev> -- <command>
```

Run from the candidate's checkout: in a `pre-merge` hook, the agent's own worktree
with the rebased candidate in it. `<rev>` is the target as the hook sees it, for
example `{{ target }}` in worktrunk's template variables. It reads no ledger and
calls no `wt`.

| Exit | Meaning |
|---|---|
| 0 | the candidate passed, **or** it failed only tests the base already fails (`landed-on-red` in `pact merge`'s vocabulary) |
| 1 | the candidate added a failure the base does not have, or its failure could not be attributed to named tests |
| 5 | usage error |

Stdout carries the verdict and, as on a `merged` row (`pact-15d`), the failing test
names before and after, at most 20 each. `--json` carries `verdict`,
`failing_before`, `failing_after` and `verify_secs`. A hook needs only the exit
code: `pre-merge = "pact verify --against {{ target }} -- cargo test"`.

**It writes no ledger row.** It answers a question, and a question must not mutate.
The landing it permits is recorded where landings already are: the `land` alias's
mutex rows and the signed commits. Whether a landed-on-red verdict deserves a row
of its own is a question for after the field run, once it is known how often
`wt land` lands on red.

## Where the baseline runs

**In a temporary detached worktree of `<rev>`**, created with
`git worktree add --detach`, and removed when the command exits, on every path.
The alternatives fail on their own terms:

- **The target's own checkout** may not exist (worktrunk's bare layouts have none),
  may be dirty, or may be another agent's working directory. A verdict that resets
  somebody else's checkout to run a baseline is the data loss `merge.rs`'s
  coordination-state guard exists to prevent.
- **Resetting the candidate's worktree to `<rev>`** and back would leave the
  worktree in the wrong state if the process were killed in between, and it is the
  very tree the hook is about to land.

**The build cache needs a separate directory.** The Experiment B pilot measured the
trap: one `CARGO_TARGET_DIR` shared by two checkouts made cargo, which judges a
path crate fresh by mtimes, serve one checkout's build to another, and a correct
commit failed on "running 0 tests". The baseline therefore never shares the
candidate's target. Seeding it with a copy (`cp --reflink=auto`, as the pilot
harness does) keeps the dependencies warm. `pact verify` is command-agnostic and
cannot know where a build cache lives, so the copy is the caller's: the command
sets `PACT_VERIFY_BASELINE=1` in the baseline run's environment, and a hook that
cares picks its cache from it.

## Cost

The same as `pact merge --verify`: **one run on the green path, two on the red
path only.** The baseline runs only when the candidate fails. On a green branch,
the common case, a hook pays nothing extra. On a red branch it pays a second suite
run per landing, which is the price of landing at all: the alternative is the
livelock.

Under `wt land` the baseline is per agent rather than per merge batch. N agents
landing onto one red branch run N baselines of nearly the same commit, where
`pact merge` would have run one per batch. If the field run shows that cost
matters, the baseline's failing set can be cached by commit id under
`.pact/verify/<rev>.json`: the same commit fails the same tests for the same
command, and the cache key is a fact rather than a guess. This is left out of the
first version.

## Unattributable output stays unproven

`merge.rs` lands on red only when the candidate's failures are a **non-empty**
subset of the base's. An empty set is a subset of everything, so a command that
exits 1 with no libtest report (`make: *** Error 1`) would otherwise land
trivially. `pact verify` keeps that rule unchanged: a failure it cannot attribute
to named tests is exit 1, and the output says that the failure could not be
attributed, not that the candidate added a failure.

## Shared code, not a second copy

`merge.rs` already holds every piece: `Verified`, `run_verify`, `failing_tests`, and
the subset rule inline in `merge_while_held`. The change moves them, without
altering them, into a new `src/verify.rs`:

```rust
pub struct Verified { pub passed: bool, pub failures: BTreeSet<String>, pub secs: f64 }
pub fn run(dir: &Path, command: &str, env: &[(&str, &str)]) -> Result<Verified>;
pub enum Verdict { Green, AddsNothing, Adds(Vec<String>), Unproven }
pub fn judge(post: &Verified, base: Option<&Verified>) -> Verdict;
```

`merge_while_held` calls `verify::judge` where it now tests the subset inline, and
keeps everything that is about the merge: the reset, the reapply, the mutex. `pact
verify` is `run`, a temporary worktree, `run` again on the red path, then `judge`.
A test pins the equivalence: the existing `merge.rs` cases for green, landed on
red, adds a failure and unattributable output, asserted through `judge` directly.

## Decision

Build it after `pact-02v.1`, and only if that field run lands with `wt land`
(`pact-02v.7`). The design costs about 150 lines, most of them moved rather than
written: a new subcommand, `src/verify.rs`, and one CLI test per verdict using a
real temporary worktree. Until it exists, the
[worktrunk study's rule](worktrunk.md#how-it-should-be-wired) stands: use `wt land`
only where the branch is kept green by something else, or with no test gate in
`pre-merge`.
