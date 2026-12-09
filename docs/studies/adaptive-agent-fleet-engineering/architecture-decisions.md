---
title: Architecture decisions — adaptive agent fleet engineering
description: Fourteen proposed architecture decisions for evolving pact and recount, each as a short record — context, decision, rationale, cost, and what would reverse it.
audience: contributors
---

# Architecture decisions

The decisions behind [the study](../adaptive-agent-fleet-engineering.md),
section 16. Each is **proposed**: none is accepted until a maintainer says so.
The format is the same for all — what forces the decision, what is decided,
why, what it costs, and what evidence would reverse it.

| # | Decision | Status |
|---|---|---|
| D1 | pact stays a coordination runtime | Proposed |
| D2 | recount stays offline, local-first and store-less | Proposed |
| D3 | JSONL files remain the source of truth | Proposed |
| D4 | The execution graph is derived, never persisted | Proposed |
| D5 | Policies are advisory and deterministic before anything adaptive | Proposed |
| D6 | Semantic analysis is optional and outside both binaries | Proposed |
| D7 | Other agents are supported by declaration and a neutral ledger format | Proposed |
| D8 | Schemas evolve additively, with absence as a value | Proposed |
| D9 | Instrumentation is a by-product, gated by the benchmark budget | Proposed |
| D10 | Metrics are never shown to agents and never rank them | Proposed |
| D11 | The task lifecycle stays in the tracker; pact records three facts about it | Proposed |
| D12 | Events get a durable id | Proposed |
| D13 | Recorded causes go in the ledger; inferred causes never do | Proposed |
| D14 | A recommendation becomes a default only at validation level 4 | Proposed |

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
(`docs/architecture.md`). pact also must not read a harness's state directory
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
only thing pact stores that it cannot derive" (`docs/architecture.md`). A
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

## D5 — Policies are advisory and deterministic before anything adaptive

**Context.** "Adaptive scheduling" suggests a component that decides and acts.

**Decision.** A pact policy is a ranking printed by a read-only command or a
threshold recorded as a `policy.*` context row. pact does not spawn, stop,
reassign or re-prioritize anything. No policy uses a model.

**Rationale.** pact has no process that could act between invocations. Its
planning module says "This lints a plan; it does not make one"
(`src/plan.rs`). Gates are measured, not enforced (`docs/plan.md`), for a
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

**Rationale.** `docs/studies/system-one-triage.md` measured the one promising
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

## D11 — The task lifecycle stays in the tracker; pact records three facts

**Context.** The brief asks for explicit task state transitions. pact has no
tasks.

**Decision.** `bd` remains the tracker. pact records dispatch (`dispatched`),
close (`closed`) and verification (`verified`), and recount derives the state
machine from those plus the existing rows.

**Rationale.** pact removed its runtime dependency on bd in 0.9.0 after bd's
CLI semantics broke it (`src/msg.rs`). Duplicating the tracker's states in the
ledger would create two sources of truth for one fact — the reason
`src/events.rs` gives for not logging messages there.

**Cost.** recount's task states are derived, so they are only as good as the
plan snapshot and the three rows.

**Reversal.** A fleet that uses no tracker at all. Then the plan snapshot plus
these rows is already enough.

## D12 — Events get a durable id

**Context.** Rows are referenced by line number; the file is rewritten past
5000 lines.

**Decision.** Add `id`, computed with the chain hash and covered by it.

**Rationale.** A causal edge needs two stable ends. Line numbers are also what
annotations use (`covers_lines`), so the same instability already touches an
existing feature.

**Cost.** Sixteen bytes per row and one hash.

**Reversal.** None.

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
(`docs/audit.md`, "What the log cannot tell you" documents two wrong ones
drawn from a correct log). Only a comparison across runs separates them.

**Cost.** Improvements land slower.

**Reversal.** None; the thresholds inside level 4 (runs per arm, guardrails)
are tunable.
