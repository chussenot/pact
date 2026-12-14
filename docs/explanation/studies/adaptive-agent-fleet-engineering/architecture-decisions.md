---
title: Architecture decisions — adaptive agent fleet engineering
description: Nineteen architecture decisions for evolving pact and recount, each with a status — accepted, recommended or deferred — its rationale, cost, and what would reverse it, plus the alternatives rejected.
audience: contributors
---

# Architecture decisions

The decisions behind [the study](../adaptive-agent-fleet-engineering.md),
section 16. Four statuses:

- **Accepted** — the maintainer's hardening brief of 2026-12-10 states the
  decision as one to keep. Nothing is marked accepted on any other ground.
- **Recommended** — the study's recommendation, not yet confirmed.
- **Deferred** — recommended in substance, with nothing to build until the
  phase named.
- **Rejected** — an alternative that was weighed and dropped; listed at the
  end.
The format is the same for all — what forces the decision, what is decided,
why, what it costs, and what evidence would reverse it.

| # | Decision | Status |
|---|---|---|
| D1 | pact stays a coordination runtime | Accepted |
| D2 | recount stays offline, local-first and store-less | Accepted |
| D3 | JSONL files remain the source of truth | Accepted |
| D4 | The execution graph is derived, never persisted | Accepted — not built; conditionally deferred (see D4) |
| D5 | Policies are advisory and deterministic before anything adaptive | Accepted |
| D6 | Semantic analysis is optional and outside both binaries | Accepted |
| D7 | Other agents are supported by declaration and a neutral ledger format | Deferred — until a second runtime exists |
| D8 | Schemas evolve additively, with absence as a value | Recommended |
| D9 | Instrumentation is a by-product, gated by the benchmark budget | Recommended |
| D10 | Metrics are never shown to agents and never rank them | Accepted |
| D11 | The task lifecycle stays in the tracker; pact records dispatch | Accepted — the `dispatched` row is deferred (`pact-892`) |
| D12 | Events get a durable, content-derived id (decision D) | Recommended — implemented in pact 0.19.0 |
| D13 | Recorded causes go in the ledger; inferred causes never do | Recommended — implemented in pact 0.19.0 |
| D14 | A recommendation becomes a default only at validation level 4 | Accepted |
| D15 | No `closed` event; the tracker's export is the close (decision A) | Accepted |
| D16 | `pact plan next` is a read-only ranking (decision B) | Accepted — implemented in Phase 3A, without `dispatched` (D20) |
| D17 | No `pact verify`; the `merged` row is the verification record (decision C) | Accepted |
| D18 | Git history is optional evidence for recount (decision E) | Recommended — implemented in recount 0.4.0 |
| D19 | The plan snapshot keeps no file lists | Accepted |
| D20 | Phase 3 splits: advisory scheduling without dispatch (3A), dispatch-dependent scheduling only on evidence (3B) | Accepted, 2026-12-10 |
| D22 | Collaborative messaging over DoltLite: messages only, coordination stays local | Proposed — scope accepted 2026-12-11; backend conditional on a feasibility spike ([full record](../collaborative-messaging-doltlite.md)) |

## D1 — pact stays a coordination runtime

**Context.** pact already contains analysis: `src/audit/` has ten checks, a
summary, `--export` and `--compare`. It would be easy to keep adding.

**Decision.** pact's analysis is limited to questions about **its own
invariants and its own records** — did two agents hold one path, did a hold
outlive its TTL, does git back the ledger. Anything that needs a transcript, a
cross-run comparison or a judgment about efficiency belongs to recount.

**Rationale.** pact has no daemon and no database (`README.md`), and its hot
path is a lease acquire measured in milliseconds. Its audit module already
states the line: the summary "describes, never judges"
(`docs/explanation/architecture.md`). pact also must not read a harness's state directory
(`src/harness.rs`), which rules out most execution analysis by construction.

**Cost.** Some overlap stays: `retry-storm` exists in both tools, counting the
same rows.

**Reversal.** If recount's analyses needed to run on every lease acquire, the
boundary would be wrong. Nothing suggests that.

## D2 — recount stays offline, local-first and store-less

**Context.** A live fleet view is attractive, and recount has the data.

**Decision.** recount runs when invoked, reads files, writes stdout, and owns
no persistent state. An orchestrator may invoke it during a run with
`--since`.

**Rationale.** `recount/docs/spec.md` forbids a daemon, a network dependency
and persistence, on the stated ground that a store "can drift from sources it
does not own". pact already offers the live view (`pact ui`, the read-only MCP
server).

**Cost.** No streaming detection of transcript-level stalls. An orchestrator
that wants it polls.

**Reversal.** A measured need for sub-minute stall detection that polling
cannot meet, shown in Experiment C.

## D3 — JSONL files remain the source of truth

