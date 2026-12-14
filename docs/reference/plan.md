---
title: pact plan lint
description: Check a wave plan before you spawn a fleet — what the manifest is, how to export one, and why this check exists at all.
audience: operators
---

# `pact plan lint`

Run this **before** spawning. Five field runs say planning quality, not lease
arbitration, decides whether a fleet contends.

## Why this exists

A lease resolves a collision *after* two agents have already been sent at one file.
A plan that never sends them there costs nothing to arrange and cannot be contended.

The evidence is unusually one-sided. quern (37 agents) was built to contend — deep
coupling, three declared hot files, one shared spec — and ran its first 249 events
with **zero refusals**, reaching **1 refusal in 64 claims** as the run wound down.
Across five runs (arkanoid, megablast, crucible, grimcast, quern) the only sustained
contention ever measured was the crucible's, and that was engineered on purpose to
see what refusal storms look like. Full numbers in
[studies/field-runs.md](../explanation/studies/field-runs.md).

The point is not that refusals never happen — one did, and the lease handled it
exactly as designed. It is that their rate is set by the plan, not by the arbitration:
a fleet of 37 agents on a deliberately coupled codebase produced one.

So the contention work happens at planning time. Until now it happened entirely in an
orchestrator's head, with nothing to check it. That is what this lints.

The one rule worth stopping a run for is **intra-wave file overlap** — the megablast
rule, from the run where two agents in one wave were given the same file and
discovered it the hard way.

## The manifest

A manifest is the plan for one run, in a form something other than a human can read.
It is the **contract between your orchestrator and `pact plan lint`** — nothing else
in pact produces or consumes it, and pact never writes one.

### Encoding

Either **a JSON array** of entry objects, or **JSONL**: one entry object per line.

The two are told apart by the first non-whitespace character: a `[` means array,
anything else means JSONL. Both exist because a shell loop naturally emits JSONL and a
script naturally emits an array, and rejecting either would only mean a `jq` incantation
in this page.

In JSONL, **blank lines are skipped** — a shell loop will leave them. In an array,
formatting is irrelevant.

```json
[
  {"id": "parser-ddl", "wave": 1, "files": ["src/parser/ddl.rs"], "depends_on": []},
  {"id": "exec-ddl",   "wave": 2, "files": ["src/exec/ddl.rs"],   "depends_on": ["parser-ddl"]}
]
```

```jsonl
{"id":"parser-ddl","wave":1,"files":["src/parser/ddl.rs"],"depends_on":[]}
{"id":"exec-ddl","wave":2,"files":["src/exec/ddl.rs"],"depends_on":["parser-ddl"]}
```

### The entry

| Field | Type | Required | Default | Meaning |
|-------|------|----------|---------|---------|
| `id` | string | **yes** | — | Names this entry. Opaque to pact. |
| `wave` | integer | no | `null` | Which wave it runs in. |
| `files` | array of strings | no | `[]` | Repo-relative paths it will write. |
| `depends_on` | array of strings | no | `[]` | `id`s that must finish first. |

**`id` is opaque, and deliberately not a bead id.** pact never looks it up anywhere. It
appears only in findings, so it should be something you recognise — a bead id, a slug, a
worker name. It must be unique: every other check keys on it, so a duplicate makes the
whole report ambiguous rather than merely wrong, which is why that is an error.

**`wave` is an ordering key, not a schedule.** Any integer, including negative ones.
Entries sharing a wave are understood to run concurrently, and that is the only thing
pact concludes from it. Absent is a **warning, not an error**: a partly-planned manifest
is the normal intermediate state, and an entry with no wave is simply not checked for
overlap. It cannot be a string — `"wave": "1"` is a parse error naming the line and
column.

**`files` is what the entry will WRITE**, not what it will read. Reads do not contend.
Paths are normalized exactly as [`pact lease acquire`](../explanation/leases.md) normalizes them, so
`src/a.rs`, `./src/a.rs` and `src/../src/a.rs` are one path here and one lock there —
the check and the lease it protects cannot disagree about what one file is. A path
listed twice in one entry is **counted once** and mentioned as a warning; an entry
cannot contend with itself.

