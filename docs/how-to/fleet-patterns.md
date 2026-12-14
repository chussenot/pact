---
title: Fleet patterns
description: How to run a fleet on pact — the orchestrated-wave topology, what it buys, and the two rules it exists to make possible.
audience: orchestrators
---

# Fleet patterns

pact does not require any particular way of running a fleet. This page describes
the one shape that has been measured, and what you have to do to get its
benefits.

Not a requirement: unorchestrated peers, long-running agents and single-agent use
are all legitimate. This is the shape with evidence behind it, so the next fleet
starts from something better than a guess.

For the numbers — which runs, how many agents, what each measured — see
[studies/field-runs.md](../explanation/studies/field-runs.md).

## Recording the constraints a run ran under

**Do this before you spawn the first agent.** A fleet's log records what it did,
never what it was told, and the two are indistinguishable afterwards — see
[audit.md, "what the log cannot tell you"](../reference/audit.md#what-the-log-cannot-tell-you)
for the case where an audit read a top-down instruction as an emergent
mechanism and built a feature recommendation on it.

```bash
pact context set commit-policy none
pact context set scheduler pre-serialized
pact context set topology-expectation worktrees
```

Keys are free-form. This is the starter vocabulary, and it covers the three
things an auditor most often has to guess:

| Key | Values | What it stops a reader inferring |
|---|---|---|
| `commit-policy` | `none`, `per-task`, `orchestrator-only` | that holds without commits are agents failing to commit, when they were told not to. `none` and `orchestrator-only` make `--check commit-correlation` report `correlation not evaluated` rather than findings |
| `scheduler` | `waves`, `free-run`, `pre-serialized` | that repeated holds on one file were contention pact arbitrated, when the harness had already ordered them |
| `concurrency-cap` | an integer | a fleet that ran 3 wide because it was told to, read as one that could not run wider |
| `fleet-state` | `running`, `paused` | a long silence in the ledger read as a stall, when the orchestrator had paused the fleet (usage limit, user away) |
| `topology-expectation` | `worktrees`, `main`, `any` | nothing — but `--check topology` reads it when `--expect` is absent, so the run is audited against what it declared instead of what someone remembers |

[`pact plan lint`](../reference/plan.md) warns when the log holds no `context` row at all
(`no_context` in `--json`), because on the 2026-12-08 run neither of two ledgers
had one and the audit had to guess every constraint above.

Anything else is an operator note, and worth writing when it is the kind of thing
you would otherwise put in a message to yourself:

```bash
pact context set note "agents told to leave the tree dirty for human review"
```

Setting a key again records the new value and keeps the old row. A run that
changed policy mid-flight changed it, and that is history worth having.

**Put these lines in the orchestrator's own prompt template, not in a runbook.**
The orchestrator is the one process that exists before the fleet and outlives it,
and a step that lives only in a human's memory is a step that is skipped on the
run that most needs it. In the pattern below, the context rows go in at step 0 —
before the worktrees, because they describe the decision that chose the topology.

## The orchestrated-wave pattern

**0. The orchestrator records the run's constraints** (above), so the log it is
about to fill can be read back without guessing.


One orchestrator, agents in waves, one git worktree per agent per wave.

1. **The orchestrator creates one worktree per agent**, per wave, on its own
   branch.
2. **Agents lease through the shared namespace.** Leases are keyed on
   repo-relative paths, so a lease taken in any worktree contends correctly with
   every other. Nothing extra to configure.
3. **Agents commit in their own worktree**, so `git blame` attributes work to the
   agent that did it.
4. **The orchestrator merges each worktree at wave end**, one merge commit per
   worktree per wave, then checkpoints `.pact/events.jsonl`,
   `.pact/messages.jsonl` and `.beads/interactions.jsonl` in a `chore:` commit for
   the wave.
5. **The orchestrator acts under its own `PACT_AGENT` and `BEADS_ACTOR`**, so its
   merges and checkpoints are not attributed to any worker.
6. **The spawner declares `PACT_MODEL` and `PACT_HARNESS` beside `PACT_AGENT`**,
   so every row the agent writes can say what wrote it. See below.

**Dispatch and merge from the plan, not from memory.** `pact plan ready` is
read-only and answers both questions at once: which beads can start now, and which
branches are finished but not merged, with the one `pact merge ... --verify` line
that lands them. On 2026-12-08, 22 beads waited 10 minutes or more between becoming
ready and being dispatched. Work a gate bead files after the plan was linted goes in
with `pact plan add <bead> --from <gate-bead>`, so its origin is recorded instead of
leaving 95 of 165 beads outside the plan. See [plan.md](../reference/plan.md).

**When a slot frees, ask `pact plan next --manifest <plan>`.** It ranks the ready set
— critical path first, then oldest — and puts last any bead whose declared files are
under a live lease, naming the holder. When two candidates tie on both, the bead id
decides, and the later one says so (`tied with <id> on chain and age: ordered by
id`): that order is not a judgement, so overrule it freely. With `--manifest` it
also lists paths leased under a bead whose entry does not name them (`held outside
the manifest`, `--json`'s `outside_manifest`): often legitimate — a contract change
reaches its callers — but invisible to the plan unless said (`pact-whf`). Take the first candidate with an empty `held`,
or overrule it: the ranking is advice, and what you did instead is visible in the
ledger. Record the run's thresholds before the first spawn, so the ranking, `plan
ready` and `doctor` can report against them and recount can say which policy was in
force:

```bash
pact context set policy.concurrency-cap 4
pact context set policy.dispatch-max 20m
pact context set policy.merge-lag-max 30m
pact context set policy.retry-max 2
```

pact records no dispatch, so `plan next` estimates attempts in flight from live
leases. **Have each worker acquire as its first act**: an agent spawned but not yet
holding anything is invisible to the count, and its bead is still offered. Spawning
the next agent before the last one has acquired is the one way to oversubscribe the
cap.

## Put the bead id at the front of the lease note

```bash
pact lease acquire src/join.rs --ttl 90m --bead recount-hwk.31 \
  --note "the scoring join and its evidence"

# identical, and what two fleets typed by hand before the flag existed:
pact lease acquire src/join.rs --ttl 90m \
  --note "recount-hwk.31: the scoring join and its evidence"
```

**Id, colon, purpose.** `--bead` puts the id at the front of the note for you, so
the two forms above produce the same lease — the same note text in `lease ls`,
`pact log` and `agents --for`, and the same structured `bead` field on the event.
Use the flag; it is the same convention with no way to misspell it. There is no `--bead` flag, and the convention is not a
habit pact merely tolerates: when it writes the lease event, pact reads the first
bead-shaped token out of the note and records it as its own `bead` field on the
row. `pact audit --check claim-lease-divergence` reads that field to ask whether
the agent holding a path is the agent bd assigned the bead to.

The grammar it looks for is `<prefix>-<exactly three alnum>` with optional `.N`
suffixes — `pact-mqw`, `pact-mqw.4`, `recount-hwk.31` — which is what both bd and
br generate. Ordinary hyphenated prose does not match, because its second
component is almost never exactly three characters. It takes the FIRST match, so
put the id first and the sentence after it.

A note without an id still works and still reads well; the hold is simply counted
under "named no bead in their note, so there was nothing to cross-check". One
26-agent run put ids in notes this way across 83 claims with no enforcement at
all, which is the evidence that the convention is the natural one rather than an
imposition.

Why not a flag: `--bead` would mean a seventh positional parameter threaded
through `acquire`, `acquire_inner`, `acquire_many` and their two `Store` impls —
67 call sites — to record something the note already carries correctly. Parsing
it once at write time gets the structured field without any of that, and gets one
thing a flag would not: the parse is dated. A later change to the id grammar
cannot retroactively reinterpret what an old hold was for.

## Is the fleet still moving?

```console
$ pact doctor | grep 'fleet liveness'
! fleet liveness: 12 agent(s) holding 14 lease(s); 7 quiet past half their TTL,
  1 of those committing under the path they hold. 6 quiet with NO commit under
  their path — longest 41m0s: bedstone, damsel, gudgeon, headrace, hopper,
  penstock. …
```

**A stopped fleet and a working one look identical in the ledger, and that is
structural rather than an oversight.** Every signal pact has is a mutation of its
own state: an agent doing one deep change to one file emits no lease, no message
and no context row between acquire and release. So silence means both things, and
`--check stale-holds` cannot tell you which until the TTLs run out — 45 minutes
after the fleet effectively stopped, on the default.

The one signal that separates them is whether a quiet holder has **committed under
the path it holds** since taking it. That is why the warning above fires on the
combination and not on quiet alone: 23% of this repository's completed holds ran
past half their TTL, so a bare quiet-holder alarm accuses a quarter of ordinary
work.

`lease ls` and `pact ui` label a quiet holder `SUSPECT: quiet 8m12s` without
consulting git, because that costs a `git log` and they run on the dashboard's
refresh path. `pact doctor` can afford it, and asks the same question
`pact lease sweep --suspect` asks before reclaiming — so the two never disagree
about whether a quiet agent is working.

Run it when a wave has gone unusually silent. If agents really have stopped,
`pact lease sweep --suspect` reclaims their paths and spares any that is still
committing.

**When the orchestrator itself was interrupted** (usage limit, compaction, user
away), sweep before you re-dispatch: the agents it was driving stopped with it,
and their leases keep reading live until the TTL, which on the 2026-12-08 run left
13 leases expired under one fleet. **An agent you stopped on purpose is not
suspect yet** — it was working seconds ago — so reclaim it by name:
`pact lease sweep --holder <agent> --reason "stopped at the usage limit"`. The row
is a `reclaimed`, naming the displaced holder, not a `--steal`. See
[leases.md](../explanation/leases.md#reclaiming-a-hold-whose-holder-is-gone).

## Inheritance: `pact handoff`

```bash
# closing a bead that others depend on
pact handoff recount-hwk.31 --confidence high \
  --findings "The scoring join owns its arena; do not free it in the caller. \
              Verified against the 340-case corpus."

# starting a claimed bead
pact msg thread bead:recount-hwk.44
```

**In an orchestratorless run, nobody is holding the shape of the work.** An agent
finishes a bead, closes it, and exits — and everything it learned exits with it.
The agent that picks up the dependent bead an hour later starts from the bead
description, the diff, and whatever it can infer. In the runs so far that
knowledge moved through prose in a commit message, or through luck.

Messaging could not fix this, and the reason is structural rather than a gap in
messaging: **`pact msg send` needs a recipient, and the recipient does not exist
yet.** So a handoff is addressed to the *work* — the thread `bead:<dependent-id>`
— which outlives everyone, the way `--to-owner-of` addresses a path that outlives
its holder. One message per dependent, along the edges
[`pact plan lint`](../reference/plan.md) snapshotted.

`--confidence` is the same three tiers `recount` reports for testimony,
deliberately: a fleet reading `medium` on an inherited finding and `medium` on a
joined transcript should be reading one scale rather than two it has to convert
between.

### Structured fields: an experiment, not a requirement

Four optional flags split a handoff into parts: `--state` (what is done and where
it lives), `--evidence` (what was run and what it showed), `--remaining` (what is
not done) and `--accept` (how the next agent can check the work). Each takes text
or `@file`, like `--findings`. They are appended to the body as labelled
sections, so `pact msg thread` reads the same, and stored as `handoff_state`,
`handoff_evidence`, `handoff_remaining` and `handoff_acceptance` on the message
row, so a program reading `.pact/messages.jsonl` need not parse the prose.

`--findings` alone stays a complete handoff, and the protocol block `pact init`
writes does not mention these flags. Whether they reduce rediscovery by the
inheritor is the fleet study's Experiment D; a fleet uses them because its spawn
prompt asks for them, and the experiment compares that against free text.

### It is inheritance, not ceremony

It never blocks, never gates a close, and nothing waits on it. **A bead with
nothing worth saying should send nothing**, and that is a legitimate outcome
rather than a lapse.

That restraint is the whole reason to expect it to survive. pact's own history is
a list of ceremonies agents did not perform — one renewal in 153 events, four
messages between 28 agents across three runs — and anything costing a turn while
producing nothing the agent was asked for does not get done. A handoff is cheap,
optional, and in the sender's own interest, because the agent it saves is usually
a later instance of the same fleet on the same problem.

`pact audit` prints a coverage line: how many beads with dependents left findings,
and which did not. A count, never a verdict.

### What pact cannot tell you

`pact merge` notes on stderr a merged bead that has dependents and left no handoff,
and so does `pact lease release --all` for the beads its holds' notes name — the
worker who has the findings is told, not only the orchestrator (`pact-804`). Both
because on 2026-12-08 `.pact/read/` was empty in both repositories: nothing
recorded that any handoff was read. The `pact audit` summary now prints
`handoffs read N of M` (see [audit.md](../reference/audit.md)).

**Whether anyone read it, beyond this machine.** Read state is machine-local — `.pact/read/` is
gitignored for the same reason lock files are — so `pact audit` reports what was
*sent* and makes no claim about what was consumed. It would be easy to imply
otherwise and it would be false.

The only durable evidence of consumption is an agent saying so where it travels:
a bead close reason that references the handoff, a commit message that cites it.
If you want consumption to be auditable, that is where to put it.

### The orchestrator inherits too

Handoffs are addressed to a bead, so they route to whoever picks that bead up.
The orchestrator picks up no bead — and then writes the shared skeleton the next
wave builds on, which is precisely the code a previous wave's findings were about.

That gap has a cost on the record. On the modmill proving-ground run the
orchestrator pre-wired shared code without reading the findings the prior wave
had handed to the beads that code serves, and shipped a bug a worker had already
found and written down.

**`pact msg inbox` will not show them**, and that is by construction rather than
an oversight: a handoff is posted with no recipient, because the agent who will
inherit the bead may not exist yet. The thread key is the only route to one.

So before writing anything the next wave depends on, read the thread for each
bead your skeleton serves:

```bash
pact msg thread bead:<id>
```

The rule is the same one the workers follow — read before you write, not after —
but the orchestrator has to go and fetch it by bead, because there is no inbox
that will hand it over. If the skeleton spans several beads, that is several
`msg thread` calls, and it is still cheaper than the bug.

## Declare what you launched

```bash
PACT_AGENT=agent-03 \
BEADS_ACTOR=agent-03 \
PACT_HARNESS=claude-code \
PACT_MODEL=sonnet-4-6 \
  claude -p "$PROMPT" \
    --settings '{"includeCoAuthoredBy":false,"attribution":{"commit":"","pr":""}}'
```

The `--settings` line is there because headless `claude -p` adds a
`Co-Authored-By` trailer to the commits it makes by default, and a worker cannot
take it off afterwards: the protocol forbids `--amend`. In one fleet run three of
four worker commits carried it; the fourth, spawned with that setting, did not
(`pact-fw5`). Leave it out if your repository wants the trailer.

Two of these are new, and the argument for them is the argument for `BEADS_ACTOR`:
**the spawner is the only party that knows, at the only moment the knowledge is
free.** It just chose a model and a harness. The agent cannot reliably find out
what it is running, pact will not guess, and by the time anyone wants the answer —
reading `pact audit` after the run — the process is gone.

`PACT_HARNESS` is optional where pact can fingerprint the harness
([harness-detection.md](../explanation/harness-detection.md) lists what it recognises, which
today is Claude Code and nothing else). `PACT_MODEL` is never optional, because
there is nothing to fingerprint: pact records a **declaration** and marks it as
one everywhere it renders it. A wrong declaration is worse than an absent one, so
declare what you actually requested and nothing else.

What you get: a `VIA` column in `pact lease ls` and `pact ui`, `model X (declared)`
in the per-agent audit table, a `models by events` line that shows a run meant to
be uniform that was not, and refusals that read

```
lease on src/api.rs is held by agent-01 [claude-code, sonnet-4-6] on branch wt/w3
```

instead of naming only `agent-01`.

### `PACT_RUN` and `PACT_ATTEMPT` — name the workflow and the try

```bash
PACT_RUN=2026-12-10-auth PACT_ATTEMPT=1 PACT_AGENT=agent-03 … claude -p "$PROMPT"
```

The spawner knows which run it is executing and whether this is the first
dispatch of an agent at its bead or a retry after the last one ended without a
landing; nothing else does. Both are stamped on every row the agent writes and
absent when unset. Re-dispatching a bead to a new agent, or after an expiry, is
the next attempt; a renewal or a resumed session is the same one. Running
`pact context set run <id>` as well records the run once for agents that declared
nothing.

### `PACT_HARNESS_SUBAGENT` — declare it, or leave it unset

`recount` can join a pact event to the exact harness transcript that produced it,
rather than inferring it topologically, when the event carries
`harness_subagent`. Like every other field here it is a **declaration**: pact
reads the environment variable and nothing else.

**Set it only if your harness or spawner tells you the id.** Some do; the one
pact can fingerprint today does not — measured on Claude Code 2.1.235
(2026-08-19), a spawned agent's environment is identical to its parent's and its
own id is nowhere in it, and the orchestrator does not know it at spawn time
either.

**Do not go looking for it on disk.** The id names a transcript file, so an agent
could in principle find its own by rummaging through the harness's state
directory — and that is exactly the sort of thing pact does not do and does not
ask you to do. It is a reverse-engineered private layout, it is one refactor from
breaking, and an agent reading its harness's internals to label its own log
entries is a coupling nobody wants to own. Absence is the honest signal.

Leave it unset and nothing is lost that was ever really there: `recount` uses the
topological join it has always used, and reports the confidence tier that says
which one it took. Never invent a value — a wrong key produces a confident join to
the wrong transcript, which is strictly worse than an honest inference.

Three files, three reasons, and all of them need committing.

`.pact/events.jsonl` is pact's own coordination history — who held what, and the
only thing it cannot derive.

`.pact/messages.jsonl` is what agents said to each other. It is committed for the
same reason the event log is, and a wave that forgets it produces a history that
can be asked who held a path but never who was warned about it. Both files are
append-only, so `pact init` gives both `merge=union` in `.gitattributes` — without
that, this very pattern conflicts on every wave, in the file agents use to warn
each other.

`.beads/interactions.jsonl` is bd's audit sidecar — and since 0.9.0 it is also the
**only** thing pact reads from bd, so a wave that forgets it leaves
[`--check claim-lease-divergence`](../reference/audit.md#--check-claim-lease-divergence) with
nothing to check against. It is off by default; turn it on with `bd config set
audit.enabled true` before the first wave, not after — bd records from that point
and not retroactively, so enabling it afterwards buys the next run, never this one.

**The read cursors are the one thing that stays local.** `.pact/read/<agent>.json`
is per-machine by nature, and committing it would have every clone inherit its
peers' read state. Sharing *who said what* while keeping *who has read it* local is
the line, and it is where `.pact/leases/` and `.pact/waits/` sit too: live runtime
state nobody else should be resolving merges against.

### What it buys

Measured against an unorchestrated build of comparable size: commit provenance
per agent instead of one squashed commit, one bd actor per agent instead of a
single collapsed git identity, and worst-case contention down from eight agents on
one file to three holds on the busiest path.

**One agent per checkout is also what makes read acknowledgement work.** Read
cursors live under `.pact/read/`, which is shared through the same resolution the
leases use, so every agent in a wave can see whether a peer has read a message —
[messaging.md](../explanation/messaging.md#this-narrows-pact-rnc17-and-says-so-rather-than-inheriting-it-quietly)
explains why that is a property of the topology rather than a guarantee pact makes
everywhere. A fleet split across two machines loses it.

**Designing the module tree is fleet planning.** That contention spread was not
luck — the file layout was chosen so concurrent agents would mostly own different
files. It is worth doing deliberately, and `pact audit`'s most-contended-paths
output tells you afterwards whether it worked.

## The three rules that make the record trustworthy

Each was learned by getting it wrong, and none is enforced.

### Commit before you release

A lease released while the work is still uncommitted breaks the one binding the
log exists to prove. In one run a fix landed 99 seconds after its author had
already let the file go, and
[`--check commit-correlation`](../reference/audit.md#--check-commit-correlation) reports it as a
commit no hold covered.

Commit, then release.

### Run pact from the worktree the edits happen in

Agents inherit the orchestrator's working directory unless told otherwise, so it
is easy to end up editing in a worktree while every lease is taken from the main
checkout. It *works* — repo-relative keys make the namespace correct either way —
but the lease/edit binding then rests on convention rather than record.

`invoked_from` on every event is what makes it checkable, and
[`--check topology --expect worktrees`](../reference/audit.md#--check-topology---expect-worktreesmainany)
turns it into a gate.

### The orchestrator holds leases too

The protocol block `pact init` writes addresses *agents*. The orchestrator reads
the same file, but it has no bead, no wave and no claim, and nothing in that
block is written to it — so "lease anything you WRITE" reads as somebody else's
rule, and scaffolding reads as exempt.

It is not exempt, and the orchestrator is the worst participant to have exempt.
It is the one with the broadest write access: shared skeletons, pre-wiring,
merges, checkpoints, README. Its commits are the ones most likely to land
underneath somebody's in-flight work.

Measured on the modmill proving-ground run:
[`--check commit-correlation`](../reference/audit.md#--check-commit-correlation) found 12
commits no hold covered, and **every one was the orchestrator's**, writing shared
code with no lease held — a real violation of the rule that same orchestrator had
written into all 16 of its workers' prompts, and which all 16 followed.

So: lease the skeleton before you write it, release it when the wave starts.
Being the participant who merges does not make you the participant who cannot
collide.

Two things make this easy to miss, and neither is a licence:

- **`--allow-main` excuses the orchestrator from `--check topology`**, because
  acting from the main checkout is correct for merges and checkpoints. That is an
  exemption from one check about *where you run pact*, not from holding leases.
- **A green `commit-correlation` does not mean your commits were covered.** The
  check asks whether *anyone* held a path when a commit landed, not whether the
  commit's author did — so an unleased commit hides behind compliant peers, and
  hides better the better they behave. `git commit --trailer
  Pact-Agent=$PACT_AGENT` is what closes that gap, for the orchestrator exactly as
  for everyone else.

## Reserved keys: leasing something that is not a file

Agents invented this before pact had a word for it. In the quern run, three holds were
taken on `.beads` — a directory, not a file — to serialize the agents' own `bd` writes
so two of them would not mutate the store at once. It worked. It was the only non-file
path leased in 57 acquires, and nobody had told them to do it.

A lease is keyed on a path, so it has always been able to stand for something other
than a file. The convention now has a home:

```bash
pact lease acquire .pact/internal/beads-writes --ttl 120 \
  --note "bd close for wave 2"
```

**`.pact/internal/<purpose>` is the reserved namespace.** Anything under it is a
mutex, not a claim on a file, and `pact audit` labels it as one — see below. A
trailing slash works too (`shared-fixtures/`), which is how an agent already spells
"this whole directory" for `pact watch`.

**Short TTLs are correct here, and are not a smell.** The observed idiom was 20 to 180
seconds — long enough for a `bd close`, short enough that a crashed holder blocks
nobody. Letting such a lease lapse instead of releasing it is a legitimate
fire-and-forget: `pact audit` reports expiry-ended holds separately and says so when
their TTL was short, precisely so this pattern does not read as three abandoned
leases.

Why it matters for the record: before this, a mutex hold sat in audit's **most
contended paths** table competing with real source files, and in the quern run `.beads`
ranked second there — above every file it outranked on hold count alone. Mutexes now
sort below files and carry a `[mutex, not a file]` label. They are still reported and
still counted per agent; they are simply not pretending to be file contention.

One honest limit: audit classifies from the path recorded in the log and deliberately
never touches the filesystem, because a log describes a repository state that may no
longer exist and a `stat` would let the same log produce different reports on
different days. A bare directory name like `.beads` carries no marker, so **quern's
own log cannot be reclassified after the fact**. New runs using the reserved prefix
get clean statistics; a legacy bare-directory lease keeps appearing as an ordinary
path.

## The merge mutex: `pact merge`

The reserved-key pattern above has one use common enough to have earned its own
command. Somebody has to merge each worktree into the shared branch, and the shared
branch has to be serialized.

```bash
pact merge wt/wheelwright-millrace-ulk --verify 'cargo test --release'
```

### Who can run it, which is not everybody

**`pact merge` merges into the branch you are currently on**, and that one fact
decides who can run it.

In the one-worktree-per-agent topology above, somebody is sitting in the main
checkout on `master` — pact's own docs say so, and `audit --check topology` has
`--allow-main` precisely because of it. git then refuses every other worktree a
checkout of that branch:

```console
$ cd wt/probe && git checkout master
fatal: 'master' is already used by worktree at '/home/you/project'
```

So **an agent in a worktree cannot self-merge**: it cannot get onto the target
branch to merge into it. This was reproduced on a probe worktree before wave 0 of
a 26-agent run, which is why that run used orchestrator-side merges throughout —
27 of them, all through `pact merge --verify`, and the pattern held.

That is the answer for a worktree fleet: **the merges are the orchestrator's**, run
from the main checkout, one per worktree per wave. Self-merge is for the other
shape — a fleet where nobody holds the shared branch, so each agent can check it
out to merge into it.

pact could have grown a temporary detached worktree to merge in from anywhere. It
has not, because no fleet has needed it: the topology that makes self-merge
impossible is the same topology that has an orchestrator to do the merging.

### A red shared branch is not a reason to hold your merge

`pact merge --verify` asks **whether your merge added a failure**, not whether the
branch is green. If the branch was already failing for somebody else's reason and
your merge adds nothing new, pact lands it, says so on stderr, and releases the
mutex. Only a failure you introduced is reverted, and only then is the mutex kept.

That is worth stating out loud because agents reliably reason their way to the
opposite. Four agents in one 12-agent fleet independently parked finished, tested,
committed work rather than merge onto a red master, each describing the mechanic
correctly:

```
"Holding off on pact merge for both until master goes green, since merging onto a
 master that's already red for a different reason would get reverted and muddy the
 audit trail."

"merging now would falsely go red due to their unrelated unfixed bug"
```

They were not ignoring the rule. **The rule did not exist yet where they could
read it** — it was written 38 minutes after the first of them parked, and reached
only the next cohort's spawn prompt. One of the four was holding four finished
fixes, two of them repaired regressions.

It now lives in the protocol block `pact init` syncs into every repository, so it
reaches fleets rather than the one that learned it.

### File-disjoint is not build-disjoint

`pact plan lint` guarantees that two entries in one wave do not write the same
**file**. That is not the same as their being able to land apart.

Two agents in one wave, both lint-clean and file-disjoint: one added a field to a
struct in `src/model.rs`, the other wrote a test constructing that struct as a
literal. Each branch verifies alone in its own worktree. Merged one at a time, in
either order, the first one fails `--verify` and is reverted:

```
error[E0063]: missing field `declined` in initializer of `model::SessionMeta`
```

Only the pair together compiles. So merge them together:

```bash
pact merge wt/honesty wt/cmdat --verify 'cargo test'
```

Several branches are merged under **one** mutex and proved by **one** verification
run over the combined result. Each keeps its own merge commit, so the log still
says which branches were in it — which is what assembling them on a scratch branch
by hand loses. On failure all of them are reverted together, and a conflict partway
through unwinds the ones already merged rather than leaving half a batch on the
shared branch.

A wave barrier is where this surfaces, and no manifest can predict it: pact cannot
see from a list of paths that one entry's struct is the other entry's literal.

**Merge everything finished together, not one branch at a time.** The mutex is
never the bottleneck: across both 2026-12-08 ledgers not one `pact merge` was
refused on it. The cost was serial use — 162 of 165 merges took one branch, median
135 s each, 276 minutes in all — so `pact merge a b c --verify` pays for one
verification, not three. Each invocation appends one `merged` row (branches with
their beads, merge commits, verdict, verification seconds); see
[audit.md](../reference/audit.md#the-merged-row). `pact plan ready` prints the line.

That takes `.pact/internal/merge-to-<branch>` (derived from the branch you are on, so
on `master` it is exactly the key fleets were already spelling by hand), merges with
`--no-ff`, signs the merge commit, runs the verification, and releases.

**Why a command and not five lines of protocol prose.** The hand-rolled version works
— a four-agent run performed eight self-merges through it with `--check double-win`
clean over 63 events, and no merge ever happened unheld. Three things went wrong
anyway, none of them "the agents got it wrong":

- **`git merge` has no `--trailer`.** It has `--signoff` and nothing else. So an agent
  told to sign its commits with `git commit --trailer Pact-Agent=$PACT_AGENT` signs
  every commit it authors and *cannot* sign the merge. Measured: 13 work commits
  carried the trailer across five identities; all six merge commits did not, and
  `--check commit-correlation` exited 1 on precisely that. The one commit that changed
  the shared branch under a mutex — the commit the audit most wants attributed — was
  structurally the only unattributable one. `pact merge` merges with `--no-commit` and
  then commits, which is the only way a trailer reaches a merge.
- **The hold is a test run, not a lock.** Measured holds were 25–64s, median ~37s, and
  every second of that is the verification. Waiters should expect to wait that long,
  and the refusal now comes from the same code path as `lease acquire`, with the same
  holder-and-remaining reporting and the same exit 2.
- **The red path was untested prose.** "Revert, and *keep* the mutex until green" is
  the most dangerous instruction in the whole convention and the least often executed:
  it runs while the shared branch is broken and peers are blocked behind it. It is now
  code with a test. A failed verification resets the branch and **deliberately keeps
  the lock**, telling you so and naming the release command.

Two safety notes worth knowing before you use it:

- It **refuses a dirty tree** — tracked changes only; untracked files are fine. The red
  path resets `--hard`, and git would happily merge around unrelated dirty files that
  the reset then destroys. **Coordination state is exempt**: `.pact/`, `.beads/` and
  `.harness/` churn continuously in a shared checkout — a peer taking a lease, sending
  a notice or running any `bd` call writes to them — and treating that as a dirty tree
  refused every merge one agent attempted in a 12-agent run, 8 of 8. Those files are
  also *preserved across the revert*, because excluding them from the check without
  protecting them would just move the data loss: `reset --hard` would drop whatever
  peers appended while your merge ran. `--allow-dirty` overrides the guard for real
  work you have decided is safe to lose.
- `--verify` is optional but its absence is reported, never silently treated as a pass.
  `verified` is a three-state field in `--json` (`true`, `false`, `null`) for the same
  reason.

Checkpoint rotation — committing `.pact/events.jsonl` and `.pact/messages.jsonl` when
they have gone stale — is a natural chore for whoever holds this mutex, and is
deliberately **not** part of this command: committing files the caller did not name,
inside the one command that runs while a shared branch is half-written, is the wrong
place to be surprising.

## Worktree lifecycle with worktrunk

[worktrunk](https://worktrunk.dev/) (`wt`) can create, land and remove the
one-worktree-per-agent layout above while pact keeps the claims and the record. Neither
calls the other: worktrunk's hooks only check pact, and agents still take their own
leases. One wave has run this way (pact 0.23.0, worktrunk 0.84.0): six beads, 6 of 6
landed, three through each landing route below. Every mutex hold was 0.17–0.99 s and
none waited; all 9 landed commits, the orchestrator's merge commits included, carried a
`Pact-Agent` trailer; `--check commit-correlation` was clean; and no lease was left at
the end. Why each step is shaped as it is, and what the run could not show, is in
[studies/worktrunk.md](../explanation/studies/worktrunk.md#field-run-2026-12-11).

Ordered by how much each step changes. Stop where the fleet's needs stop.

**1. Spawn with worktrunk and declare pact's variables.** `-x` starts the agent in the
new worktree, with the spawner's environment, once `pre-start` hooks finish:

```bash
PACT_AGENT=agent-03 BEADS_ACTOR=agent-03 \
PACT_HARNESS=claude-code PACT_MODEL=<the model you requested> \
  wt switch --create agent-03 --no-cd -x claude -- "$PROMPT"
```

Run each spawn in its own multiplexer pane, as worktrunk's agent-handoff recipe does,
because `-x` holds the terminal until the agent exits. A Claude Code subagent that
worktrunk's plugin places in a worktree inherits its parent's environment, and nothing
on that path can change it. So the subagent's prompt has to carry its identity: every
pact command it runs passes `--agent <name>`, because an `export` does not survive
between Claude Code's separate shell calls.

**2. One committed project config, [`.config/wt.toml`](../../.config/wt.toml).** The
file carries its own reasons beside each entry. What running its first draft under
worktrunk 0.81.0 changed:

- **`exclude` lists `target` beside `.pact/` and `.beads/`.** Since
  [the build cache](development.md#the-build-cache) made `target/` a symlink into
  mbx's store, `copy-ignored` would copy the link itself (a dry run listed it as a
  file), pointing every worktree at one build directory. Excluded, each worktree gets
  its own managed target, restored from the shared cache.
- **`wt land` releases the merge mutex from `{{ repo_path }}`**, the main checkout,
  and holds it for 30 minutes like `pact merge`. The first draft released from the
  invoking worktree, and the release ran while `wt merge` was deleting that worktree
  in the background: pact found no repository, printed `nothing to release … no lock
  held here`, and the mutex stayed held for its whole TTL. Fixed and run again, the
  acquire and the release pair up in `pact log`. The cost is that
  `--check topology --expect worktrees` reports one mismatch per `wt land`, for that
  release; it is a false one, filed as `pact-3pi`.
- **The `pre-remove` guard names the path and its holder** in the refusal, and passes
  where pact is not installed. It runs after the fast-forward, so if it refuses, the
  branch has landed and the worktree is kept. Release before running `wt land`.
- **`post-start` is a pipeline**: `mise trust` first, because mise trusts config by
  path; then, together, the warm build (`cargo test --no-run`, through mbx because
  `mise.toml` wraps cargo) and `wt config state vars set agent=$PACT_AGENT`, so
  `wt list` can say who owns a worktree without pact in the reader's shell.
- **`wt spawn --agent=<name> [--model=<model>] -- <claude arguments>`** is step 1 as
  an alias. Branch and agent share the name, so one identity cannot hold two
  worktrees.
- **The Agent column and a `fleet` view are user config**: `wt config show` warns that
  `list.custom-columns` in a project file is ignored. The operator's
  `~/.config/worktrunk/config.toml`, scoped to this repository, carries them and makes
  a hand-typed `wt merge` keep the trailers too (two commits landed unsquashed):

  ```toml
  [projects."github.com/chussenot/pact"]
  merge = { squash = false, commit = false }

  [projects."github.com/chussenot/pact".list.custom-columns.Agent]
  template = "{{ vars.agent }}"

  [projects."github.com/chussenot/pact".aliases]
  fleet = """wt --config-set 'list.columns=["branch","Agent","status","ahead-behind","age","path"]' list {{ args }}"""
  ```

  worktrunk's default landing squashes, and a squash commit carries no trailer; landed
  after release, every one reads as an `UNCOVERED COMMIT`
  ([measured](../explanation/studies/worktrunk.md#landing-and-what-it-does-to-the-record)).

**3. Approve once, never `--yes`.** worktrunk runs project hooks and aliases only after
approval. A human reviews the file and approves it once with `wt config approvals add`.
Before each wave the orchestrator checks that `wt config approvals list --format=json |
jq -r .state` prints `approved`. Agents never pass `--yes`: it approves whatever the
*invoking worktree's* `.config/wt.toml` says, for that run, and that file is on the
agent's own branch. An agent that edited a hook would run its own edit. Lease
`.config/wt.toml` like any shared file, and treat it as the orchestrator's.

The same rule has a second edge. Hooks and aliases are read from the worktree the
command runs in, and `wt switch --create` cuts the new branch from the *local* default
branch without fetching. So the file, and the `mise.toml` that wraps cargo in mbx, must
already be on that branch, and the main checkout must have fetched it
(`git fetch origin master:master`). A worktree cut from a stale local `master` ran its
warm build with no wrapper and left a real 1.1 GiB `target/` behind (measured).

**4. Choose the landing per fleet.** Both landed cleanly side by side in one wave, so
this is a choice about the branch, not about which one works:

| | `pact merge --verify`, orchestrator, main checkout | `wt land`, each agent, own worktree |
|---|---|---|
| Who lands | the orchestrator, one merge per worktree per wave | each agent, when it is done |
| History | `--no-ff` merge commits, signed | linear; every work commit signed, rebased |
| Verification | after merging, on the shared branch; reverted if it added a failure | before advancing, in the agent's worktree (`pre-merge`) |
| On an already-red branch | lands work that adds no new failure | an absolute test gate blocks every landing |
| Cleanup | `wt remove <branch>`, or `wt step prune --min-age=0s` at wave end (its default skips anything under a day old) | automatic |
| Mutex hold, field run | 0.93–0.98 s, including the verify | 0.17–0.99 s |

Use `wt land` where the default branch is kept green by something else (CI with branch
protection, or a fix-first rule), or with no test gate in `pre-merge` at all. Everywhere
else keep `pact merge --verify`, because only it can tell
[a red branch from a failure you added](#a-red-shared-branch-is-not-a-reason-to-hold-your-merge).
A baseline-aware verdict a `pre-merge` hook can call is designed in
[studies/worktrunk-baseline-verdict.md](../explanation/studies/worktrunk-baseline-verdict.md), to be
built as `pact-02v.7`; until then, that row decides.

The merge-wait numbers above are uncontended on both sides: the field run's agents
finished seconds apart, so no landing ever waited on another. Which route is faster
under contention is not yet measured.

**5. Under `wt land`, the orchestrator commits its checkpoints with explicit paths,
inside the mutex.** worktrunk advances the default branch with a compare-and-swap that
can race a commit made in the main checkout
([Concurrent landings](../explanation/studies/worktrunk.md#concurrent-landings-from-worktrunks-source)).
Either habit avoids the race; both together cost nothing. The
[merge mutex](#the-merge-mutex-pact-merge) already makes those commits its holder's.

## Which channel carries what

Two mechanisms overlap, and picking wrongly is the most common source of noise in
a fleet:

| You want | Use |
|---|---|
| to be told when an interface you depend on changes | `pact watch add <path>`, once, at task start |
| an answer, a decision, or something you cannot do yourself | `pact msg send` |

**Prefer `watch` for announcements.** Its delivery rides `lease release`, so it
costs an agent nothing at the moment it is finishing something else — which is
exactly when a voluntary announcement gets skipped. Across the runs where watch
was live it delivered 87 and 64 diffs without anyone remembering to.

**Messaging stays load-bearing for what needs an answer.** One message in one run
is the only reason a `write_buffer` overflow did not ship, and no volume rule can
predict which message that will be. Reserve it for things you need something back
on, not for progress.

Two commands read the result back:
[`--check silent-contention`](../reference/audit.md#--check-silent-contention) reports contended
paths where neither channel was used, and `pact audit --export` lists messages
their own recipient never marked read.

### Acknowledge what you act on

`pact msg read <id>` is the only thing that tells a sender their warning landed.
Act on a message without it and their `pact msg sent` says "undelivered" forever,
which is indistinguishable from being ignored — and in one run three of four
messages were never read by the agent they were addressed to, including the one
that prevented the panic.

It costs one command.

## Related

For the primitives themselves, [leases.md](../explanation/leases.md) and
[messaging.md](../explanation/messaging.md); for reading a run back afterwards,
[audit.md](../reference/audit.md); for the evidence behind everything on this page,
[studies/field-runs.md](../explanation/studies/field-runs.md).