**Context.** Graph and analytical queries are awkward over line-delimited JSON.

**Decision.** `.pact/events.jsonl`, `.pact/messages.jsonl` and
`.pact/plan.json` stay the record. No database is introduced in either tool.

**Rationale.** The ledger is committed, merges by union
(`.gitattributes`), is chain-hashed, and is readable with `jq`. It is "the
only thing pact stores that it cannot derive" (`docs/explanation/architecture.md`). A
ledger is at most 5000 rows.

**Cost.** The cap (`MAX_LINES` in `src/events.rs`) means a long run must be
checkpointed by commit to keep its early rows. Cross-run queries read several
git revisions of one file.

**Reversal.** A real query on a real corpus exceeding recount's 2-second
budget. The response is then a rebuildable sidecar manifest, as the spec
already allows — still not a database.

## D4 — The execution graph is derived, never persisted

**Context.** The study introduces an execution graph.

**Decision.** recount builds it in memory for each query from the files in D3,
transcripts and git. `recount graph --json` can print it; nothing reads that
output back.

**Rationale.** A persisted graph is a second copy of facts whose first copy
lives in files recount does not own. Inferred edges would age into apparent
facts.

**Cost.** Recomputed every time. At ledger scale this is cheap; transcripts are
the expensive part and are already pruned by mtime (`recount/src/prune.rs`).

**Reversal.** Same trigger as D3.

**Status, 2026-12-10.** Not built. Phase 1 closed without it: each analysis
that needs a join (plan edges for the critical path, transcript to ledger, git
overlap) builds it in memory and is tested where it is used, so a graph module
today would be a third copy of the plan join with no reader. It becomes worth
building when a second analysis needs a join the first one built — concretely,
dependency-guided attribution (Phase 4), or a question that crosses reports,
such as which waits sat on the critical path. The decision above stands either
way: whatever is built is derived per query and never persisted.

## D5 — Policies are advisory and deterministic before anything adaptive

**Context.** "Adaptive scheduling" suggests a component that decides and acts.

**Decision.** A pact policy is a ranking printed by a read-only command or a
threshold recorded as a `policy.*` context row. pact does not spawn, stop,
reassign or re-prioritize anything. No policy uses a model.

**Rationale.** pact has no process that could act between invocations. Its
planning module says "This lints a plan; it does not make one"
(`src/plan.rs`). Gates are measured, not enforced (`docs/reference/plan.md`), for a
stated reason: measuring beats enforcing. A deterministic rule can be read,
tested and blamed; the published evidence for learned scheduling on coding
fleets is absent.

**Cost.** The orchestrator must choose to follow the advice.

**Reversal.** Several L4-validated policies whose manual application is the
measured bottleneck. Even then the actor would be the orchestrator, not pact.

## D6 — Semantic analysis is optional and outside both binaries

**Context.** Message sufficiency, handoff quality and step-level dependency
typing are semantic questions.

**Decision.** Neither binary calls a model. Both emit JSON that an external
tool may score; such scores are joined by a human or a script.

**Rationale.** `docs/explanation/studies/system-one-triage.md` measured the one promising
case and concluded "compose pact and `jud` from outside, with no code in
pact". recount's dependency budget is six crates with no network. An analysis
whose result changes between runs on identical input cannot anchor a
comparison across runs.

**Cost.** Sufficiency and decision quality are unmeasured by default.

**Reversal.** A labelled corpus on which a model's judgment is shown to be
reproducible and better than the deterministic proxies — and then still as an
opt-in.

## D7 — Other agents are supported by declaration and a neutral ledger format

**Context.** pact fingerprints one harness (`CLAUDECODE=1`). recount parses one
transcript format in depth.

**Decision.** In pact, anything that is not Claude Code declares itself through
`PACT_HARNESS`, `PACT_MODEL`, `PACT_HARNESS_SESSION`,
`PACT_HARNESS_SUBAGENT`, and the proposed `PACT_RUN` and `PACT_ATTEMPT`. In
recount, a second coordination runtime is supported through a documented
neutral ledger format ([event-model.md](event-model.md)) rather than through
compiled-in adapters.

**Rationale.** Declaration is "where it is cheap and truthful"
(`src/harness.rs`). recount's spec fixes the connector count at two and gives
the reason; a format with a conversion script respects that.

**Cost.** Tool-level detectors remain Claude Code only until another transcript
format is characterized as thoroughly as `recount/docs/format-notes.md`.

**Reversal.** A second harness in real use by the maintainers.

## D8 — Schemas evolve additively, with absence as a value

**Context.** New fields and rows are proposed.

**Decision.** Only optional fields and new `kind` strings. No version integer
per row. No backfill. A missing field means "not recorded".

**Rationale.** This is how `Event` has grown for its whole life — `ttl_secs`,
`chain_hash`, `invoked_from`, the attribution chain — and the doc comments
record why each time. `pact_version` already dates every row.