**`depends_on` must name entries in this same manifest.** A dependency pact cannot see
is an error, because the alternative is silently not checking an ordering you asked for.

### Unknown fields are ignored

An entry may carry anything else you like — `owner`, `slug`, `spec`, `estimate` — and
pact will pass over it. That is deliberate: your orchestrator's own bookkeeping and
pact's checks can live in one file, and adding a field to your side never requires a
change on pact's. The corollary is that **a misspelled field is silently ignored**, so
`"file"` instead of `"files"` reads as an entry claiming no files — which is exactly
what the `entry-claims-no-files` warning is for.

### What is deliberately not in the schema

- **No agent, model, prompt or command.** Who runs an entry is your harness's business;
  pact is only asked whether the plan can contend.
- **No status.** A manifest is a plan, not a record of a run. The record is
  `.pact/events.jsonl`, and `pact audit` reads that.
- **No wave scheduling.** You assign waves. pact only checks that the assignment does
  not put two entries on one file.
- **No timestamps.** A manifest describes intent and is worth nothing after the run, so
  keep it as a build artifact rather than committing it.

### Errors in the manifest itself

A line pact cannot parse is an **error naming the line number**, and nothing is linted.
That is the opposite of how pact reads `.beads/interactions.jsonl`, where a malformed
line is skipped — and the difference is the point. That file is somebody else's export
where a partial answer beats none; this is the plan for a fleet you are about to spawn,
so a line pact cannot read is a line you must fix first.

An **empty** manifest is not an error and not "clean" either: it says it is empty, since
an export that found nothing is usually a broken export rather than an empty plan.

## pact does not read your bead store

