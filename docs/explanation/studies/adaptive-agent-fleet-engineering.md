---
title: From Agent Coordination to Adaptive Agent Fleet Engineering
description: An architecture and research study of how pact (coordination runtime) and recount (execution intelligence) can grow into a system that measures, diagnoses and progressively improves how a fleet of coding agents works — grounded in the two codebases as released, eleven verified papers, and an experimental program.
audience: contributors
---

# From Agent Coordination to Adaptive Agent Fleet Engineering

**Question.** How do pact and recount evolve into a system that does not merely
coordinate agent work, but continuously understands, measures and improves the
effectiveness of an entire agent fleet?

**Answer, in one paragraph.** Most of the loop already exists and it is
closed by hand. pact writes an append-only, chain-hashed ledger; recount joins
it to transcripts and reports friction with evidence and confidence; a human
reads the report and changes pact, the protocol block, or the fleet recipe.
What is missing is not an analytics platform or a scheduler. It is five small
things: **identifiers** that make events joinable without inference (an event
id, a run, an attempt), **four ledger rows** that turn recount's current
inferences into measurements, a **derived execution graph** inside recount, a
set of **advisory, deterministic policies** on top of `pact plan ready`, and a
**validation ladder** that decides when a recommendation is allowed to become a
default. pact stays a daemon-less coordinator. recount stays offline and
store-less. JSONL stays the source of truth.

Study date: 2026-12-10. Code inspected: pact **0.18.0** (`351d0a6`) and recount
**0.3.0** (`8b0dca1`). Neither default branch carries code past its latest
tag, so "released" and "current" are the same thing throughout.

**Revised 2026-12-10** after a second inspection of both repositories. Five
open questions were decided and three proposals withdrawn: there is no
`closed` row, no `verified` row and no `pact verify` command, and the plan
snapshot gains no file lists. The first milestone changes recount only. A
hardening pass the same day added an evidence contract — every reported figure
states its kind, sources, coverage and limits — and one correction of
vocabulary that applies throughout this document: what recount 0.3.0 calls
`dispatch-delay` is the interval from ready to the **first observed ledger
activity**. No dispatch is recorded today, so wherever "dispatch delay"
appears below as something already measured, read that interval. See
[phase-0-implementation-spec.md](adaptive-agent-fleet-engineering/phase-0-implementation-spec.md).

## How to read this document

Every claim carries one of five labels. They are not decoration: a reader
planning work should treat them differently.

| Label | Means |
|---|---|
| **[Confirmed]** | Read in the code or docs of the versions above; the path or symbol is named |
| **[Proposed]** | A design this study recommends; nothing implements it |
| **[Research-backed]** | A hypothesis supported by a cited paper's experiment, on that paper's workload |
| **[Untested]** | An assumption nobody has measured, here or in the literature |
| **[Open]** | A question that needs an explicit decision or an experiment |