**Cost.** Every reader handles every era.

**Reversal.** A change that cannot be expressed additively. None is proposed.

## D9 — Instrumentation is a by-product, gated by the benchmark budget

**Context.** More events mean more work for agents and for the hot path.

**Decision.** A new row is acceptable when it is written by a command the
agent already runs, or by the orchestrator once per task. No append gains a
subprocess. `scripts/bench-budget.sh` gates it.

**Rationale.** "Agents skip ceremony": one renewal in 153 events
(`src/activity.rs`). An append costs 549 µs without a subprocess and 3.19 ms
with one.

**Cost.** Facts that only a voluntary report could supply stay unrecorded.

**Reversal.** Measured compliance with an explicit step above, say, 90% across
several runs — which the audit should report, as it does for handoffs.

## D10 — Metrics are never shown to agents and never rank them

**Context.** Metrics invite targets.

**Decision.** No composite score. No per-agent comparison. The protocol block
carries validated instructions, never a metric or a threshold to hit.

**Rationale.** Activity is trivially produced. Per-agent attribution is weak
(`recount/docs/limitations.md`). recount ships without a score on purpose.

**Cost.** No quick answer to "which agent is best".

**Reversal.** None foreseen. Model comparison is a legitimate question and is
answered per task class by Experiment-style comparisons, not by a leaderboard.

## D11 — The task lifecycle stays in the tracker; pact records dispatch

**Context.** The brief asks for explicit task state transitions. pact has no
tasks.

**Decision.** `bd` remains the tracker. pact records one new fact about a
task, its dispatch (`dispatched`, Phase 2). Close comes from the tracker
(D15); verification and integration come from the existing `merged` row
(D17). recount derives the state machine from those.

**Rationale.** pact removed its runtime dependency on bd in 0.9.0 after bd's
CLI semantics broke it (`src/msg.rs`). Duplicating the tracker's states in the
ledger would create two sources of truth for one fact — the reason
`src/events.rs` gives for not logging messages there.

**Cost.** recount's task states are derived, so they are only as good as the
plan snapshot, the tracker export and the `merged` rows.

**Reversal.** A fleet that uses no tracker at all. Then a close has no source
and an explicit `pact` command for it becomes worth its ceremony.

*Revised 2026-12-10: an earlier version had pact write `closed` and `verified`
rows.*

*Status after the Phase 2 audit, 2026-12-10: the `dispatched` row is deferred
(`pact-892`), not withdrawn. The decision that pact, not the tracker, would
record dispatch stands. Until the row exists recount reports
`ready_to_first_observed_activity` and never a dispatch delay. The evidence that
would bring it forward: a run in which a bead's first row is not its agent's
first act — an orchestrator leasing on a worker's behalf — or an experiment
that needs spawn latency or attempts per bead measured rather than estimated.
The one run on pact 0.19 showed neither. D20 adds two more, from Phase 3A's
lease-based in-flight estimate.*

## D12 — Events get a durable, content-derived id

**Existing behaviour.** A row is referenced by its line number
(`events::jsonl::read`: "The line number **is** the record id"), and
annotations store line numbers in `covers_lines`. Past `MAX_LINES` (5000) an
append rewrites the file keeping the last `KEEP_LINES` (4000), so every number
shifts. `chain_hash` exists and is an FNV-1a 64 over the previous chain point
and the row's JSON.

**Options.**

| Option | For | Against |
|---|---|---|
| Content-derived hash | Deterministic; no dependency; reproducible by any reader from the row; reuses `chain_hash_of` | Not time-sortable; identical rows collide by construction |
| UUIDv7 | Time-sortable; standard | Needs a random source: a crate, or a `/dev/urandom` read on the lease hot path. Ordering duplicates `at` |
| ULID | Same, shorter | Same |
| Line number plus file generation | No hashing | Breaks across clones and union merges, which is the problem being solved |

**Decision.** 16 hex characters, FNV-1a 64 over the row's canonical JSON with
`id` and `chain_hash` cleared. Stamped at append after `stamp_context`, stored
in the row, covered by the chain hash, never recomputed or backfilled.

**Four concerns, kept apart.**

| Concern | Question | Answered by |
|---|---|---|
| Event identity | Which recorded row is this? | `id` |
| Chain integrity | Was the sequence altered or broken? | `chain_hash` |
| Content fingerprint | Do two rows have the same bytes? | A consequence of how `id` is computed, not its purpose |
| Semantic deduplication | Are two rows the same real-world occurrence? | **Nothing.** Not claimed, not attempted |