Since 0.9.0 pact has no runtime backend: `bd` is the agents' task tracker, and pact
reads only its committed `interactions.jsonl` export. Reconstructing a plan from the
bead graph would put a subprocess back on a pact command's path, which is precisely
the dependency that release removed. See
[architecture.md](../explanation/architecture.md#one-backend-since-079).

So **the orchestrator exports the manifest**. That is not extra bookkeeping: fleets
already write this down. In the quern run, 9 of 24 beads carried a structured
convention in their descriptions —

```
files: src/exec/dml.rs
spec: docs/quern.md
group: exec
```

— and `bd list --json` hands it to you. A pipeline from that convention to a manifest:

```bash
bd list --json | jq -c '
  .[] | { id: .id,
          wave: ( .description | capture("group:\\s*(?<g>\\S+)").g // null ),
          files: [ .description | scan("files:\\s*(\\S+)") | .[0] ],
          depends_on: [] }' > plan.jsonl

pact plan lint plan.jsonl
```

Map your own `group:` names to wave numbers however your run is staged; pact only
cares that entries sharing a wave do not share a file. Keep the manifest as a
build artifact, not a committed file — it is a snapshot of one run's plan.

### `gate`: work the plan says must finish first

```json
{"id": "g-tst", "wave": 1, "gate": true, "files": ["tests/"]}
```

A **gate** is a verification bead — the test suite, an oracle run, a contract
check, a review — that the plan declares must **close** before any bead of a
**later wave starts**. Its dependents are every entry in every later wave, implied
by the wave numbers rather than listed: listing them would mean editing the gate
each time a bead is added behind it, and a declaration nobody maintains is worse
than none.

Two shape rules, and both are about the gate rather than about anyone's conduct:

| finding | why |
|---|---|
| `gate-without-wave` (error) | a gate orders the waves *after* it; with no wave there is nothing it is later than, so it guards nothing and silently disables what the entry was added to declare |
| `gate-guards-nothing` (warning) | a gate in the last wave has nothing behind it. A warning, because a plan under construction legitimately has a gate before the waves it will eventually guard |

**pact never enforces a gate.** No acquire is refused on gate grounds and none
will be — see [audit.md](audit.md#--check-gate-order) for what happens instead,
and why measuring beats enforcing here.

### pact keeps its own copy of the edges

A lint that finds **no errors** writes `.pact/plan.json`: the dependency edges, the
waves, and which entries are gates — no files, and none of your timestamps. Those are the linter's
business and are answered before any agent runs; the edges are the part that stays
interesting after the plan has been executed.

That stays true for anything that asks about files later. A check made at dispatch
time — is a file this bead declares held right now? — reads the manifest it is
given and the live leases, and persists neither; an analysis made after the run
reads what was actually leased and committed, which is better evidence than what a
plan intended. No file list is added to the snapshot for either
([the fleet engineering study](../explanation/studies/adaptive-agent-fleet-engineering/architecture-decisions.md)
records the decision).

That file **is** committed, alongside `events.jsonl` and `messages.jsonl`, and it
is the one exception to the paragraph above. The distinction is which artifact:
your manifest is your input and describes intent, so it stays a build artifact.
pact's linted copy is history, for the same reason the other two are — something
has to be able to read the graph after the run. [`pact handoff`](../how-to/fleet-patterns.md)
routes along these edges, and `pact audit`'s handoff-coverage line asks which beads
with dependents left findings, which is unanswerable from a file the clone did not
get.

A lint with **errors** writes nothing. A manifest with a cycle or an unknown
dependency describes a graph nobody should be routing messages along, and leaving
the last good snapshot in place is better than replacing it with one the linter
just refused. Warnings do not gate: an entry with no wave is a normal intermediate
state and its edges are still true.

### `pact plan add`: work filed after the plan

A gate that finds more to do files new beads, and those are outside the snapshot.
`pact plan add <bead> --from <gate-bead> [--depends-on <bead>...]` records one: the
bead, where it came from, what it waits for, and when. pact never reads the tracker,
so you name the origin.

The entry goes under its own `additions` key in `.pact/plan.json`; `edges` and
`waves` stay the plan as linted. A later clean `plan lint` rewrites the file but
carries `additions` over, and an older pact ignores the key. `pact handoff` routes
along `--depends-on` edges of added beads like any other.

`<bead>` already in the plan or its additions, or `--from` naming a bead in neither,
is a usage error (exit 5). With no snapshot it fails and says to run `pact plan lint`
first.

### `pact plan ready`: what can start, and what is unmerged

Read-only, from `.pact/plan.json`, the event log and the live leases; it creates no
`.pact/`, sweeps no lease, and never reads `.beads/` or runs `bd`. Two lists, oldest
first (both are in `--json`, with `merge_state_known` and `notes`):

1. **Ready to start**: beads of the plan, additions included, whose dependencies have
   all merged and that have no ledger row yet, with how long each has been ready
   (since the last dependency merged; a bead with none, since it entered the plan).
2. **Finished, not merged**: branches whose bead has ledger rows, hold no live lease
   and have a `released` row, that no landing `merged` row names; the time is since
   the last release. Beads outside the plan are included, the branch you run it from
   is not, and the one `pact merge <branches> --verify '<cmd>'` line that lands them
   together follows.

"Merged" means a `merged` row (from `pact merge`) with verdict `verified`,
`landed-on-red`, `unverified` or `already-up-to-date`; a reverted merge does not
count. A ledger with no `merged` row says `merge state unknown`: list 2 is empty and
only dependency-free beads can be ready, rather than guessing. With no snapshot, list
1 is empty and a note says to run `plan lint`. An empty answer exits 0.

**Age thresholds.** When the run recorded `policy.dispatch-max` or
`policy.merge-lag-max` (`pact context set policy.merge-lag-max 30m`; a bare number is
seconds), an entry older than the threshold is flagged: `over policy.merge-lag-max
30m` in the text, `over_dispatch_max` / `over_merge_lag_max: true` in `--json`. With
no such row the field is `null` — not `false` — because nothing says what the
threshold would be. The policies in force are in `--json` as `policy`.

### `pact plan next`: what to start, ranked, with reasons

```bash
pact plan next                       # rank the ready set
pact plan next --manifest plan.jsonl # also check declared files against live leases
pact plan next --limit 3 --json
```

Advisory and read-only, like `plan ready`: it creates no `.pact/`, sweeps no lease,
writes no event, and spawns, assigns or leases nothing. The orchestrator decides; this
answers a question and exits (D16 in the [architecture
decisions](../explanation/studies/adaptive-agent-fleet-engineering/architecture-decisions.md)).
`--json` carries `"advisory": true` at the top level so no consumer mistakes the
ranking for an instruction.

The candidates are `plan ready`'s ready-to-start list. They are ordered by, in turn:

1. **No declared file under a live lease** (with `--manifest` only). A candidate
   whose declared path is, contains or sits inside a path someone holds goes after
   every candidate that is free, with `held` naming the holder, its bead and the time
   left. Expired leases do not count.
2. **The longest chain of unlanded dependents** — the critical path first.
3. **Oldest ready.**
4. **Bead id**, so the order never depends on the input.

Each candidate carries `reasons` (`dependencies landed: m-aaa`, `critical-path: 2
dependent(s) downstream, longest chain 2`, `ready 31m, over policy.dispatch-max 20m`,
`deprioritized: declared b.rs is held by w-3 (m-zzz) for 12m more`) and `missing`, what
could not be evaluated for it. Beads of the plan that cannot start yet are listed
under `blocked`, each with the dependencies it waits on.

Beads that started and went quiet are listed under `stalled`: a ledger row, not
landed, no live lease and no finished branch in `plan ready`'s unmerged list. Each
carries its `attempt` (the highest `PACT_ATTEMPT` its rows declare, else `null`),
`quiet_secs` since its last row, and `retry_budget_spent`: `true` once `attempt`
has reached `policy.retry-max`, so one more try would exceed it; `null` when the
policy or the attempt is unknown. They are never ranked: whether to retry is the
orchestrator's call. pact cannot tell a stalled bead from one landed outside
`pact merge` (a merge on the forge writes no `merged` row), so read it as "no
visible activity", not "abandoned".

**Policies.** The four `policy.*` context rows are read and reported under `policy`,
each with the raw `value`, what pact `parsed`, and why a value was ignored:

| Key | Unit | Used for |
|---|---|---|
| `policy.concurrency-cap` | count | `slots` = cap minus attempts in flight; candidates past it get `within_cap: false` |
| `policy.dispatch-max` | duration | a ready age past it is a reason, and flagged in `plan ready` |
| `policy.merge-lag-max` | duration | flagged in `plan ready`'s unmerged list |
| `policy.retry-max` | count | `stalled[].retry_budget_spent`, and `pact doctor`'s `retry budget` check |

An absent policy is reported as `policy.<name> not set` under `missing`, never
replaced by a default. There is no other source for them: no configuration file.

**What it does not know.** `missing` says it each time:

- **Attempts in flight are estimated from live leases.** pact records no dispatch
  (`pact-892`), so `in_flight` counts distinct unlanded beads named by a live lease's
  `acquired` row, with `"source": "live-leases"`. An agent that has been spawned but
  has not yet acquired anything is invisible: it is not counted against the cap, and
  the bead it was given is still offered, because that bead has no ledger row yet. A
  holder whose lease names no bead is not counted, and is named.
- **File overlap without `--manifest` is unknown**: `held` is `null`, not `[]`. The
  plan snapshot keeps no file lists (D19), so the manifest you pass is the only
  source. A bead the manifest does not list is unknown too.
- **Merge state and the snapshot**, as `plan ready` says them.

It is the same answer twice for the same ledger, plan and leases: only the ages move.
The read-only MCP server exposes it as `pact_plan_next` ([mcp.md](mcp.md)).

### Derive waves from the dependency graph, not by hand

**A wave must be a dependency-free set.** Every entry's `depends_on` has to live in a
strictly earlier wave, and `dependency-not-earlier` is an error rather than a warning
because a plan that says one thing and schedules another will deadlock or race.

Hand-drawn waves fail this constantly, and understandably: the natural instinct is to
group by *phase of work* — "wave 1 is the parsing work" — which puts a bead and the
bead it depends on side by side. One 25-bead plan produced 14 `dependency-not-earlier`
errors that way and had to be re-planned.

There is one wave assignment that is lint-clean by construction, and it is worth
computing rather than guessing: **each entry's wave is its longest path from a root in
the dependency graph.** A dependency is then always at a strictly lower depth, because
its own longest path is at least one shorter.

```bash
jq -c -s '
  # depth(id) = 0 for an entry with no dependencies,
  #             1 + max(depth of its dependencies) otherwise.
  # Iterated to a fixpoint, which needs at most (number of entries) rounds —
  # cheap at plan sizes, and it terminates on a cycle instead of recursing
  # forever. `pact plan lint` is what tells you the cycle is there.
  ( map({ (.id): .depends_on }) | add ) as $deps
  | reduce range(0; length) as $_ (
      ( map({ (.id): 0 }) | add );
      . as $d
      | reduce ($deps | keys[]) as $id (
          $d;
          .[$id] = ( [ 0, ( $deps[$id][] | ($d[.] // 0) + 1 ) ] | max )
        )
    ) as $depth
  | .[] | . + { wave: $depth[.id] }
' plan.jsonl > waved.jsonl

pact plan lint waved.jsonl
```

This only fixes ORDERING. Two entries at the same depth can still claim the same file,
which is `intra-wave-overlap` and a separate question — move one of them later, which
is free precisely because nothing depends on where in the order it sits.

And file-disjointness is not build-disjointness: two entries that write different files
can still be un-mergeable apart, if one adds a struct field the other constructs. pact
cannot see that from a manifest.

## What it checks

**Errors** — exit 1, fix before spawning:

| Finding | Why it stops a run |
|---------|--------------------|
| `intra-wave-overlap` | Two entries in one wave claim one path. They will contend, and one of them can move waves for free. |
| `dependency-cycle` | Reported as the cycle itself, not as "a cycle exists" — finding it yourself in a 40-entry plan is barely better than not being told. |
| `unknown-dependency` | An entry depends on an id no entry provides. |
| `dependency-not-earlier` | A dependency scheduled in the same wave or later. The plan says one thing and schedules another. |
| `duplicate-id` | Every other check keys on `id`, so a duplicate makes the whole report ambiguous. |

**Warnings** — exit 0, worth a look:

| Finding | Why it is only a warning |
|---------|--------------------------|
| `entry-claims-no-files` | Nothing can be checked about what it will touch. Legitimate for research or review work. |
| `entry-has-no-wave` | Not checked for overlap. Normal while a plan is still being staged. |
| `duplicate-file-in-entry` | One entry lists a path twice, or two spellings of it. Counted once — usually a copy-paste. |
| `hot-file` | One path in three or more entries. The plan keeps returning to it, and freezing its interface early is usually cheaper than sequencing around it. |

Warnings of the same kind **collapse into a count** past the first few. A manifest
exported before waves were assigned produces one "has no wave" per entry — on a real
43-entry plan that was 43 of 54 warnings and buried the two that were specific. That
is one fact about the manifest, not 43 facts. Errors are never collapsed: each names
a specific pair somebody has to move.

A passing lint also warns on stderr when the event log holds no `context` row, since a
fleet's commit policy and scheduler otherwise live only in a prompt. It reads the whole
log and does not try to delimit runs. `--json` carries it as `no_context: true`.

`--json` gives the whole report, with `error: true` on the findings that set the exit
code.

## Deliberately out of scope

- **Reading `.beads`.** See above; it is the charter.
- **Inferring files from prose.** A guess at which files a bead touches would be
  wrong exactly when it mattered, and it would make a clean lint meaningless.
- **Scheduling waves.** This lints a plan. It does not make one — the judgement about
  what can safely run together is the orchestrator's, and it is the part that has
  been working.