Paths written `src/…`, `docs/…` are in the pact repository. Paths written
`recount/src/…`, `recount/docs/…` are in the
[recount repository](https://github.com/chussenot/recount).

Supporting documents, each with one job:

- [architecture-decisions.md](adaptive-agent-fleet-engineering/architecture-decisions.md) — the decisions, as records
- [event-model.md](adaptive-agent-fleet-engineering/event-model.md) — the envelope, the vocabulary, the migration
- [metrics-catalog.md](adaptive-agent-fleet-engineering/metrics-catalog.md) — every metric, formula and limit
- [research-review.md](adaptive-agent-fleet-engineering/research-review.md) — paper by paper, with what was and was not verified
- [implementation-roadmap.md](adaptive-agent-fleet-engineering/implementation-roadmap.md) — phases, changes, tests, definitions of done
- [phase-0-implementation-spec.md](adaptive-agent-fleet-engineering/phase-0-implementation-spec.md) — the first milestone, task by task

## 1. Executive summary

1. **pact has no task lifecycle, and should not grow one.** **[Confirmed]**
   Tasks live in `bd`; pact reads only the committed
   `.beads/interactions.jsonl` (`src/beads.rs`) and a linted plan snapshot
   (`src/plan.rs`, `SNAPSHOT_PATH`). A task's state is therefore *derived*
   today: started = first ledger row naming the bead, closed = first handoff
   message or last release, integrated = a `merged` row. The right move is to
   make the three weakest derivations recorded (dispatch, close, verification),
   not to move the tracker into pact.
2. **The ledger has no durable event identity.** **[Confirmed]** Events are
   referenced by 1-based line number (`Event::covers_lines`,
   `recount explain --event-line`), and the log is rewritten to its newest 4000
   lines past 5000 (`MAX_LINES`, `KEEP_LINES` in `src/events.rs`). Causal links
   cannot be persisted against a number that moves. An `id` field is the
   prerequisite for everything else in this study.
3. **recount 0.3.0 does not yet read what pact 0.18.0 started writing.**
   **[Confirmed]** `recount/src/pact_events.rs` does not deserialize `merged`
   rows, `verdict`, `verify_secs`, `head`, `content_hash` or `context` values,
   and `recount/src/pact_plan.rs` does not read the plan's `additions`. recount
   still dates a merge from the merge-mutex acquire note
   (`recount/docs/friction.md`). The cheapest measurable win in the whole
   roadmap is on the reader's side.
4. **More agents is not more throughput.** **[Research-backed]** Kim et al.
   report multi-agent changes against a single-agent baseline ranging from
   +80.8% to −70.0% depending on task structure, with all multi-agent variants
   degrading on sequential planning; Geng and Neubig report that their
   worktree-isolated multi-agent method improves benchmark scores but costs
   more and does not substantially reduce wall-clock time. pact's own field
   data agrees in kind: `recount/docs/friction.md` shows runs where observed
   agent-time is 6× the wall-clock. The target is verified work landed per unit
   of wall-clock and cost, not concurrency.
5. **Voluntary progress signals will not be sent.** **[Confirmed]**
   `src/activity.rs` records one renewal in 153 events across the field runs,
   and the protocol block records agents skipping every optional step. Progress
   and blocked-state therefore have to be **by-products** of commands agents
   already run, plus what the transcript and git already record. A design that
   depends on agents calling `progress.reported` is a design that depends on
   the one thing the evidence says does not happen.
6. **Model reasoning time is not observable and is never reported.**
   **[Confirmed]** `recount/src/activity.rs` and `recount/docs/friction.md`
   state it: the gap between a tool result and the next call is *unattributed*,
   not idle and not thinking. Every metric in this study respects that
   boundary.
7. **Scheduling stays advisory and deterministic.** **[Proposed]** pact has
   no daemon and "scheduling waves" is explicitly out of scope
   (`src/plan.rs` module doc). Policies are ranked answers from a read-only
   command and thresholds recorded as `context` rows in the same chain-hashed
   ledger. pact never spawns, stops or reassigns an agent.
8. **recount never writes to pact.** **[Proposed, preserving a confirmed
   invariant]** The dependency is one-way (`recount/docs/spec.md`). A
   recommendation reaches pact only through a human or orchestrator running
   `pact context set`, which is also what makes the policy change visible to
   the next analysis.

## 2. Problem statement

A fleet of coding agents fails in ways a coordination tool does not see. pact
prevents two agents from overwriting each other and gives them a channel. It
does not know whether the work was decomposed well, whether an agent spent
forty minutes re-deriving what a peer already knew, whether a message changed
anything, or whether a "closed" bead was correct.

recount was built for one slice of that: *session testimony* — given a ledger
row, find the transcript that explains it (`recount/docs/spec.md`). Version
0.3.0 added `recount friction`, which reports where time went.

The two together already answer "what slowed this run down". They do not yet
answer:

- **Which inefficiency was the cause and which the symptom?**
- **What would have happened under a different plan or policy?**
- **Did the change we made last time help?**

Those three are the difference between observability and engineering. The rest
of this document is about closing that gap with the least new machinery.

### What this is not

Not a multi-agent framework, not a telemetry platform, not an LLM scheduler,
and not a productivity scoreboard. Section 16 states each as a non-goal with
its reason.

## 3. Current architecture assessment

### 3.1 pact 0.18.0 — confirmed

pact is one Rust binary with no daemon, no database and no config file
(`README.md`, "What pact deliberately is not"). Every command reads files under
`.pact/`, maybe changes them, and exits.

```mermaid
flowchart LR
    subgraph Fleet
        O[Orchestrator]
        A1[Agent 1]
        A2[Agent 2]
    end
    BD[("bd task tracker")]
    O -- "plan lint / plan ready / merge / context set" --> P[pact CLI]
    A1 -- "lease / msg / watch / handoff" --> P
    A2 -- "lease / msg / watch / handoff" --> P
    O -. "bd create / close" .-> BD
    A1 -. "bd update --claim / close" .-> BD
    P --> EV[".pact/events.jsonl<br/>committed, chain-hashed, capped"]
    P --> MS[".pact/messages.jsonl<br/>committed, capped"]
    P --> PL[".pact/plan.json<br/>committed snapshot"]
    P --> LK[".pact/leases, waits, read, activity<br/>local"]
    BD -. "interactions.jsonl (committed export)" .-> P
    HS[("~/.claude/projects<br/>transcripts")]
    A1 -. writes .-> HS
    A2 -. writes .-> HS
    EV --> R[recount CLI]
    MS --> R
    PL --> R
    HS --> R
    R --> REP["sessions / at / explain / testify / friction<br/>stdout only, no store"]
    REP -. "read by a human" .-> O
```

| Capability | Where | Notes |
|---|---|---|
| Advisory leases with TTL, steal, sweep, reclaim | `src/lease/` | The acquire race is argued once in `src/lease/lifecycle.rs` |
| Event ledger | `src/events.rs` (`Event`, `append`, `stamp_context`) | Flat struct, `kind` is a `String`, every newer field optional; capped at 5000 lines |
| Attribution chain on every row | `Event::{agent, harness, model, harness_session, harness_subagent, branch, worktree, invoked_from}` | `model` is declared via `PACT_MODEL` only (`src/harness.rs`) |
| Task reference on a row | `Event::bead`, parsed once from the lease note by `beads::bead_id_in` | No `--bead` flag; convention held across 26 agents |
| Refusal facts | `Event::{holder, holder_remaining_secs, holder_branch, holder_worktree}` | Structured since pact-1gv.1 |
| Messaging, threads, read cursors | `src/msg.rs` (`Record`), `.pact/read/<agent>.json` | Read state is local, so a sender on another machine cannot see it |
| Watch → diff on release | `src/watch.rs` (`notify_release`) | Writes `notified` / `watch-delivery-failed` rows |
| Handoff to dependents | `src/cli/commands/handoff.rs`, `msg::HANDOFF`, `Record::handoff_from` | Free-text findings plus a confidence tier; a bead with no dependents writes nothing |
| Plan lint, snapshot, late additions | `src/plan.rs` (`lint`, `Snapshot`, `Addition`) | pact lints a plan; it does not make one |
| What can start, what is unmerged | `src/plan.rs` (`ready`, `StartReady`, `Unmerged`) | Read-only, from the snapshot and `merged` rows |
| Merge under a mutex with verification | `src/merge.rs` (`MergeOutcome`), `Event::{merged, merge_commits, verdict, verify_secs}` | The only verification outcome pact records |
| Run constraints | `events::CONTEXT_KIND`, `pact context set` | Free-form keys; starter vocabulary in `docs/how-to/fleet-patterns.md` |
| Liveness as a by-product | `src/activity.rs` (`touch`, `Liveness`) | 14.7 µs per invocation, measured |
| Offline checks | `src/audit/` (`Check`: double-win, stale-holds, chain-integrity, commit-correlation, topology, merge-divergence, claim-lease-divergence, retry-storm, silent-contention, gate-order) | `--export` and `--compare` exist |
| Read-only MCP observation | `src/mcp.rs` | No write path, by design |
| OTLP export, off by default | `src/otel.rs`, `docs/reference/telemetry.md` | No paths or agent names as metric dimensions |

### 3.2 recount 0.3.0 — confirmed

One binary, six dependencies, no persistence (`recount/docs/explanation/architecture.md`).

| Capability | Where | Notes |
|---|---|---|
| Transcript connectors | `recount/src/connector/` (`Connector`, `registry`) | Exactly two: `claude_code`, `generic_jsonl` |
| Ledger → transcript join | `recount/src/join.rs` | Keyed tier (by `harness_subagent`) and scored topological tier; a keyed answer is demoted to a *lead* when several agents share a session |
| Tool-call reconstruction | `recount/src/activity.rs` (`ToolCall`, `ToolResult`, `Compaction`, `Denial`) | Pairs `tool_use` with `tool_result` by id; Claude Code only |
| Time accounting | `recount/src/friction/transcript.rs` (`timing`, `Timing`) | `tool_secs`, `waiting_tool_secs`, `unattributed_secs` |
| Runs, concurrency, lease-wait critical path | `recount/src/friction/mod.rs` (`runs`, `peak`, `CriticalPath`) | Runs are split at a silence gap, default 2 h |
| Beads, waves, bead critical path | `recount/src/friction/plan.rs` (`BeadRow`, `WaveRow`, `PlanReport`) | From `.pact/plan.json`, `bead` stamps and handoff threads |
| Friction findings | `recount/src/friction/mod.rs` (`Finding`, `Category`, `Confidence`, `Cause`, `Evidence`) | 27 detectors; measured vs estimated vs unknown durations never mixed |
| Audit annotation | `recount/src/cmd/testify.rs` | Reads `pact audit --json` |

### 3.3 Capabilities versus gaps

| Need | Exists today | Gap | Owner |
|---|---|---|---|
| Durable event reference | Line number; `chain_hash` binds adjacent lines | No id; numbers shift when the log is trimmed | pact |
| Run identity | Silence-gap split in recount; free-form `context` rows | No declared run id on rows | pact |
| Task attempt | None | A re-dispatched bead is indistinguishable from a continued one | pact |
| Dispatch instant | Inferred from the bead's first lease row | Spawn latency and lease-late agents are invisible; `dispatch-delay` is *estimated* | pact |
| Task close | First handoff message, else last release (`closed_from`) | A leaf bead has no recorded close | pact |
| Departure | "After its last recorded activity" | Every `*-after-exit` finding rests on an inference | pact |
| Message read time | `.pact/read/`, local | Measurable on one repository in eight (`recount/docs/friction.md`) | pact |
| Lease wait duration | Refusal paired with later acquire; `.pact/waits/` local breadcrumbs | The `--wait` path leaves no committed measurement | pact |
| Verification outcome | `merged.verdict`, `verify_secs` | Nothing for a test run outside `pact merge`; recount does not read `verdict` | both |
| Structured handoff | Free text + confidence | No state / evidence / remaining / acceptance fields | pact |
| Reads pact 0.18 rows | — | `merged`, `reclaimed`, plan `additions`, `context` values unread | recount |
| Token and cost accounting | `message.usage` exists in transcripts, unread | No resource metrics at all | recount |
| Execution graph | Implicit in `friction::plan` and `join` | No explicit node/edge model, no export | recount |
| Failure attribution | `cause` label per finding | No propagation from an origin to dependent work | recount |
| Rework from git | `remerge`, `interleaved-edits` (transcript) | No churn/revert analysis of committed work | recount |
| Run-to-run comparison | `pact audit --compare` | Nothing equivalent for friction | recount |
| Non-pact coordination evidence | `generic_jsonl` for transcripts | The ledger reader is pact's schema, by name | recount |
| Policy record | `context` rows | No reserved `policy.*` keys, no reader | pact |

One inconsistency found while reading, worth fixing independently of this
study: `docs/reference/audit.md` ("What audit deliberately cannot see") says an exit-2
conflict writes no event, while `src/events.rs` documents the `refused` kind
and pact's own ledger holds 71 of them. **[Confirmed]** The paragraph predates
pact-1gv.1.

## 4. Scientific research review

Full notes, including what was read verbatim and what was not, are in
[research-review.md](adaptive-agent-fleet-engineering/research-review.md). All
eleven arXiv identifiers below resolved on 2026-12-10 and their titles match,
with one correction: paper 7 is titled "… **A Survey of** Evidence Tracing and
Execution Provenance in LLM Agents".

| # | Paper | What it establishes (on its own workload) | Transfers to | Do not generalize without validation |
|---|---|---|---|---|
| 1 | [Failure-aware observability](https://arxiv.org/abs/2606.01365) (Li et al., 2026) | On 165 GAIA tasks with one 3-agent configuration, 58.1% of tokens in warned failed runs are spent after the first warning; a 10-task intervention pilot moved that fraction from 0.638 to 0.304 | recount: online-style signals (loops, low information gain, tool instability) as offline detectors first; "tokens after first warning" as a metric | One agent configuration, one benchmark, QA not coding; the pilot is "directional" by the authors' own word |
| 2 | [Asynchronous SWE agents (CAID)](https://arxiv.org/abs/2603.21489) (Geng, Neubig, 2026) | Central manager + dependency graph + isolated git worktrees + test-gated merge beats single-agent on Commit0-Lite and PaperBench; worktree isolation beats soft isolation | pact: independent support for the orchestrated-wave pattern and `pact merge --verify`; Experiment A and B design | 2–4 engineers, benchmark repositories, a different harness (OpenHands); cost goes up |
| 3 | [FALAT](https://arxiv.org/abs/2606.00765) (Rafi et al., 2026) | Typed step dependencies plus hierarchical search raise step-level attribution on Who&When to 46.0% (algorithm-generated) and 29.1% (hand-crafted) at best | recount: the dependency *types* as an edge vocabulary; attribution as ranked candidates, never a verdict | Accuracy is below 50% even at best; relies on LLM judgments |
| 4 | [Protocol-driven MAS (SEMAP)](https://arxiv.org/abs/2510.12120) (Mao et al., 2025) | Behavioural contracts, typed messages and lifecycle gates cut LLM-judged failure counts by 8.3%–69.6% across four tasks | pact: structured handoff fields; gates as first-class plan entries (already there) | No ablation, no repeated runs, LLM judge; function-level tasks |
| 5 | [What must agents communicate](https://arxiv.org/abs/2611.33318) (Chu, Shen, 2026) | Separates sufficiency, selection and utilization; on synthetic tasks a fixed fact collection reaches 60/60 where pooled probability reports reach 44/60 | Both: the three-way split of §10; facts over conclusions in handoffs | Synthetic tasks, small open models; the authors say generalization is open |
| 6 | [Self-resource allocation](https://arxiv.org/abs/2504.02051) (Amayuelas et al., 2025) | A planner that assigns work and lets workers act beats a step-by-step orchestrator on efficiency; telling the planner worker capabilities helps with weak workers | pact: plan-then-execute (waves) over per-step orchestration; capability hints as plan data | A cooking game (CuisineWorld), 1–6 agents |
| 7 | [Agent traces to trust](https://arxiv.org/abs/2606.04990) (Wang et al., 2026, survey) | A typed provenance graph vocabulary; finds no benchmark that evaluates the whole provenance chain | recount: node and relation naming for the execution graph | A curated survey with one coder; its metrics are desiderata |
| 8 | [Trajectory analysis survey](https://arxiv.org/abs/2612.05702) (Wang et al., 2026) | Attribution outputs are rarely consumed by enhancement methods; step-level accuracy remains limited | Both: the feedback loop of §14 is the stated gap | Cross-study numbers are not comparable, per the authors |
| 9 | [Science of scaling agent systems](https://arxiv.org/abs/2512.08296) (Kim et al., 2025) | Across 260 configurations, the effect of adding agents ranges from +80.8% to −70.0% by task structure; error amplification 17.2× for independent agents vs 4.4× with centralized coordination | pact: concurrency is a policy with a measured optimum, not a maximum | Regression R² is 0.373; prompts not tuned per model |
| 10 | [Why MAS fail (MAST)](https://arxiv.org/abs/2503.13657) (Cemri et al., 2025) | 14 failure modes in 3 categories from 1,642 traces across 7 frameworks | recount: a check that §5's taxonomy does not miss a published category | Frameworks studied are chat-style MAS, not worktree fleets |
| 11 | [Who&When](https://arxiv.org/abs/2505.00212) (Zhang et al., 2025) | Best agent-level attribution 53.5%, step-level 14.2% | recount: the baseline that makes §11's confidence language mandatory | — |

Adjacent engineering literature used for design, not for evidence:
[Dapper](https://research.google/pubs/dapper-a-large-scale-distributed-systems-tracing-infrastructure/)
(trace/span identity and low-overhead instrumentation of a few common
libraries), [W3C PROV-DM](https://www.w3.org/TR/prov-dm/) (entity / activity /
agent), [IEEE XES](https://www.xes-standard.org/) (case / activity / timestamp
as the minimum event log for process mining),
[Fowler on event sourcing](https://martinfowler.com/eaaDev/EventSourcing.html)
and [Temporal's event history](https://docs.temporal.io/workflow-execution/event)
(an append-only log as the durable truth, with stated size limits).

### What the literature does not tell us

**[Open]** None of the eleven papers studies a fleet of Claude Code agents in
git worktrees coordinating through advisory leases on a real repository. The
closest is CAID, with 2–4 engineers. Every transfer above is a hypothesis about
this workload until §14's experiments run.

## 5. Problem taxonomy

For each category: what is observable today, what can be inferred, what cannot,
what instrumentation is missing, and who owns it. "Observable" means recorded
with both ends; "inferable" means one step is a judgment.

### A. Execution inefficiency

| | |
|---|---|
| Observable | Failed tool calls, call→result wall time, calls with no result, compactions (`recount/src/activity.rs`) |
| Inferable | Blind retries, repeated build failures, repeated reads (`blind-retry`, `repeated-build-failure`, `repeated-read`) |
| Not inferable | Whether a repeated action was verification or waste; whether exploration was necessary; **how long the model reasoned** |
| Missing | Token usage per turn (present in transcripts as `message.usage`, unread); a progress signal independent of tool volume (commits, changed files, tests passing) |
| Owner | recount |

### B. Coordination inefficiency

| | |
|---|---|
| Observable | Refusals, holds, expiries, steals, reclaims, notices, sends, local reads, merges |
| Inferable | Lease waits (refusal paired with later acquire), mail after exit, silent contention, dispatch delay |
| Not inferable | What an agent did while refused; whether a read message was *used*; a dependency nobody wrote down |
| Missing | `waited`, `read`, `left`, `dispatched` rows (§8); `holder_bead` on a refusal |
| Owner | pact records, recount analyses |

### C. Planning inefficiency

| | |
|---|---|
| Observable | Plan edges, waves, gates, late additions; hot files and intra-wave overlap at lint time (`src/plan.rs`) |
| Inferable | Unplanned work, started-before-dependency, bead critical path, over-wide waves (peak concurrency vs lease waits) |
| Not inferable | Whether a different decomposition would have been better — that is a counterfactual, answerable only by experiment |
| Missing | Planned vs actual files per bead; a declared concurrency cap actually read by a consumer; task size proxy |
| Owner | both |

### D. Context inefficiency

| | |
|---|---|
| Observable | Compaction boundaries with `preTokens`; files read before and after |
| Inferable | Re-read after compaction; concurrent discovery of one file by two agents |
| Not inferable | What knowledge was actually lost; whether the agent acted on a stale belief |
| Missing | Whether the inheritance thread was read before work started (a `read` row with the thread key); handoff content structure |
| Owner | recount, with one pact row |

### E. Integration inefficiency

| | |
|---|---|
| Observable | `merged` rows with verdict (`verified`, `landed-on-red`, `unverified`, `reverted`, `revert-failed`, `already-up-to-date`) and `verify_secs`; merge divergence from content hashes |
| Inferable | Merge lag, remerge, rework after a reverted merge |
| Not inferable | Whether an interface mismatch was foreseeable; conflicts resolved by hand outside `pact merge` |
| Missing | recount reading `merged` rows at all; conflict count on a merge; post-merge fix commits linked to the merge they repair |
| Owner | recount first |

### F. Outcome inefficiency

| | |
|---|---|
| Observable | A bead's close (from the tracker's export, where it is committed), its handoff, its merge verdict |
| Inferable | A bead reopened or re-dispatched; a close followed by more commits on the same paths |
| Not inferable | **Whether the work is correct.** A passing verify command proves that command passed |
| Missing | An attempt counter; the verify command and resulting commit on the `merged` row; recount reading any of the above |
| Owner | both |

### The measurement boundary, stated once

**[Confirmed]** A Claude Code transcript stamps each line when it was written.
Between a `tool_result` and the next `tool_use` the model may have been
generating, the harness working, a human typing, or nothing at all. No line
distinguishes these. recount reports that interval as `unattributed_secs` and
never as reasoning, idle or waste. Transcripts also carry `turn_duration`
system lines with `durationMs` (`recount/docs/format-notes.md` §2.3); what that
number spans is undocumented by the harness and **[Open]** — it must be
characterized before any metric is built on it.

## 6. Target architecture

Four capabilities, two tools, one direction of dependency.

```mermaid
flowchart TB
    subgraph PACT["pact — coordination runtime (no daemon)"]
        C1["Coordination intelligence<br/>ids, run, attempt, 6 new rows,<br/>structured handoff"]
        C2["Advisory policies<br/>plan next, doctor signals,<br/>policy.* context rows"]
    end
    subgraph EVID["Evidence — append-only files"]
        E1[".pact/events.jsonl"]
        E2[".pact/messages.jsonl"]
        E3[".pact/plan.json"]
        E4["git history + Pact-Agent trailers"]
        E5["harness transcripts"]
    end
    subgraph RECOUNT["recount — execution intelligence (offline, no store)"]
        R1["Adapters<br/>pact ledger, neutral ledger, transcripts, git"]
        R2["Execution graph<br/>derived in memory"]
        R3["Analyses<br/>time, friction, progress, rework,<br/>critical path, attribution"]
        R4["Recommendations<br/>evidence, confidence, validation level"]
    end
    H["Human / orchestrator"]
    C1 --> E1
    C1 --> E2
    C1 --> E3
    E1 --> R1
    E2 --> R1
    E3 --> R1
    E4 --> R1
    E5 --> R1
    R1 --> R2 --> R3 --> R4
    R4 -- "report, stdout" --> H
    H -- "pact context set policy.*" --> C2
    C2 --> E1
```

### Responsibilities

| | pact | recount |
|---|---|---|
| Role | Coordination runtime | Execution intelligence |
| Writes | `.pact/` files | Nothing but stdout |
| Reads | Its own files, git, `.beads/interactions.jsonl` | pact's committed files, transcripts, git |
| Knows about the other | **No** | Yes, by file format only |
| Time horizon | Now, and the bounded ledger | Any window of history |
| Decides | What a claim, message, merge is | What happened and how sure we are |
| Policies | Executes explainable, recorded rules as advice | Proposes them, with evidence |
| Semantic / LLM analysis | Never | Optional, outside the binary |
| Task lifecycle | Records dispatch, close, verification as facts | Derives the state machine |

### 6.1 Execution intelligence — recount

**[Proposed]** recount gains one internal model, the execution graph (§7), and
four analyses over it that do not exist today: progress, rework from git,
resource accounting, and dependency-guided attribution. Its existing detectors
become queries over the graph rather than three separate passes
(`friction::ledger`, `friction::transcript`, `friction::plan`). This is a
refactor behind an unchanged CLI, done only when the second analysis needs the
same join the first one built.

### 6.2 Coordination intelligence — pact

**[Proposed]** pact records four facts it currently leaves to inference and
stamps three identifiers. All are optional fields or new `kind` strings; an
older reader ignores them (`Event` is `serde(default)` throughout, and `kind`
is deliberately a `String`).

### 6.3 Adaptive scheduling — pact

**[Proposed]** A read-only `pact plan next` that ranks what `plan ready`
already lists, and thresholds stored as `policy.*` context rows. §13.

### 6.4 Causal learning — pact + recount

**[Proposed]** A five-level validation ladder and an experiment record that
lives in the ledger as context rows. §14.

## 7. Execution Graph design

### Should it be a graph database? No.

**[Confirmed constraint]** recount's spec forbids persistence: "session files
are the only truth; recount owns no store that can drift from sources it does
not own." pact forbids a database. Both have measured reasons.

| Option | Verdict | Why |
|---|---|---|
| Event log as source of truth | **Keep** | It is the only thing pact cannot derive (`docs/explanation/architecture.md`); it is committed, chain-hashed, and merges by union |
| Execution graph, derived in memory per query | **Adopt** | A full pact ledger is at most 5000 rows; recount's friction ceiling is already benchmarked (`recount/docs/explanation/performance.md`) |
| Materialized analytical views | **Defer** | Only if a real windowed query exceeds the 2 s budget the spec names; then a rebuildable sidecar, never a content index |
| Persisted causal relationships | **Only the cheap, certain ones, in the event itself** | A `cause` id written by the process that *knows* the cause is a fact. A causal edge recount inferred is a hypothesis and must never be written back into evidence |

The last row is the important one. There are two kinds of edge and they have
different homes:

- **Recorded edges** — known to the writer at write time. `notified` is caused
  by a `released`; a `stolen` follows a `displaced`; a reply names
  `in_reply_to`; a handoff names `handoff_from`. These belong in the event.
- **Inferred edges** — "this failure invalidated that work". These are
  recount's output, carry a confidence, and are recomputed every time.

### Nodes and edges

```mermaid
erDiagram
    RUN ||--o{ ATTEMPT : contains
    TASK ||--o{ ATTEMPT : "executed as"
    TASK }o--o{ TASK : "depends on"
    AGENT ||--o{ ATTEMPT : performs
    ATTEMPT ||--o{ SESSION : "runs in"
    SESSION ||--o{ TOOL_CALL : issues
    TOOL_CALL ||--o| TOOL_RESULT : returns
    SESSION ||--o{ COMPACTION : suffers
    ATTEMPT ||--o{ HOLD : claims
    HOLD }o--|| PATH : on
    ATTEMPT ||--o{ COMMIT : lands
    COMMIT }o--o{ PATH : changes
    ATTEMPT ||--o{ MESSAGE : sends
    MESSAGE }o--o{ AGENT : "addressed to"
    MESSAGE }o--o| TASK : "hands off to"
    ATTEMPT ||--o{ VERIFICATION : "checked by"
    ATTEMPT ||--o| MERGE : "integrated by"
    WORKTREE ||--o{ ATTEMPT : hosts
    FINDING }o--o{ EVIDENCE : "rests on"
```

| Node | Built from | Identity today | Identity proposed |
|---|---|---|---|
| Run | Silence-gap split (`friction::runs`) | Index in the report | `run` field, from `PACT_RUN` |
| Agent | `Event::agent` | Name | unchanged |
| Task | `Event::bead`, plan snapshot | Bead id | unchanged |
| Attempt | — | Does not exist; collapses into Task | `(bead, attempt)`; `attempt` from `PACT_ATTEMPT` or a `dispatched` row |
| Session | Transcript file | `harness_session` + `harness_subagent`, or inferred | unchanged; adoption is the gap |
| Tool call / result | `activity::ToolCall` | `tool_use_id` | unchanged |
| Hold | `audit::model::Hold` in pact; re-derived in recount | Opening line number | Opening event `id` |
| Message / handoff | `msg::Record` | `id` | unchanged |
| Worktree | `Event::worktree` | Name, never a path | unchanged |
| Commit / file change | git, `Pact-Agent` trailer, `Event::head` | SHA | unchanged; recount starts reading it |
| Verification | `merged.verdict` | Row | unchanged; `verify_command` and `head` added to the row |
| Failure | A `Finding`, or a failed tool result, failed verification, reverted merge | — | Graph node with evidence |
| Recovery | `reclaimed`, a later successful attempt | — | Edge `recovers` |
| Outcome | — | — | Derived per task: `verified-merged`, `merged-unverified`, `closed-unmerged`, `abandoned`, `open` |

**Fleet** is not a node. One repository is one coordination space
(`docs/explanation/architecture.md`, "One coordination space per repository"), so the fleet
is the repository and adding an id for it would name something that already has
a name.

### Edge vocabulary

Recorded: `depends_on` (plan), `caused` (the `cause` field), `replies_to`,
`hands_off_to`, `held_during` (hold ↔ commit by `head` range), `ran_in`
(attempt ↔ session, keyed).

Inferred, each with a confidence: `blocked_by` (refusal → holder's hold),
`waited_for` (dispatch after dependency available), `informed_by` (message read
before an action on the message's paths), `rework_of` (commit touching lines a
previous attempt wrote), `invalidated_by` (work resting on a later-failed
input), `recovers`.

FALAT's typed dependencies (`follow_up`, `redundancy`, `no_influence`,
`error_shift`, `correction`, `dead_end`) map onto the *step* level inside one
session: `redundancy` is recount's `repeated-read` and `blind-retry`,
`correction` is an edit after a failed build, `dead_end` is a branch never
merged. **[Proposed]** Adopt the names for step-level edges so results are
comparable with the paper; do not adopt its LLM-judged classification as a
default.

### Output

`recount friction --json` keeps its shape. A new `recount graph --repo .
--json` emits nodes and edges as JSONL to stdout for anyone who wants to load
them elsewhere. That is an export, not a store: nothing reads it back.

## 8. Event model and schema proposal

The full field tables are in
[event-model.md](adaptive-agent-fleet-engineering/event-model.md). The
reasoning is here.

### Validating the suggested envelope against pact as it is

| Suggested field | Verdict | Reason |
|---|---|---|
| `event_id` | **Add, as `id`** | The one true gap. Line numbers are not durable past `MAX_LINES` |
| `event_type` | **Exists as `kind`** | Stays a `String` so an old pact shows an unknown kind instead of failing |
| `schema_version` | **Do not add** | `pact_version` already dates every row, and the contract is "absent means not recorded". A version integer invites readers to branch on it and break on the next one |
| `timestamp` | **Exists as `at`** | RFC 3339, nanoseconds |
| `run_id` | **Add, as `run`** | Declared by the spawner in `PACT_RUN`, like `PACT_MODEL`. No I/O on the hot path |
| `fleet_id` | **Do not add** | The repository is the fleet |
| `agent_id` | **Exists as `agent`** | |
| `task_id` | **Exists as `bead`** | Parsed once by the writer |
| `attempt_id` | **Add, as `attempt`** | Declared in `PACT_ATTEMPT`; an integer |
| `session_id` | **Exists** | `harness_session`, `harness_subagent` |
| `parent_event_id` | **Do not add** | A CLI ledger has no nesting. The only structural parent is "the hold this row belongs to", which `audit::model::reconstruct` already derives from `(agent, path)` |
| `causation_id` | **Add, as `cause`** | Only where the writer knows it. One id, optional |
| `correlation_id` | **Do not add as a generic field** | pact already has typed correlation keys — `bead`, `thread`, `path`, `run`. A generic id would be a fourth name for one of them |
| `source` | **Exists implicitly** | The file a row is in, plus `harness` and `pact_version`. recount's `Evidence::source` already names it per finding |
| `payload` | **Do not nest** | The struct is flat and every consumer (`jq`, recount, the TUI) reads it flat. Nesting now would break all of them for tidiness |

Net: **four new optional fields** — `id`, `run`, `attempt`, `cause` — stamped in
`events::stamp_context`, where `harness`, `model` and `branch` are already
stamped from the environment.

### The distinctions, as they land in pact

- **`bead`** is the logical unit of work. It outlives any agent.
- **`attempt`** is one try at it. A bead reclaimed after a dead agent and
  re-dispatched is attempt 2. Without it, a retry looks like one long slow
  task.
- **`harness_session` / `harness_subagent`** is the conversation an attempt ran
  in. One attempt may span two sessions (a resume); one session may serve
  several attempts (an orchestrator leasing on behalf of sub-agents — the case
  `recount/docs/limitations.md` documents).
- **`cause`** is the event that made this one happen.
- **`run`** is the workflow all of it belongs to.

### Vocabulary: what is new, what exists, what is derived

The suggested vocabulary has 43 events. pact needs **four new kinds**.

```mermaid
flowchart LR
    subgraph NEW["New ledger rows (pact)"]
        N1[dispatched]
        N2[waited]
        N3[read]
        N4[left]
        N5[closed]
        N6[verified]
    end
    subgraph HAVE["Already written (pact 0.18)"]
        H1[acquired / renewed / released]
        H2[refused / expired / stolen / displaced / reclaimed]
        H3[notified / watched]
        H4[merged]
        H5[context / annotation]
        H6[messages: mail, watch-notice, handoff]
    end
    subgraph EXT["Recorded elsewhere"]
        X1["transcript: tool_use, tool_result,<br/>compact_boundary, usage"]
        X2["git: commits, trailers, diffs"]
        X3["plan.json: edges, waves, gates, additions"]
    end
    NEW --> G[Execution graph]
    HAVE --> G
    EXT --> G
    G --> D["Derived: task state machine,<br/>dependency readiness, retries,<br/>recovery, integration outcome"]
```

| Family | Suggested events | Disposition |
|---|---|---|
| Run lifecycle | `run.started`, `run.completed` | **Context rows.** `pact context set run <id>` and the existing `fleet-state` key. No new kind |
| Agent lifecycle | `agent.started`, `agent.completed`, `agent.failed` | `dispatched` (new) and `left` (new). **`agent.failed` is not recordable by the agent that failed**; it is derived from a hold that expired or was reclaimed with no `left` |
| Task lifecycle | `task.created`, `.assigned`, `.started`, `.blocked`, `.unblocked`, `.completed`, `.failed`, `.cancelled` | created = plan snapshot or `plan add`; assigned = `dispatched`; started = first row with the bead; blocked/unblocked = `refused` / `waited`; completed = the tracker's close, read from `.beads/interactions.jsonl`; failed and cancelled are **derived** (no merge, or a reverted one) |
| Dependencies | `dependency.resolved`, `dependency.blocked` | **Derived.** Exactly what `plan::ready` computes from `merged` rows |
| Leases | `lease.acquired`, `lease.released` | Exist |
| Messages | `message.sent`, `.delivered`, `.read` | sent exists; delivered is meaningless in a shared file store (a message is delivered when it is appended); `read` is new |
| Handoffs | `handoff.created`, `.accepted`, `.rejected` | created exists (`msg::HANDOFF`). **accepted = a `read` row on the `bead:<id>` thread by the agent that then starts the bead.** rejected is not modelled: nothing in four field runs resembles it |
| Tools | `tool.started`, `.completed`, `.failed` | **Never in pact.** The harness records them; recount reads them. Emitting them from pact would need a hook on every tool call and would put pact on the agent's hot path |
| Progress | `progress.reported` | **Not a voluntary event.** Derived from commits under held paths, `activity` touches, verification results. See §12 |
| Context | `context.compacted` | Transcript only |
| Files | `file.changed` | git, plus `content_hash` at acquire and release |
| Verification | `verification.started`, `.completed`, `.failed` | **The `merged` row.** It already carries a verdict and a duration; two provenance fields are added. No separate row and no `pact verify` command (decision C) |
| Retry / recovery | `retry.scheduled`, `.started`, `recovery.started`, `.completed` | `dispatched` with `attempt > 1`; `reclaimed` exists. No scheduler exists to emit "scheduled" |
| Integration | `integration.started`, `.completed`, `.failed` | `merged` exists, with six verdicts and `verify_secs`. Add `conflicts` (a count) to it — *not adopted after the Phase 2 audit: see D17* |

### The four new rows

| Kind | Written by | When | Turns which inference into a measurement |
|---|---|---|---|
| `dispatched` | Orchestrator, `pact plan dispatch <bead> --to <agent>` | Before spawning | `dispatch-delay` (estimated → measured); attempts; spawn latency |
| `waited` | `pact lease acquire --wait`, at the end of the wait | By-product | Lease wait duration without pairing rows; committed, unlike `.pact/waits/` |
| `read` | `pact msg read` / `pact msg thread` | By-product | Read latency on every repository; handoff acceptance |
| `left` | `pact lease release --all` | By-product | Every `*-after-exit` finding |

Three of the four cost the agent nothing: they ride on commands already in the
protocol. That is deliberate (§1, point 5). `read` and `left` are additions
`recount/docs/friction.md` ("What pact would need to record") already asked
for.

**Two rows an earlier draft proposed are withdrawn.**

- **`closed`.** `pact handoff` is not a close: it is optional, sends nothing
  for a bead without dependents, and is independent of `bd close`
  (`src/cli/commands/handoff.rs`). A row written by it would have recorded a
  handoff under a close's name. The close is the tracker's fact; pact already
  reads it (`beads::closed_at`) and recount should read the same export.
  Agent finished, findings handed on, task closed, command passed and work
  integrated are five facts with five sources
  ([phase-0-implementation-spec.md](adaptive-agent-fleet-engineering/phase-0-implementation-spec.md)).
- **`verified`, and `pact verify`.** `pact merge --verify` already runs a
  command under the merge mutex and records the outcome. A second command
  doing the same thing elsewhere would be the same operation twice, and as an
  explicit step it would be skipped. What an agent ran in its own worktree
  before merging is in its transcript, where recount reads it.

Field additions complete it: `expired_at` on `expired` rows (the same
document's third request); `holder_bead` on `refused` rows, stamped from the
lock that already composes the refusal prose, so a wait can be joined to a
task dependency; and `verify_command` and `head` on `merged` rows, so a
verification says what ran and at which commit.

### Structured handoff

**[Confirmed]** `pact handoff` takes `--confidence` and free-text `--findings`.
**[Proposed]** Four optional flags, each stored as its own field on the message
`Record` beside `handoff_from`:

| Field | Flag | Content |
|---|---|---|
| `state` | `--state` | What is done and where it lives (branch, commit) |
| `evidence` | `--evidence` | What was run and what it showed; paths, commands |
| `remaining` | `--remaining` | What is not done |
| `acceptance` | `--accept` | How the inheritor can check the inherited work |

`--findings` stays and stays sufficient. The flags are an experiment
(Experiment D), not a mandate: SEMAP's result is on function-level tasks with
an LLM judge, and pact's own history says ceremony gets skipped.

### Compatibility and migration

1. Every addition is an optional field or a new `kind`. `Event` already
   deserializes with defaults and skips `None` on write, so a 0.18 binary reads
   a newer log, and a newer binary reads an old one.
2. Absent means "not recorded", never zero or `"unknown"` — the discipline
   `ttl_secs`, `chain_hash` and `invoked_from` already follow.
3. `id` is included in the canonical JSON the chain hash covers, so it is
   tamper-evident with the rest of the row. Rows without one keep being
   addressed by line number.
4. recount keeps `--event-line` and adds `--event-id`. It must tolerate a
   ledger with both eras forever, exactly as it already does for the
   attribution chain (`the_real_ledger_carries_both_eras` in
   `recount/src/pact_events.rs`).
5. No backfill. A log on disk cannot be repaired, and inventing ids for old
   rows would manufacture evidence.
6. `pact audit` gains counters in the style of `chain_untracked` and
   `topology_unstamped`: how many rows predate `id`, `run`, `attempt`.

### Overhead budget

**[Confirmed]** An append with no subprocess costs 549 µs and one that spawns
`git rev-parse` costs 3.19 ms (`src/activity.rs`, from `benches/lease.rs`).
**[Proposed]** The three declared fields are `std::env::var` reads; `id` is one
hash of data already serialized for the chain. The budget is: no new subprocess
on any append, and `scripts/bench-budget.sh` stays green.

## 9. Metric model

The catalog, with formulas and limits for each of 44 metrics, is in
[metrics-catalog.md](adaptive-agent-fleet-engineering/metrics-catalog.md).

### Principles

1. **Per run and per task, never per agent as a ranking.** An agent name is an
   address, reused, shared by an orchestrator and its sub-agents, and assigned
   work of unequal difficulty.
2. **Three kinds of number, never mixed** — measured, estimated, unknown —
   exactly as `recount/docs/friction.md` already does. An unknown is `null`,
   not zero.
3. **Outcome metrics are the objective; activity metrics are diagnostics.**
   A diagnostic may explain an outcome. It may never be optimized on its own.
4. **Every ratio states its denominator and its coverage.** "Read latency:
   median 4 m, over 12 of 44 messages with a recorded read."

### The five families, by headline metric

| Family | Headline | Formula | Kind |
|---|---|---|---|
| Throughput | Verified tasks landed per wall-clock hour | `count(task: outcome = verified-merged) / run.wall_secs × 3600` | Measured, once recount reads `merged.verdict` |
| Throughput | Critical-path duration | `last_available − first_start` along the bead critical path | Estimated |
| Coordination | Blocked share | `Σ measured lease-wait secs / Σ attempt span secs` | Measured numerator, bounded denominator |
| Coordination | Coordination overhead ratio | `(wait + merge-queue + dispatch-delay) / run agent-time` | Mixed; reported with its parts |
| Coordination | Message effectiveness | `count(message followed by a qualifying recipient state change) / count(message with a recorded read)` | Proxy; §10 |
| Execution | Tool failure rate | `failed_calls / calls_with_result` | Measured |
| Execution | Re-touch rate | `files changed again within the run by a later attempt / files changed` | Proxy from git; **not rework** until a human says so |
| Quality | First-pass verification rate | `count(task whose first merged row has verdict verified) / count(task with any merged row)` | Measured |
| Quality | Reopen rate | `count(task with attempt > 1 or a status change after its close) / count(closed)` | Measured with `attempt` and the tracker's export; unknown without it |
| Resources | Tokens per verified task | `Σ usage tokens in sessions joined to the task / verified tasks` | Measured where a session is keyed; otherwise unknown |
| Resources | Parallel efficiency | `run agent-time / (wall_secs × peak_concurrency)` | Bounded; **not utilization** |

### Why activity is not productivity

**[Confirmed, from pact's own runs]** An agent retrying a refused lease every
15 seconds, 33 times, against a median 355 seconds of remaining hold
(`Event::holder` doc comment) is maximally active. `src/activity.rs` says it
directly: "A spinning agent is alive AND stuck."

**[Research-backed]** Li et al. measure the same thing in tokens: in failed
runs that raised a warning, the majority of tokens were spent *after* the first
warning.

So the model refuses three things outright:

- **No composite score.** recount already ships with none; that stays.
- **No per-agent leaderboard** on calls, tokens, commits, messages or apparent
  utilization.
- **No utilization target.** "Observed agent-time" is first-row to last-row
  (`recount/docs/friction.md`); high values mean long spans, not work.

## 10. Communication effectiveness

A message sent is not a message that helped. Chu and Shen's three requirements
give the right decomposition, and each has a different measurability.

| Dimension | Question | Deterministic proxy | Needs semantics |
|---|---|---|---|
| **Sufficiency** | Did the message contain what was needed? | Structured-handoff fields present and non-empty; names a path, a commit or a command | Whether the content was actually enough |
| **Selection** | Did the sender include the relevant part and little else? | Body length; whether it is a status ping (`status-ping` detector); whether it was addressed to a file (`--to-owner-of`) or to a name | Whether the omitted part mattered |
| **Utilization** | Did the recipient use it? | See below | Whether a change was *because* of it |

### Utilization proxies, strongest first

All are computed by recount from recorded rows. Each is an `informed_by` edge
with a confidence.

| Signal after a recorded read | Confidence | Requires |
|---|---|---|
| Recipient replies in the thread (`in_reply_to`) | CONFIRMED that it arrived and was engaged with | exists |
| Recipient acquires or releases a lease on a path in the message's `about` within a window | STRONG | `read` row |
| Recipient commits under a path in `about` | STRONG | `read` row, trailer |
| A blocked recipient (open `refused` with no `waited`) resumes | STRONG | `read`, `waited` |
| The dependent bead of a handoff starts after its thread was read | STRONG (handoff acceptance) | `read` with thread |
| Recipient's transcript shows a tool call on a path or symbol named in the body | POSSIBLE | keyed transcript |
| Recipient re-reads files the message summarized | POSSIBLE that it was **not** used | keyed transcript |
| Read, and nothing in the window | POSSIBLE not acted on | `read` |
| Never read, recipient later active | CONFIRMED not delivered to attention | `read`, `left` |
| Sent after `left` | CONFIRMED dead letter | `left` |

**Correlation, not causation.** A lease acquired after a read may have been
acquired anyway. The metric is therefore reported as "followed by", with the
base rate beside it: how often the same recipient made the same kind of state
change in an equal window with no message. Only the difference is interesting.

### What stays optional

**[Proposed]** No LLM scoring in either binary. `docs/explanation/studies/system-one-triage.md`
already measured the one place a model verdict helps — ranking authored mail by
what it needs from its reader — and concluded it should be composed from
outside. The same rule applies here: `recount friction --json` emits the
messages and their proxies; a separate tool may score sufficiency; its output
is a column a human can join, not an input pact or recount depends on.

## 11. Failure attribution and provenance

### Four different questions

| Question | Answerable from |
|---|---|
| Where did the failure become **visible**? | A recorded row or transcript line: a `reverted` merge, a failed tool result, a `refused` |
| Where was the problem **introduced**? | A ranked set of earlier nodes reachable backwards through recorded edges |
| What **depended** on it? | Forward reachability over `depends_on`, `held_during`, `informed_by`, and shared paths |
| Would fixing the origin have **prevented** the rework? | Not from one run. A counterfactual; only an experiment or a replay answers it |

The fourth row is why recount's output is an explanation with a confidence and
never a verdict. The literature agrees on how hard this is: the best step-level
attribution on Who&When is 14.2% in the original paper and 46.0% for FALAT on
its easier subset.

### Dependency-guided search, deterministic first

**[Proposed]** FALAT's shape, without its LLM in the default path:

1. **Anchor** on a recorded failure node.
2. **Collect candidates**: every node that precedes it and is connected by a
   recorded edge, within the same task, its dependencies, and the tasks whose
   handoffs it read.
3. **Prune** with typed edges: a candidate separated from the failure by a
   `correction` on the same path is less likely the origin; a `no_influence`
   step (a read of an unrelated file) is dropped.
4. **Rank** by evidence strength: a changed interface another task depends on
   (a watched path whose diff was delivered) ranks above a temporal neighbour.
5. **Report the top three** with the edges that connect each to the failure,
   and the forward set each would invalidate.

Step 3's dependency typing at the tool-call level is where a model would help,
and where it stays optional: the deterministic version types only what the
record types.

### Provenance model

Mapped onto PROV-DM so nothing has to be invented: an **entity** is a file
version, a message or a plan; an **activity** is an attempt, a tool call, a
merge or a verification; an **agent** is an agent.

```mermaid
flowchart LR
    TI["Task input<br/>plan entry, inherited handoffs"] --> AT[Attempt]
    MSG[Messages read] --> AT
    AT --> TC[Tool calls]
    TC --> TO[Tool outputs]
    TO --> FC["File changes<br/>commits under holds"]
    AT --> HO[Handoff written]
    FC --> VR["Verification<br/>verified / merged verdict"]
    VR --> OUT[Task outcome]
    HO --> NEXT[Dependent attempt]
    FC --> NEXT
```

Decisions are the one link in the brief with no recordable counterpart: nothing
on disk says what an agent decided, only what it then did. **[Confirmed]** The
transcript carries `thinking` blocks as text; recount renders them for a human
and builds nothing on them. That is the right limit.

### Minimum pact additions for this to be feasible

1. `id` — an edge needs two ends.
2. `attempt` — otherwise a retry's failure is attributed to the first try.
3. `read` with the thread key — otherwise "informed by" has no recorded start.
4. `cause` on the row kinds where the writer knows it.

Everything else in §8 improves precision; these four make the analysis
possible at all. Failures before a merge — a test an agent ran and saw fail —
are anchored on transcript tool results, not on a pact row.

## 12. Runtime versus offline responsibilities

| pact, at runtime | recount, offline |
|---|---|
| Arbitrate claims deterministically | Reconstruct history |
| Append events; stamp identity | Build the execution graph |
| Answer "what can start" and "what should start next" | Analyse friction and progress |
| Record policy thresholds as context rows | Form causal hypotheses |
| Report obvious stagnation when asked | Aggregate metrics across runs |
| Refuse to act destructively on a signal | Recommend, with evidence |
| | Compare runs and evaluate experiments |

### Is a small online component justified? Yes, and it mostly exists.

**[Confirmed]** pact already has three online signals, all computed on demand
with no background process: `Liveness` in `src/activity.rs`, `SUSPECT` in
`lease ls`, and `pact doctor`'s fleet-liveness check, which separates a quiet
holder that is committing from one that is not (`docs/how-to/fleet-patterns.md`,
"Is the fleet still moving?").

**[Proposed]** Extend that, within these bounds:

| Bound | Meaning here |
|---|---|
| Minimal overhead | Computed inside a command the caller already ran; no new subprocess on the lease hot path |
| No external service | Files under `.pact/` and `git` only |
| No database | Same |
| Explainable | Each signal prints the rows it rests on |
| No destructive action | A signal changes text on stdout and an exit code. It never releases, steals, sweeps or stops |
| Explicit thresholds | A flag or a `policy.*` context row, never a compiled-in guess that cannot be dated |

Three signals qualify:

| Signal | Rule | Where it surfaces |
|---|---|---|
| Stalled attempt | Holder quiet past half its TTL **and** no commit under any held path since acquire | `pact doctor`, `pact plan next` (exists in doctor; extend to name the bead) |
| Retry storm in progress | Three or more refusals by one agent on one path with no `--wait` | The refusal message itself, which already carries the remaining hold; lead with the exact `--wait` command |
| Finished but unmerged | A bead closed in the tracker or released, no `merged` row, for longer than `policy.merge-lag-max` | `pact plan ready` already lists it; add the age threshold |

What does **not** belong online: repeated tool calls, re-reads after
compaction, low information gain. pact cannot see a transcript and must not
(`src/harness.rs`: "pact does not go and get it"). An orchestrator that wants
those mid-run can call `recount friction --since 30m` itself; recount is fast
enough and that keeps the boundary where it is.

## 13. Adaptive scheduling model

### The frame

**[Confirmed]** pact does not schedule. `src/plan.rs`: "This lints a plan; it
does not make one." `plan ready` is read-only and answers from the snapshot and
the ledger. The orchestrator — a model or a human — dispatches.

**[Proposed]** Keep that. A policy in pact is one of two things:

- a **ranking** printed by a read-only command (`pact plan next`), or
- a **threshold** recorded with `pact context set policy.<name> <value>`, read
  by `plan next`, `doctor` and `audit`, and visible in the ledger to every
  later analysis.

No policy acts. That is what keeps them explainable, and it is what keeps a
wrong recommendation from doing damage.

### Why concurrency is a policy and not a goal

**[Research-backed]** Kim et al.: negative returns from extra agents where a
single agent already exceeds 45% accuracy; all multi-agent variants degrade on
sequential planning (−39% to −70%); the SWE-bench Verified rows are slightly
worse for every multi-agent variant (the last from a model-extracted portion of
the paper, not read verbatim). Geng and Neubig: gains on two coding benchmarks
with 2 and 4 engineers, at higher cost and without a substantial wall-clock
reduction, because integration is sequential and test-gated.

**[Confirmed in pact's data]** The merge mutex is held for the length of a test
run — 25–64 s, median about 37 s (`src/merge.rs`). Integration is serial by
construction, so past some width the fleet's throughput is bounded by
`verify_secs`, not by agent count. On 2026-12-08, 22 beads waited ten minutes
or more between becoming ready and being dispatched (`docs/how-to/fleet-patterns.md`):
the bottleneck was the orchestrator's attention, not a shortage of agents.

**[Untested]** Where the optimum sits for a given repository. Experiment A
measures it.

### Policies

Each is deterministic. Each names its measure of success before it is tried.

| # | Policy | Inputs | Rule | Expected benefit | Risk | Needs | Measured by |
|---|---|---|---|---|---|---|---|
| P1 | Dependency-ready dispatch | Plan edges, `merged` rows | Offer a bead only when every dependency has a landed `merged` row | No work on missing inputs | A plan missing an edge hides a real dependency | Exists (`plan::ready`) | `started-before-dependency` count |
| P2 | Critical-path first | P1 set, edges | Rank ready beads by longest remaining dependent chain | Shorter run wall-clock | Starves short independent beads; mitigated by aging | `plan next` | Critical-path duration; dispatch delay on path beads |
| P3 | Oldest-ready aging | `ready_since` | Among equal rank, oldest first; anything ready beyond `policy.dispatch-max` is flagged | Bounded dispatch delay | None material | Exists as sort order | `dispatch-delay` p50/p90 |
| P4 | Concurrency cap | `policy.concurrency-cap`, live leases | `plan next` lists at most `cap − active attempts` | Less merge-queue and contention | Too low wastes wall-clock | `dispatched` (to count attempts) | Verified tasks per hour vs cap |
| P5 | File-overlap separation | The manifest passed to `plan next --manifest`, live holds | Do not offer a bead whose declared files intersect a live hold | Fewer refusals | Declared files are often wrong | Exists at lint time; at dispatch time only when a manifest is passed. The snapshot keeps no files | `lease-wait` count and seconds |
| P6 | Merge batching bound | Unmerged list, ages | Flag when oldest unmerged exceeds `policy.merge-lag-max` or the batch exceeds N | Dependents unblocked sooner | More merges means more verify runs | Exists (`Unmerged`) | `merge-lag` p50/p90 |
| P7 | Stalled-attempt flag | Liveness, commits under held paths | §12 rule | Faster recovery | A deep single-file change looks stalled; the commit test exists for that | Exists in doctor | Time from stall to reclaim |
| P8 | Retry budget | `attempt` per bead | Flag a bead at `attempt > policy.retry-max`; suggest splitting it, not re-dispatching | Stops burning attempts on a mis-scoped task | Hides a transient failure | `attempt` | Attempts per verified task |
| P9 | Capability-aware assignment | Bead class label, per-class history of first-pass verification by declared model | Suggest the cheapest model whose first-pass rate on that class is within a margin of the best | Lower cost at equal quality | Small samples; confounded by task difficulty | Class labels in the plan; `verified`; several runs | Tokens per verified task; first-pass rate |
| P10 | Cost-aware cap | Tokens per verified task trend, cap | Lower the cap when marginal verified tasks per token fall below a threshold | Cost control | Needs recount in the loop; slow | Token accounting | Verified tasks per token |

P1, P3, P5 at lint time, P6 and P7 **exist** in some form. P2, P4 and P8 are
small. P9 and P10 are last, and both stay *suggestions with their evidence
printed*, because Amayuelas et al.'s capability result is from a cooking game
and nothing here has measured it on code.

**Dynamic reassignment** is deliberately not a policy. The only safe form
already exists: `pact lease sweep --suspect` and `--holder`, which reclaim on
pact's evidence and record a `reclaimed` row. Reassigning live work would mean
overriding a claim a working agent stands behind — the thing advisory leases
exist to avoid.

## 14. Experimental program and the learning loop

### The loop

```mermaid
flowchart LR
    A["1. pact executes,<br/>emits events"] --> B["2. recount reconstructs<br/>the execution graph"]
    B --> C["3. recount finds friction<br/>and candidate causes"]
    C --> D["4. recommendation with<br/>evidence + validation level"]
    D --> E{"5. human / orchestrator<br/>decides"}
    E -- "trial" --> F["pact context set<br/>experiment=..., policy.x=..."]
    E -- "reject" --> G[recorded as a note]
    F --> A
    B --> H["6. recount compares runs<br/>by policy"]
    H --> D
```

### The validation ladder

| Level | Name | Requires | May be used for |
|---|---|---|---|
| L0 | Observation | A recorded row or measured interval | A finding |
| L1 | Correlation | The same pattern in ≥ 3 runs, with its base rate | A note in the report |
| L2 | Hypothesis | A named mechanism and a predicted change in a named metric | A proposed trial |
| L3 | In-run attribution | Dependency-connected evidence for the mechanism in specific cases | Prioritizing which trial to run |
| L4 | Validated improvement | A comparison across runs with the metric named in advance, ≥ 5 runs per arm or a paired design, and no guardrail metric worse | A default, or a line in the protocol block |

Rules:

- **recount states the level of every recommendation.** It never states L4;
  only a comparison it was asked to run can.
- **Nothing below L4 becomes a default.** An L2 may be trialled, and the trial
  is itself recorded (`pact context set experiment <name>` and the `policy.*`
  rows), so the run is self-describing.
- **Guardrails are fixed**: verified tasks landed, first-pass verification
  rate, tokens per verified task. A policy that improves its target and
  worsens a guardrail is not validated.
- **recount never writes into `.pact/`.**

This formalizes what pact already does by hand. The TTL default was set from
`pact audit` over 147 events (`src/activity.rs`); the protocol block's
messaging rule was tuned twice against field runs (`docs/explanation/studies/dogfooding.md`).
`pact audit --export` and `--compare` exist for exactly this.

### Experiments

A shared method first. **Workload**: a fixed set of tasks on a fixed commit of
a real repository, with a verification command per task, replayed per arm.
`scripts/fleet-sim.sh` and the field-run repositories are the starting point.
**Unit**: one run. **Repetition**: at least five runs per arm — agent runs are
high-variance and no paper above reports a variance we can borrow. **Recorded**:
`pact context set experiment <id>`, `arm <name>`, plus every policy row.
**Blinding**: none possible; state it.

#### A — Agent scaling

| | |
|---|---|
| Hypothesis | Verified tasks per hour rises then flattens or falls with concurrency; the knee is where merge-queue time and lease waits exceed the time parallelism saves |
| Control | Concurrency 1 |
| Experimental | 2, 4, 8, 12 |
| Independent | `policy.concurrency-cap` |
| Dependent | Run wall-clock, verified tasks, re-touch rate, coordination overhead ratio, tokens per verified task |
| Instrumentation | `policy.concurrency-cap` and `experiment`/`arm` context rows; recount reading `merged` and the policy in force; token accounting. Realised concurrency is read from holds, not from `dispatched` (D20) |
| Success | A curve with intervals; a knee located to within one step. Success is the measurement, not a particular shape |
| Confounders | Task coupling (run on two plans: wide-independent and deeply coupled); orchestrator latency; rate limits; model mix |
| Limitation without `dispatched` | The cap bounds attempts that have acquired. A worker spawned but not yet holding is uncounted, so the realised concurrency can briefly exceed the cap. Report realised concurrency from holds beside the cap set, per arm; a run whose realised value exceeds its cap is evidence for D20's 3B |

**Run, 2026-12-11:** five runs per cap at 1, 2, 4 and 8 on one coupled plan;
the knee sits at 4. Cap 12 and the wide-independent plan were not run.
Results and limits: [experiment-a.md](adaptive-agent-fleet-engineering/experiment-a.md).

#### B — Dependency-aware scheduling

| | |
|---|---|
| Hypothesis | P1+P2 shortens critical-path duration and removes `started-before-dependency`, against hand-drawn waves |
| Control | Waves assigned by phase of work, dispatched in listed order |
| Experimental | Waves by longest path (`docs/reference/plan.md`), next spawn chosen from `pact plan next` |
| Independent | Dispatch policy |
| Dependent | Critical-path duration, `ready_to_first_observed_activity` (dispatch delay is not measurable without `dispatched`), rework attributed to missing inputs |
| Instrumentation | `plan next`; the orchestrator records which candidate it took. The `dispatched` row is not required (D20): both arms carry the same spawn-to-first-act lag, so it inflates the delay in each without favouring either |
| Success | Critical path shorter with non-overlapping intervals, verified tasks not lower |
| Confounders | Plan quality; a hidden dependency the plan omits hurts both arms differently |

**Run, 2026-12-11:** five runs per arm on a plan with a dominant chain;
`plan next` was 18% shorter, with non-overlapping ranges. An earlier pilot on a
plan without one was inconclusive. Results and limits:
[experiment-b.md](adaptive-agent-fleet-engineering/experiment-b.md).

#### C — Progress detection

| | |
|---|---|
| Hypothesis | A stall signal computed from records flags attempts that will fail to land, earlier than their TTL expiry, with usable precision |
| Control | Today's outcome: discovery at expiry or by a human |
| Experimental | The signal, evaluated offline on recorded runs — **retrospective first, no intervention** |
| Independent | Signal definition and threshold |
| Dependent | Precision, recall, lead time before expiry; fraction of tokens spent after the first signal (Li et al.'s metric) |
| Instrumentation | Keyed transcripts (`PACT_HARNESS_SUBAGENT`), `attempt`, `verified` |
| Success | Precision high enough that acting on it would not interrupt mostly-healthy work; pact's own data gives the bar — a bare quiet-holder alarm accuses 23% of ordinary holds |
| Confounders | Labels: "would have failed" is only known for attempts that were allowed to finish |

#### D — Structured handoffs

| | |
|---|---|
| Hypothesis | Handoffs with state, evidence, remaining work and acceptance criteria reduce rediscovery by the inheritor |
| Control | `--findings` free text |
| Experimental | The four structured fields |
| Independent | Handoff form (set in the spawn prompt) |
| Dependent | Inheritor's reads of files the predecessor read (rediscovery), time to first commit, first-pass verification of the dependent |
| Instrumentation | `read` with thread, keyed transcripts, structured fields |
| Success | Lower rediscovery with first-pass rate not lower; also report compliance — how often the fields were actually filled |
| Confounders | A longer prompt changes behaviour by itself; add an arm with equally long but unstructured guidance |

The protocol for running it, and the pilots so far: [experiment-d.md](adaptive-agent-fleet-engineering/experiment-d.md).

#### E — Communication effectiveness

| | |
|---|---|
| Hypothesis | The utilization proxies of §10 separate messages that changed the recipient's course from those that did not |
| Control | Base rate: the same recipient's state changes in equal windows with no message |
| Experimental | Windows after a recorded read |
| Independent | Message kind (mail, watch notice, handoff), addressing (`--to` vs `--to-owner-of`) |
| Dependent | Follow-up rate minus base rate; agreement with a human-labelled sample of 50 messages |
| Instrumentation | `read`, `left`, `waited` |
| Success | Proxy agrees with human labels well above chance; report the confusion matrix |
| Confounders | Messages are sent *because* something is about to change |

#### F — Failure attribution

| | |
|---|---|
| Hypothesis | Dependency-guided ranking places the true origin in its top three more often than a temporal-proximity baseline |
| Control | Baseline: the most recent change before the failure |
| Experimental | §11's search |
| Independent | Attribution method |
| Dependent | Top-1 and top-3 accuracy; precision of the forward "invalidated" set |
| Instrumentation | **Seeded faults**: a known defect introduced in a known attempt (a wrong interface, a failing test left in). `scripts/chaos.sh` is the precedent for injection |
| Success | Top-3 above baseline with non-overlapping intervals. Published step-level accuracy is 14–46%; expect modest numbers and report them |
| Confounders | Seeded faults are cleaner than organic ones; validate on a hand-labelled sample of real failures |

No improvement is claimed anywhere in this document. Each of these is a
measurement to be taken.

## 15. Implementation roadmap

Detail — every change, test, dependency, risk and definition of done — is in
[implementation-roadmap.md](adaptive-agent-fleet-engineering/implementation-roadmap.md).

```mermaid
flowchart LR
    P0["Phase 0<br/>Baseline + evidence integrity<br/>recount reads 0.18 rows;<br/>semantics fixed; no pact code"] --> P1["Phase 1<br/>Execution intelligence<br/>graph, tokens, progress,<br/>rework, compare"]
    P0 --> P2["Phase 2<br/>Coordination instrumentation<br/>id, run, attempt;<br/>4 rows, cause"]
    P1 --> P3["Phase 3<br/>Explainable advisory scheduling<br/>plan next, policy.* rows"]
    P2 --> P3
    P3 --> P4["Phase 4<br/>Validated learning loop<br/>experiments, validation ladder"]
    P1 --> P4
```

### Priorities

| Rank | Change | Repo | Phase | Effort | Why |
|---|---|---|---|---|---|
| 1 | Read **and use** `merged` rows and verdicts, `reclaimed`, plan `additions`, `context` values, the tracker's closes | recount | 0 | S–M | Data already on disk; no pact change; removes three known wrong readings |
| 2 | Characterize transcript usage fields | recount | 0 | S | One message is several lines with the same usage; a naive sum over-counts |
| 3 | Token accounting; `recount friction --compare` | recount | 1 | M | Unlocks cost metrics and every experiment |
| 4 | `id`, `run`, `attempt` on every event | pact | 2 | S | Prerequisite for every recorded edge and for comparing runs reliably |
| 5 | `read`, `left`, `waited` by-product rows; `expired_at`; merge provenance | pact | 2 | M | Inferences become measurements at zero cost to agents |
| 6 | `pact plan next` with P2–P5 and `policy.*` rows (3A); `dispatched` only on evidence (D20) | pact | 3 | M | First advisory policies; makes Experiments A and B runnable under the revised protocol |
| 7 | Execution graph as an explicit internal model; `recount graph` | recount | 1 | L | Do when the second analysis needs it |
| 8 | Git as optional evidence: re-touch and overlap | recount | 1 | M | Rework candidates; never required |
| 9 | Structured handoff fields | pact | 2 | S | Gated on Experiment D |
| 10 | Dependency-guided attribution | recount | 4 | L | Gated on Experiment F's seeded-fault harness |
| 11 | Neutral ledger adapter | recount | 4 | M | Gated on a second runtime actually existing |

## 16. Architectural decisions and trade-offs

Recorded in full in
[architecture-decisions.md](adaptive-agent-fleet-engineering/architecture-decisions.md).

| # | Question | Decision | The cost accepted |
|---|---|---|---|
| 1 | Should pact stay a coordination runtime? | **Yes.** Its analytics stay limited to checks on its own invariants (`pact audit`) | Two tools to install; some overlap (`retry-storm` exists in both) |
| 2 | Should recount stay offline and local-first? | **Yes.** An orchestrator may call it mid-run; it never runs by itself | No live dashboard from recount |
| 3 | Should JSONL stay the source of truth? | **Yes** | A 5000-line cap means long runs must checkpoint; no query language |
| 4 | Should the graph be derived? | **Yes**, per query, in memory | Recomputed every time; fine at this size |
| 5 | Deterministic before adaptive? | **Yes**, and advisory before either | Slower to "smart"; each step is auditable |
| 6 | Should semantic analysis stay optional? | **Yes**, and outside both binaries | Sufficiency and decision quality stay unmeasured by default |
| 7 | How to support other agents? | By **declaration** in pact (`PACT_HARNESS`, `PACT_MODEL`, `PACT_HARNESS_SESSION`, `PACT_RUN`), and a **documented neutral ledger format** recount can read | Tool-level detectors stay Claude Code only until another transcript format is characterized as carefully as `recount/docs/format-notes.md` |
| 8 | How do schemas evolve? | Additive optional fields, new `kind` strings, absence as a value, no version integer, no backfill | Readers handle every era forever |
| 9 | How to bound instrumentation overhead? | By-products of existing commands; environment reads only; no subprocess on append; the bench budget as a gate | Some facts stay unrecorded |
| 10 | How to stop metrics becoming incentives? | Agents never see their own metrics; no per-agent ranking; outcome metrics are the objective; guardrails on every trial | Less "gamified" feedback; slower loops |

On decision 10: the risk is concrete. The protocol block is the one channel
through which fleet behaviour is steered, and a line like "keep your tool
failure rate low" would be optimized literally. **[Proposed]** Rule: the
protocol block may carry *instructions validated at L4*, never a metric or a
target.

### Anti-patterns

| Anti-pattern | Why it is one, here |
|---|---|
| A distributed telemetry platform | pact's own OTLP export is off by default and carries no paths or agent names as dimensions, for cardinality reasons it measured. The ledger is the record |
| A database without a demonstrated need | Both tools refuse one in writing. The demonstrated need would be a query over 2 s on a real corpus |
| Token usage as a proxy for productivity | Li et al.: most tokens in failing runs come after the first warning sign |
| Maximizing concurrency | Kim et al., Geng and Neubig, and the merge mutex |
| An LLM for every scheduling decision | Unexplainable, unrepeatable, and it makes the scheduler a participant whose own failures need attributing |
| An opaque productivity score | recount ships with none, on purpose |
| Coupling recount to pact's internals | recount reads pact's files by name and never links its code (`recount/docs/friction.md`: "read by name rather than through a shared crate") |
| Applying unvalidated recommendations | The ladder exists to prevent it |
| Voluntary heartbeats and progress reports | One renewal in 153 events |
| Writing inferred causes back into the ledger | Turns a hypothesis into evidence for the next analysis |
| A config file for policies | pact has none by design; a `context` row is dated, chained and committed |

## 17. Risks and open questions

### Risks

| Risk | Likelihood | Mitigation |
|---|---|---|
| New rows are skipped like every other ceremony | High for the one explicit row (`dispatched`) | Three of four are by-products; measure compliance in `pact audit` like handoff coverage |
| Event ids collide or cost too much | Low | Hash of data already serialized; benchmark gate |
| `PACT_RUN` / `PACT_ATTEMPT` are not declared | High at first | Same curve as `PACT_MODEL`; `audit` counts the undeclared; recount falls back to the gap split |
| The 5000-line cap truncates a long run | Real today | Checkpoint per wave (already the pattern); **[Open]** whether the cap should be per run |
| Per-agent figures rest on a weak join | Confirmed (`recount/docs/limitations.md`) | Report per task; state attribution on every finding |
| Experiments are too expensive to repeat five times | Medium | Start with C, E, F, which are retrospective on recorded runs |
| A metric leaks into a prompt and gets gamed | Medium | The rule under decision 10 |
| The harness transcript format drifts | Certain | recount's tolerance contract; `format-notes.md` dates every observation |

### Decided in the 2026-12-10 revision

| Question | Decision | Record |
|---|---|---|
| Does `pact handoff` write a `closed` row? | **No.** No `closed` row exists. The tracker's export is the close | D15 |
| Is `pact plan next` a planner? | **No.** Read-only, deterministic ranking of beads already ready | D16 |
| Does `pact verify` belong in pact? | **No.** The `merged` row is the verification record | D17 |
| What generates `id`? | A content-derived 64-bit hash, stored at append | D12 |
| May recount read git history? | **Yes**, as optional evidence, from Phase 1 | D18 |
| Does the plan snapshot keep `files`? | **No** | D19 |
| Is `run` stamped or declared once? | Stamped on every row from `PACT_RUN`; the silence gap remains the fallback | D12 |

Records are in
[architecture-decisions.md](adaptive-agent-fleet-engineering/architecture-decisions.md).

### Questions settled as to timing

None of these blocks Phase 0.

| Question | Position | When |
|---|---|---|
| Is `pact plan next` a planner? | Read-only, deterministic, advisory; its JSON says `"advisory": true` | Phase 3 |
| Is the tracker's export reliable? | Its absence is the normal case. recount reports closure coverage and how to enable the export before a run | Phase 0, task R6 |
| What do usage and duration fields mean? | Characterized from transcripts, cross-checked against OpenTelemetry where one session can be captured by hand. OpenTelemetry is a second witness, not the truth | Phase 0, task R8; gates Phase 1 token accounting |
| Should the ledger cap be per run? | Not yet. The global cap stays; recount reports the policy and never claims a trim it cannot show | Revisit after run identity exists |
| Should annotations address rows by `id`? | Write `covers_ids` beside `covers_lines`; readers prefer ids; no backfill | Phase 2 |
| Who owns the experiment workload? | A separate repository. recount analyses; a person records the policy decision | Phase 4 |
| Neutral ledger format now? | No. Requirements are noted; the format waits for a second runtime | Deferred |

### Questions still open

1. **Is `pact plan dispatch` acceptable**, given "pact lints a plan, it does
   not make one"? It records a decision the orchestrator made; it makes none.
   Needed before Phase 2.
2. **Can an authentic 0.17 ledger be committed as a fixture?** Several exist
   in other repositories; committing one publishes their agent names and
   paths.
3. **The exact serialized form of a row** that the event id hashes must be
   pinned by a test before Phase 2 (D12).

## 18. References

Verified on 2026-12-10 (URL resolved, title matched). Details of what was read
verbatim are in
[research-review.md](adaptive-agent-fleet-engineering/research-review.md).

1. Li, Yan, Wu, Liang, Yuan, Liu, Yang. *Early Diagnosis of Wasted Computation in Multi-Agent LLM Systems via Failure-Aware Observability.* 2026. <https://arxiv.org/abs/2606.01365>
2. Geng, Neubig. *Effective Strategies for Asynchronous Software Engineering Agents.* 2026. <https://arxiv.org/abs/2603.21489>
3. Rafi, Ahasanuzzaman, Kim, Wang, Chen. *FALAT: Tracing Failures in LLM Agent Trajectories via Dependency-Guided Search.* 2026. <https://arxiv.org/abs/2606.00765>
4. Mao, Keung, Zhang, Liu, Wang, Li. *Towards Engineering Multi-Agent LLMs: A Protocol-Driven Approach.* 2025. <https://arxiv.org/abs/2510.12120>
5. Chu, Shen. *What Must LLM Agents Communicate? From Information Loss to Communication Failures.* 2026. <https://arxiv.org/abs/2611.33318>
6. Amayuelas, Yang, Agashe, Nagarajan, Antoniades, Wang, Wang. *Self-Resource Allocation in Multi-Agent LLM Systems.* 2025. <https://arxiv.org/abs/2504.02051>
7. Wang, Zhang, Wu, Cai, Liu, Sun, Zheng, Dong, Qiu, Yin, Zhu. *From Agent Traces to Trust: A Survey of Evidence Tracing and Execution Provenance in LLM Agents.* 2026. <https://arxiv.org/abs/2606.04990>
8. Wang, Wang, Chen, Xie, Chen, Mu, Liu, Wang. *A Survey for LLM Agent Trajectory Analysis: From Failure Attribution to Enhancement.* 2026. <https://arxiv.org/abs/2612.05702>
9. Kim et al. *Towards a Science of Scaling Agent Systems.* 2025. <https://arxiv.org/abs/2512.08296>
10. Cemri et al. *Why Do Multi-Agent LLM Systems Fail?* 2025. <https://arxiv.org/abs/2503.13657>
11. Zhang et al. *Which Agent Causes Task Failures and When? On Automated Failure Attribution of LLM Multi-Agent Systems.* 2025. <https://arxiv.org/abs/2505.00212>
12. Jimenez et al. *SWE-bench: Can Language Models Resolve Real-World GitHub Issues?* ICLR 2024. <https://arxiv.org/abs/2310.06770>
13. Sigelman et al. *Dapper, a Large-Scale Distributed Systems Tracing Infrastructure.* Google, 2010. <https://research.google/pubs/dapper-a-large-scale-distributed-systems-tracing-infrastructure/>
14. Moreau, Missier (eds.). *PROV-DM: The PROV Data Model.* W3C Recommendation, 2013. <https://www.w3.org/TR/prov-dm/>
15. *IEEE 1849-2023, eXtensible Event Stream (XES).* <https://www.xes-standard.org/>
16. Fowler. *Event Sourcing.* 2005. <https://martinfowler.com/eaaDev/EventSourcing.html>
17. Temporal. *Events and Event History.* <https://docs.temporal.io/workflow-execution/event>

Internal sources: `docs/explanation/architecture.md`, `docs/reference/audit.md`, `docs/reference/plan.md`,
`docs/how-to/fleet-patterns.md`, `docs/reference/telemetry.md`,
[field-runs.md](field-runs.md), [dogfooding.md](dogfooding.md),
[system-one-triage.md](system-one-triage.md), and in recount
`docs/spec.md`, `docs/explanation/architecture.md`, `docs/friction.md`,
`docs/limitations.md`, `docs/format-notes.md`.