**Scope.** An id identifies a row within one ledger's lineage: one
repository's `.pact/events.jsonl`, its clones, and the union merges between
them. It is not globally unique. A union merge that brings the same row in
from two branches yields two lines with one id, which is correct: it is one
row. Two rows with identical bytes — same agent, same nanosecond, same
content — share an id and are treated as one row; that is a limit, stated,
not a claim that they were one event. FNV-1a 64 is not cryptographic and
offers no protection against a deliberate collision.

**Canonical form — to be fixed before Phase 2 implements anything.**

| Point | Rule |
|---|---|
| Bytes hashed | The row exactly as pact serializes it for the file, with `id` and `chain_hash` absent: compact JSON, UTF-8, struct field order, no trailing newline. The same bytes `events::jsonl::expected_hash` already produces for the chain |
| Exclusions | `id` and `chain_hash`. Nothing else |
| Optional fields | Absent when unset, as `skip_serializing_if` writes them today. An absent field and an explicit `null` are different bytes and must not be normalized |
| Map ordering | `Event` has no map-typed field. If one is added it must serialize in sorted key order or stay out of the hash |
| Hash | Plain FNV-1a 64: offset basis `0xcbf29ce484222325`, prime `0x100000001b3`, over the bytes, 16 lowercase hex. Not `chain_hash_of`, which mixes a separator between its two parts |
| When | Once, at append, after `stamp_context`, before the chain hash |
| Afterwards | Read from the row. **Never recomputed on read, on trim, or by a migration** |

**Schema evolution.** Adding an optional field leaves old rows' bytes
unchanged, so their ids still recompute. Reordering fields, changing how one
serializes, or reading a row written by a newer pact with a field this binary
does not know, changes what a re-serialization produces. The stored id is
unaffected in every case — it is never regenerated — but a *recomputation
check* would be wrong. So `pact audit` may verify an id only when re-serializing
the parsed row reproduces the raw line byte for byte (minus the two excluded
fields); otherwise the row is reported as not checkable, never as a mismatch.
If the canonical form itself ever changes, new ids carry a version prefix and
old ids are left as written.

**Golden vectors.** For the hash function, checked when this record was
written:

| Input bytes | Id |
|---|---|
| empty | `cbf29ce484222325` |
| `a` | `af63dc4c8601ec8c` |
| `foobar` | `85944171f73967e8` |
| `{"at":"2026-12-11T00:00:00+00:00","agent":"a","kind":"acquired"}` | `d8004ac36e8ffc9e` |

Row-level vectors — a full `acquired` row, a `merged` row with its nested
list and a float, a row with a non-ASCII note, a row with every optional
field absent — are produced by the Phase 2 implementation from real
serialized rows and committed as a fixture. They cannot be written before the
struct's serialized form is pinned by a test.

**Annotations.** When ids exist, an annotation writes `covers_ids` beside
`covers_lines`; readers prefer ids when present. Existing annotations keep
their line numbers. No id is backfilled.

**Identity model this fits into.** Event: `id`. Agent: `PACT_AGENT`. Session:
`harness_session` and `harness_subagent`. Task: the bead. Run: `run`.
Attempt: `attempt`. Handoff: the message record. Integration: the `merged`
row. No generic correlation id and no `parent_event_id`.

**Consequences for pact.** One hash and 23 bytes per row; no new dependency;
a benchmark gate. `pact audit` can recompute an id as a cheap per-row
consistency check. Annotations can later address ids.

**Consequences for recount.** `--event-id` beside `--event-line`. For rows
without an id — every row written before the change — the line number stays
the reference and the output says it is positional.

**Migration.** Additive. An older pact ignores the field; a newer one reads
old rows as id-less. No backfill: rewriting history to add ids would break
every existing chain hash.

**Tests.** Two rows differing in one field get different ids; the id survives
a forced trim; a tampered row fails both the id recomputation and the chain;
an old ledger parses with every id absent; the bench budget holds.

**Reversal.** A measured collision, or a need to order rows without reading
`at`.

## D13 — Recorded causes go in the ledger; inferred causes never do

**Context.** Causal relationships could be persisted for reuse.

**Decision.** The `cause` field is written only by the process that knows the
cause at write time. recount's inferred edges live in its output and are
recomputed.

**Rationale.** A committed inference becomes evidence for the next analysis,
and the published accuracy of step-level attribution is 14–46%.

**Cost.** Inference is repeated.

**Reversal.** None.

## D14 — A recommendation becomes a default only at validation level 4

**Context.** recount will produce recommendations that sound actionable.

**Decision.** The five-level ladder in the study's section 14. recount labels
each recommendation with its level and cannot assert level 4. Applying one is
a human or orchestrator act, recorded with `pact context set`.

**Rationale.** A fleet's log is consistent with many stories
(`docs/reference/audit.md`, "What the log cannot tell you" documents two wrong ones
drawn from a correct log). Only a comparison across runs separates them.

**Cost.** Improvements land slower.

**Reversal.** None; the thresholds inside level 4 (runs per arm, guardrails)
are tunable.

## D15 — No `closed` event; the tracker's export is the close

**Existing behaviour.** `pact handoff <bead>` posts findings to the thread of
each dependent bead and writes no ledger row. For a bead without dependents
it sends nothing and exits 0 (`src/cli/commands/handoff.rs`). It does not
close anything, and its own doc comment calls it optional: "It never blocks,
never gates a close". A close is `bd close`, which pact never runs; pact reads
it afterwards from `.beads/interactions.jsonl` (`beads::closed_at`, the last
`status → closed` change per issue). recount 0.3.0 reads none of that: it
takes the first handoff as the close, else the last release
(`recount/src/friction/plan.rs`).

**Options.**

| Option | For | Against |
|---|---|---|
| 1. `pact handoff` always writes `closed` | Committed, in the ledger, tracker-independent | Records a handoff under a close's name; wrong whenever the agent hands off early, late, or not at all |
| 2. pact observes the export and writes a row | One place to read | pact would need a process to notice, or would write history on someone else's command; a second copy of a fact the tracker owns |
| 3. pact records the handoff; recount derives the close from the tracker | No new write; each fact has one source | recount gains an optional reader; no close where the export is absent |
| 4. An explicit `pact close` | Unambiguous | A second close command beside `bd close`; ceremony that would be skipped |

**Decision.** Option 3. Five facts, five sources: agent departure (`left`,
Phase 2), handoff (the message), close (the tracker export), verification and
integration (the `merged` row). No row named `closed` exists.

**Consequences for pact.** None in code. The protocol text already separates
closing from handing off.

**Consequences for recount.** An optional, tolerant reader of
`.beads/interactions.jsonl`. `closed_from` becomes `bead-closed`, `handoff` or
`last-release`, the last two labelled estimates; the handoff time gets its own
field.

**Migration.** None. Where the export is absent — bd's audit trail off, or no
tracker — recount behaves as today and says the close is estimated.

**Tests.** Phase 0 task R6.

**Reversal.** Fleets that run with no tracker and need closes: then option 4.

## D16 — `pact plan next` is a read-only ranking

**Existing behaviour.** `pact plan ready` (`plan::ready`) already lists beads
whose dependencies have all landed, with `ready_since` and `ready_secs`, and
branches finished but not merged. It is read-only. Nothing ranks the list
beyond its sort order, and `src/plan.rs` says the module lints a plan and
does not make one.

**Options.** A read-only recommendation; a deterministic ordering of ready
beads; a generator of dispatch suggestions; a command that dispatches. The
first two are the same command. The third names agents, which pact cannot
know. The fourth needs a process that outlives the invocation.

**Decision.** `pact plan next [--manifest <file>] [--limit N] [--json]`: the
ready set of `plan ready`, ordered by stated deterministic rules, each line
carrying its reasons. It creates no task, changes no assignment, spawns
nothing, writes nothing, bypasses no dependency and overrides no lease.

| | |
|---|---|
| Reads | `.pact/plan.json`; the ledger (`merged`, `context`, and the `acquired` rows that name a live lease's bead); live leases through `lease::peek`; optionally a manifest for declared files |
| Order | Candidates with no declared file under a live lease first (with a manifest); then longest remaining dependent chain; then oldest ready; then id |
| Bounded by | `policy.concurrency-cap`, when set, minus attempts in flight **estimated from live leases** (D20) |
| Never offered | A bead with an unlanded dependency; a bead with any ledger row. A bead given to an agent that has not yet written a row **is** offered: without `dispatched` nothing records it (D20) |

Each candidate, as `--json` prints it:

| Field | Content |
|---|---|
| `bead`, `rank` | The candidate and its position |
| `ready_since`, `ready_secs` | From `plan::ready` |
| `blocked` | Top level, not per candidate: every bead of the plan with no ledger row and an unlanded dependency, with the dependencies it waits on. Always listed; there is no `--all` |
| `held` | Declared files currently leased, with holder and remaining time; only with `--manifest` |
| `reasons` | The rules that placed it, as strings: `critical-path: 4 dependents downstream`, `ready 31m` |
| `dependents`, `chain` | Unlanded beads downstream, and the longest chain of them: the ranking key |
| `within_cap` | Inside the slots the cap leaves; `null` with no cap |
| `missing` | What could not be evaluated for this candidate: `no manifest entry for this bead`. The top level's `missing` holds the rest: `no manifest: file overlap unknown`, `no dispatched rows: in-flight attempts estimated from live leases`, each absent policy |

The top level of the JSON carries `"advisory": true`, so a consumer cannot
mistake the ranking for an instruction.

There is no estimated coordination cost and no confidence score in the first
version: no validated evidence exists to compute either, and a number without
one would be read as one.

**How an orchestrator uses it.** Call it when a slot frees up; take the first
candidate with an empty `held`; spawn the agent, whose first act is to acquire.
The orchestrator may ignore the order; what it did instead is visible in the
`acquired` rows that follow. *(Revised 2026-12-10: this said "record it with `pact
plan dispatch`", which is deferred — D20.)*

**Consequences for recount.** Reading `policy.*`; `dispatched` only if D20's 3B
is ever opened.

**Tests.** Ranking as a pure function of snapshot and ledger, table-driven;
the invariant "a question must not mutate" — it creates no `.pact/` and
sweeps no lease.

**Reversal.** None foreseen for the read-only property.

## D17 — No `pact verify`; the `merged` row is the verification record

**Existing behaviour.** `pact merge <branch>... --verify '<cmd>'`
(`src/merge.rs`) takes the merge mutex, merges, and runs the command with
`sh -c` on the merged tree. If it passes, the verdict is `verified`. If it
fails, pact resets to the pre-merge commit and runs the command again as a
baseline: a merge that added no failing test to an already-failing branch is
re-applied and recorded as `landed-on-red`; otherwise it is `reverted` (or
`revert-failed`) and the mutex is kept. Without `--verify` the verdict is
`unverified`. One `merged` row records the verdict, `verify_secs` (baseline
included), the branches with their beads, and the merge commits. A merge that
lands nothing writes no row. The command itself and the resulting commit are
not recorded.

**Four things called verification.**

| Kind | Recorded today | Position |
|---|---|---|
| A command passed | Yes, at integration, in `merged` | Keep; add provenance |
| A task meets its acceptance criteria | No | Not modelled. A gate bead is the nearest thing, and it is measured, not enforced |
| An integration is safe | Partly: "added no new failure", by test name | That is what the baseline comparison claims and no more |
| The result is complete | No | Not derivable |

**Options.** (1) Add `pact verify -- <cmd>` writing a `verified` row.
(2) Extend the `merged` row. (3) Derive pre-merge checks from transcripts.

**Decision.** 2 and 3. No new command: it would run a command and record the
result, which is what `pact merge --verify` is, and as a voluntary step it
would go the way of lease renewal — one in 153 events. The `merged` row gains
`verify_command` (program name only) and `head`, so a verification states
what was verified (the named branches at that commit), by what, for which
beads, with what result, when. recount reads test runs before the merge from
the transcript and labels them as observed in the transcript.

**Wording rule.** A verdict of `verified` means the command exited zero.
Neither tool says the work is correct.

**Consequences for pact.** Two optional fields in Phase 2. **For recount.**
Phase 0 tasks R2 and R3.

**Reversal.** A harness with no readable transcript, in a fleet where
pre-merge results matter to an experiment.

*Revised after the Phase 2 audit, 2026-12-10: no `conflicts` count on `merged`.*
The roadmap and the study had proposed one. `src/merge.rs` aborts a merge git
cannot combine and writes no `merged` row ("A merge that lands nothing writes
no row", above), so on the only row that exists the count is 0 by
construction. Recording conflicts would take a new verdict on a new row, which
every reader would have to learn not to count as a landing, and the evidence
does not pay for that: one aborted attempt in five on the only run with
`merged` rows, a textual conflict on `tests/cli.rs` that recount had already
reported as a lease wait on that file, while the collisions that cost real
runs merged cleanly with no conflict marker ([field-runs.md](../field-runs.md)).
A failed attempt stays visible as a merge-mutex hold with no `merged` row,
which recount reads. **Reopen** if aborted attempts recur across runs and a
decision turns on why they failed (conflict, a failing commit hook, a dirty
tree) — for instance whether `pact merge` should rebase first.

## D18 — Git history is optional evidence for recount

**Existing behaviour.** recount already runs git, for worktree discovery only
(`recount/src/worktree.rs`, `recount/src/cmd/sessions.rs`). pact reads
history narrowly in `src/git_history.rs` for `commit-correlation`. Commits
carry a `Pact-Agent` trailer when agents follow the protocol.

**What git can and cannot say.**

| Situation | Effect |
|---|---|
| Uncommitted work | Invisible |
| Amend, rebase | Hashes change; a `head` recorded in the ledger may no longer exist. Match on trailer, path and time, never on hash alone |
| Cherry-pick | One change appears twice |
| Merge commits | Touch everything they merge; excluded |
| Squash merge | Per-agent trailers are lost |
| One commit, several agents' files | Attributed to the trailer's agent only |
| No trailer | Unattributed, not guessed |

**Decision.** From Phase 1, recount may read `git log --no-merges
--name-only` with trailers, bounded to a run's time window, when a repository
is given and git is present. It reports file overlap and concurrent overlap
as facts and re-touches as rework *candidates*; it never reports rework. With
no git, a shallow clone or pruned branches, the git-backed lines are `null`
with a note and every other part of the report is unchanged.

**Consequences for pact.** None. **For recount.** One module, no dependency
(a subprocess it already uses), the two-second budget as a gate.

**Tests.** A fixture repository built by script: two agents on one file in
sequence, in parallel, an amended commit, a commit without a trailer, no git
at all.

**Reversal.** If candidates prove to be noise when read by a human in
Experiment E.

## D19 — The plan snapshot keeps no file lists

**Existing behaviour.** A manifest entry has `files`; `pact plan lint` checks
them for intra-wave overlap and hot files. The snapshot `.pact/plan.json`
holds `at`, `edges`, `waves`, `gates` and `additions` — the struct's comment
says files are "still absent and still the linter's business", a test is
named `the_snapshot_records_waves_and_gates_but_not_files`, and `docs/reference/plan.md`
says the same. Consumers of the snapshot: `pact handoff`, `plan ready`,
`plan add`, `pact merge` (handoff gaps), `--check gate-order`, and recount.
None needs files.

**Options.**

| Option | For | Against |
|---|---|---|
| 1. Keep the snapshot minimal | Nothing changes; documentation stays true | A dispatch-time overlap check needs another source |
| 2. Add file paths | One artifact | Commits a plan's *intent* as if it were evidence; reverses a stated choice; declared files are often wrong |
| 3. Derive overlap from leases and git | Uses what happened | After the fact only |
| 4. A separate optional artifact | Explicit | It already exists: the manifest |

**Decision.** 1, with 3 for analysis and 4 for the one online use. After a
run, recount measures overlap from what was leased and committed. At dispatch
time, `pact plan next --manifest <file>` reads the manifest it is handed and
the live leases and persists neither. The earlier proposal of a `declared`
field on `acquired` rows is withdrawn with the file lists it needed.

**Consequences.** No schema change in either tool. Policy P5 works only when
the orchestrator passes the manifest, and says so when it does not.

**Reversal.** An analysis that needs intended-versus-actual footprint and
cannot get the manifest. None is planned.

## D20 — Phase 3 splits: advisory scheduling without dispatch, and dispatch only on evidence

**Context.** The roadmap made Phase 3 depend on Phase 2's `dispatched` row, "to
count attempts in flight", and its definition of done named `plan dispatch`.
The Phase 2 audit deferred `dispatched` and `pact plan dispatch` (`pact-892`)
because no run showed `ready_to_first_observed_activity` misleading. Kept as
written, Phase 3 could not start without reversing that decision on no evidence.

**What each Phase 3 capability needs.**

| Capability | Grounded in | Needs `dispatched`? |
|---|---|---|
| Ready set, dependency-aware order, reasons, `blocked` | `.pact/plan.json`, `merged` rows | No |
| Critical path, ready age, `policy.dispatch-max` flag | Plan edges, `merged` times, snapshot and addition times | No |
| Lease overlap with `--manifest` (P5) | Live leases, the manifest | No |
| Policy reporting | `context` rows | No |
| Age thresholds on `plan ready` (P6) | `released` and `merged` rows | No |
| Bead in doctor's fleet liveness; retry budget (P7, P8) | Leases, `acquired` rows, `attempt` | No |
| Concurrency cap (P4) | Live leases name each attempt's bead once it has acquired | Only for the window between spawn and first acquire |
| Exact in-flight count; spawn latency; dispatch delay; attempts that never acquired | — | **Yes** |

**Decision.** **3A** is everything in the first seven rows, built on records pact
already writes. The cap counts distinct unlanded beads named by a live lease's
`acquired` row, and says every time that it is an estimate and what it misses: an
agent spawned that has not yet acquired. **3B** is the last row, and is not
scheduled. It is proposed only when a concrete case shows the estimate
insufficient. The evidence that would open it is that which reopens `pact-892`:

- a run in which `plan next` offered a bead already given to an agent that had not
  yet acquired, and two agents worked it;
- a run whose realised concurrency, read from holds, exceeded its
  `policy.concurrency-cap` because of spawn-to-acquire lag;
- a run in which a bead's first row is not its agent's first act (an orchestrator
  leasing on a worker's behalf);
- an experiment that needs spawn latency or attempts per bead measured, not
  estimated (T4, Q5, R8).

**Consequences.** No new event, no new flag on `acquire`. Phase 3's definition of
done changes from "a wave run with `plan next`, `plan dispatch` and `merge`" to
"with `plan next` and `merge`". Experiments A and B lose `dispatched` from their
instrumentation and gain a stated limitation instead (the study, §14). An
orchestrator that wants the cap to hold must have each worker acquire as its
first act (`docs/how-to/fleet-patterns.md`).

**Cost.** Between spawning an agent and its first acquire, the cap is
under-counted and that agent's bead is still offered. The window is the agent's
start-up: on `2026-12-10-p2fleet`, each worker's first row was its own acquire,
within three seconds of its wave's others.

**Reversal.** Any item in the list above, observed.

## Rejected alternatives

| Alternative | Rejected in | Why |
|---|---|---|
| A `closed` event written by `pact handoff` | D15 | A handoff is not a close |
| A `verified` event and a `pact verify` command | D17 | Repeats `pact merge --verify` |
| UUIDv7 or ULID event ids | D12 | A random source on the lease hot path for ordering `at` already gives |
| File lists in the plan snapshot; a `declared` field on `acquired` | D19 | Intent recorded as evidence |
| A persistent execution graph or database | D3, D4 | A second copy of facts owned elsewhere |
| A model call inside either binary | D6 | Not reproducible; a mandatory dependency |
| A per-agent score or ranking | D10 | Activity is not progress; the join is weak |
| A voluntary heartbeat or progress report | D9 | One renewal in 153 events |
| A scheduler that spawns, stops or reassigns | D5 | pact has no process between invocations |
| A generic correlation id, `parent_event_id`, `schema_version` | D8, D12 | Typed keys and `pact_version` already answer the questions |
| A per-run ledger cap now | — | Needs run identity first; the current cap stays and is reported |
| An experiment harness inside pact or recount | D14 | The tool under evaluation must not run its own evaluation |

## D21 — Telemetry correlates; the ledger records

**Context.** A local SigNoz receives pact's traces and metrics and Claude Code's
metrics, logs and (beta) traces. The question was whether telemetry should feed
scheduling or recount, and which identifiers join it to the ledger. Measured on
2026-12-10 with Claude Code 2.1.341 and pact 0.21.0:

| Observation | Consequence |
|---|---|
| No `OTEL_*` variable reaches a Claude Code tool shell, from `settings.json` or from the spawner's environment | pact under an agent exports only when it reads its configuration after the shell starts: a mise `[env]` block through the shim |
| `session.id` on pact spans equals Claude Code's, but every subagent reports its parent's | session joins a run to its conversation, not a worker to its transcript |
| With Claude Code tracing on, each tool shell receives a W3C `TRACEPARENT`; Claude Code's `claude_code.tool` span carries `agent_id`, the id in `subagents/agent-<id>.jsonl` | pact adopting `TRACEPARENT` nests its root span under that tool span: `pact.agent` → `agent_id` is exact |
| Claude Code prompt and response attributes arrive as `<REDACTED>` by default | content stays out unless `OTEL_LOG_USER_PROMPTS` / `OTEL_LOG_TOOL_DETAILS` are set; they are not |

**Decision.**

1. **SigNoz is an exploration and correlation layer, never a source of record.**
   `.pact/events.jsonl` stays authoritative for coordination, transcripts for
   execution detail, git for landing. Nothing a scheduling decision depends on is
   read from telemetry: `plan next` never queries a collector.
2. **pact exports identifiers that already exist, nothing new.** `pact.run` and
   `pact.attempt` on the root span (span-only, so no per-run metric series), and
   the adopted `TRACEPARENT`. No new id, no new event.
3. **recount gains no OpenTelemetry dependency and reads no collector** (D2 holds:
   offline, store-less). A telemetry-derived figure, if ever wanted, enters
   recount as an exported file it is handed, with `kind` no stronger than the
   join that produced it.
4. **Telemetry-derived insight reaches scheduling only as an explicit `policy.*`
   context row** set by a person or orchestrator, and under the ladder in Phase 4.

**Cost.** A worker's pact spans need two settings at once: the shims first on
`PATH` (for pact's endpoint) and Claude Code tracing on (for the parent). Without
the second, pact still exports but starts its own trace.

**Reversal.** A scheduling question that the ledger and transcripts cannot answer
and a trace can, shown on a real run; then the field moves into the ledger, not
the scheduler into the collector.

## D22 — Collaborative messaging over DoltLite

**Context.** Developers on different machines want their agents to exchange
messages. Today messages cross machines only by committing
`.pact/messages.jsonl` on code branches.

**Decision (proposed).** An opt-in Collaborative mode stores messages, and
only messages, in a local DoltLite database synchronized through a remote the
user controls. Leases, events, watches, plans and scheduling stay local in both
modes. Solo stays the default and unchanged. It narrows D3 for the opt-in mode
only. The full record, with alternatives, risks and the spike that can reverse
it, is [collaborative-messaging-doltlite.md](../collaborative-messaging-doltlite.md).

**Reversal.** Any Phase 0 exit criterion failing: no static musl build, a lease
hot-path regression, an unreliable two-clone exchange, or a cost above the
agreed thresholds. A pact-owned git ref for messages is then the next
alternative.
