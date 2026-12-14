---
title: Research review — adaptive agent fleet engineering
description: Paper-by-paper notes for the fleet engineering study — problem, contribution, setup, findings, limitations, what transfers to pact and recount, and what was and was not verified when each source was read.
audience: contributors
---

# Research review

The reference for [the study](../adaptive-agent-fleet-engineering.md), section
4.

## How these were read

Each source was fetched on 2026-12-10: the abstract page and, where available,
the HTML full text. Long pages were returned in part verbatim and in part as a
model-extracted summary. This page keeps the two apart:

- **Read** — a number or statement seen in the verbatim text.
- **Extracted** — from the summarized part of the page. Treat as unconfirmed.
- **Not read** — the section was not reached.

Four labels separate kinds of claim: **Finding** (experimentally supported in
the paper), **Authors' hypothesis**, **Our interpretation**, **Needs
experiment** (a recommendation of this study that nothing has tested).

No paper below studies a fleet of coding agents in git worktrees coordinating
through advisory leases. Every "transfers" line is our interpretation.

## The eight requested papers

### 1. Early Diagnosis of Wasted Computation in Multi-Agent LLM Systems via Failure-Aware Observability

Li, Yan, Wu, Liang, Yuan, Liu, Yang. arXiv
[2606.01365](https://arxiv.org/abs/2606.01365), v2, June 2026. HTML read in
full.

- **Problem.** Final-answer evaluation does not show where a multi-agent
  system spends tokens and tool calls on runs that never produce a usable
  answer.
- **Contribution.** A trace-based framework for a three-agent system
  (orchestrator, search, execution) deriving online signals — loops, budget
  pressure, low information gain, tool instability — plus offline grounding
  metrics and selective LLM-as-judge checks, and a warning-triggered
  intervention pilot.
- **Setup.** The 165-task GAIA 2023 validation set (53/86/26 by level), caps of
  8 orchestrator steps, 8 tool calls, 30 s timeouts and a 25,000-token soft
  ceiling. Judge: gpt-4.1-mini on 10- and 30-trace samples. A 10-task Level-2
  pilot.
- **Findings (read).** 98 usable finals, 67 failed or no-final. Across 56
  warned failed runs, the mean share of tokens spent after the first warning
  is 0.581 (median 0.611). In the pilot the post-warning fraction went from
  0.638 to 0.304 with 8 of 10 usable finals. A triage label correlates with an
  unusable outcome at r = 0.550.
- **Limitations (authors).** One configuration, one benchmark snapshot; the
  small evaluations are descriptive; tokens and tool calls are proxies, not
  energy, latency or billing; the pilot is too small to estimate a tradeoff and
  is called "directional".
- **Authors' hypothesis.** Warnings are opportunities to intervene, not stop
  rules.
- **Transfers.** The *metric* — share of spend after the first warning sign —
  is directly computable by recount once token usage is read and a stall
  signal exists (X10 in the [metrics catalog](metrics-catalog.md)). The four
  signal families map onto detectors recount has (`blind-retry`,
  `repeated-read`, `tool-failures`) or could add.
- **Do not generalize.** A question-answering benchmark with hard step caps is
  not a multi-hour coding task. Whether early signals predict failure for
  coding agents is Experiment C. **Needs experiment.**

### 2. Effective Strategies for Asynchronous Software Engineering Agents

Geng, Neubig. arXiv [2603.21489](https://arxiv.org/abs/2603.21489), v2, July
2026. HTML partly read; limitations section extracted.

- **Problem.** Single agents are slow and inaccurate on long-horizon software
  tasks; asynchronous multi-agent work on one codebase hits concurrent-edit
  conflicts, dependency synchronization and merge problems.
- **Contribution.** CAID — centralized asynchronous isolated delegation. A
  manager builds a dependency graph and delegates; engineers work concurrently
  in isolated git worktrees and integrate through commit and merge, gated by
  tests.
- **Setup.** Commit0-Lite and PaperBench; Claude Sonnet 4.5, MiniMax 2.5, GLM
  4.7; 2 engineers on PaperBench and 4 on Commit0 per the table caption; built
  on the OpenHands agent SDK.
- **Findings (read).** Table 2, single agent vs CAID: PaperBench 57.2 → 63.3
  (Sonnet 4.5), 10.5 → 36.1 (MiniMax), 38.0 → 45.4 (GLM); Commit0-Lite 53.1 →
  59.1, 42.3 → 57.0, 42.9 → 46.5. Table 3: on Commit0-Lite, soft isolation
  56.1 against worktree isolation 59.1; on PaperBench soft isolation scores
  55.5, *below* the single agent's 57.2.
- **Limitations (extracted, not read verbatim).** CAID costs more than a
  single agent; wall-clock time is not substantially reduced because
  integration is sequential and test-gated; delegation relies on prompt
  heuristics.
- **Transfers.** This is the closest published system to pact's
  orchestrated-wave pattern (`docs/how-to/fleet-patterns.md`): a central planner, one
  worktree per agent, merge under a test gate (`pact merge --verify`). It is
  independent support for the *shape*, and its soft-isolation result supports
  worktrees over a shared checkout. Its wall-clock observation matches pact's
  own measurement that the merge mutex is held for the length of the test run.
- **Do not generalize.** Two to four engineers on benchmark repositories. It
  says nothing about 12–37 agents, which is where pact's field runs sit.

### 3. FALAT: Tracing Failures in LLM Agent Trajectories via Dependency-Guided Search

Rafi, Ahasanuzzaman, Kim, Wang, Chen. arXiv
[2606.00765](https://arxiv.org/abs/2606.00765), v1, May 2026. HTML partly read;
ablations and limitations extracted.

- **Problem.** Given a failed multi-agent trajectory, which agent and which
  step introduced the decisive error, when errors propagate.
- **Contribution.** Attribution as hierarchical, dependency-guided search: a
  task-conditioned prior and a three-level trajectory abstraction; typed
  dependencies (`follow_up`, `redundancy`, `no_influence`, `error_shift`,
  `correction`, `dead_end`) to prune; ranking with counterfactual verification
  of the top three; a local re-search in a ±2-step window.
- **Setup.** The Who&When benchmark, 184 failed executions from 127 systems;
  three backbone models.
- **Findings (read).** Step-level accuracy against the CHIEF baseline, on the
  algorithm-generated subset: 27.0 → 42.0, 30.0 → 38.0, 37.3 → 46.0; on the
  hand-crafted subset: 13.8 → 22.2, 10.3 → 29.1, 17.0 → 25.9. Agent-level
  accuracy 59.7–73.0.
- **Noted while reading.** The text's "+12.1 points (DeepSeek V3.2)" does not
  match its own table, where that model's gap is 18.8; 12.1 matches a
  different pair.
- **Limitations (extracted).** Dependence on LLM judgments; window-based
  processing may miss long-range dependencies; assumes few decisive steps.
- **Transfers.** The *structure*: anchor, collect candidates along
  dependencies, prune by edge type, rank, report a few. recount can do the
  first four deterministically over recorded edges. The dependency types are a
  ready vocabulary for step-level edges.
- **Do not generalize.** Best step-level accuracy is below 50%. Any tool built
  on this must present candidates, not conclusions. Whether dependency
  guidance beats temporal proximity on pact's records is Experiment F. **Needs
  experiment.**

### 4. Towards Engineering Multi-Agent LLMs: A Protocol-Driven Approach

Mao, Keung, Zhang, Liu, Wang, Li. arXiv
[2510.12120](https://arxiv.org/abs/2510.12120), v1, October 2025. HTML read in
full.

- **Problem.** Multi-agent systems for software engineering fail from
  under-specification, coordination misalignment and inappropriate
  verification.
- **Contribution.** SEMAP, a protocol layer on A2A infrastructure with three
  principles: explicit behavioural contracts (pre- and post-conditions),
  structured typed messages, and lifecycle-guided execution as a state machine
  with verification gates.
- **Setup.** HumanEval, ProgramDev, and two 100-function vulnerability sets;
  two models; a MetaGPT baseline with five agents for development and three
  for vulnerability detection; failures counted by a MAST-style LLM judge.
- **Findings (read).** Total judged failures, baseline → SEMAP: 256 → 92 and
  112 → 34 on HumanEval; 103 → 90 and 67 → 29 on ProgramDev; 78 → 56 and 48 →
  44, 38 → 20 and 55 → 46 on the vulnerability sets. Reductions range from
  8.3% to 69.6%.
- **Limitations.** No explicit section. Future work names larger scale, more
  baselines including single agents, ablations of the three principles, and
  overhead. No repeated runs or significance tests were seen.
- **Transfers.** Structured handoff fields (state, evidence, remaining,
  acceptance) are a small instance of "typed messages"; pact's plan gates are
  already "verification gates", measured rather than enforced.
- **Do not generalize.** Counts of LLM-judged failure categories are not task
  success; the three principles were not separated; the tasks are
  function-level. Experiment D tests the one piece adopted. **Needs
  experiment.**

### 5. What Must LLM Agents Communicate? From Information Loss to Communication Failures

Chu, Shen. arXiv [2611.33318](https://arxiv.org/abs/2611.33318), v1, November
2026. First part read verbatim; remainder extracted.

- **Problem.** When evidence is spread across agents, what must they
  communicate for an accurate joint answer, and when does interaction help.
- **Contribution.** A diagnostic framework separating **sufficiency**,
  **selection** and **utilization**, with information-theoretic benchmarks and
  controlled synthetic tasks.
- **Setup.** Small open models (Qwen 9B and 27B, a Gemma cross-check);
  two- and three-agent synthetic tasks; delivery budgets of 64, 256 and 1,024
  tokens.
- **Findings (read).** On a compatibility task, pooled probability reports get
  44 of 60 right where a fixed collection of facts given to a reader gets 60
  of 60. On a private-query lookup at 64 tokens, query-and-reply reaches
  100/100 where a fixed one-shot message reaches 74/100. One model omitted the
  query in 32 of 50 exchanges.
- **Limitations (read).** Controlled synthetic tasks leave generalization
  open; several comparisons are exploratory with wide intervals.
- **Authors' statement.** The communication-complexity argument "motivates a
  potential advantage of interaction, but does not guarantee" that models
  realize it.
- **Transfers.** The three-way decomposition is the frame of the study's
  section 10. The facts-over-conclusions result is our interpretation's
  support for handoffs that carry evidence rather than a summary judgment.
- **Do not generalize.** Synthetic tasks with exact posteriors are far from a
  handoff about a half-refactored module.

### 6. Self-Resource Allocation in Multi-Agent LLM Systems

Amayuelas, Yang, Agashe, Nagarajan, Antoniades, Wang, Wang. arXiv
[2504.02051](https://arxiv.org/abs/2504.02051), v2, April 2025. Body read;
appendices extracted.

- **Problem.** Can LLMs allocate tasks among agents, weighing cost, efficiency
  and performance — as a step-by-step orchestrator or as a planner.
- **Setup.** An assignment problem scored against the Hungarian algorithm; the
  CuisineWorld game with 1–6 agents; a planner with heterogeneous workers,
  with and without capability information.
- **Findings (read).** Completed orders for 1–6 agents: a strong orchestrator
  26, 49, 66, 85, 85, 98; a weaker one 20, 37, 33, 48, 34, 40; individual
  agents 14, 25, 22, 34, 33, 40. Mixing two worker models gave an efficiency
  of 4.04 against 2.79 for two of the same.
- **Limitations.** None stated; a controlled game.
- **Authors' hypotheses.** Planners waste fewer idle steps because agents have
  more independence; explicit capability cues help with weaker workers.
- **Transfers.** Scaling is not monotone even here (48 → 34 from four to five
  agents for one configuration). Plan-then-execute is what a wave plan is.
  Capability hints motivate policy P9.
- **Do not generalize.** A cooking game. P9 stays a suggestion that prints its
  evidence. **Needs experiment.**

### 7. From Agent Traces to Trust: A Survey of Evidence Tracing and Execution Provenance in LLM Agents

Wang, Zhang, Wu, Cai, Liu, Sun, Zheng, Dong, Qiu, Yin, Zhu. arXiv
[2606.04990](https://arxiv.org/abs/2606.04990), v6, October 2026. The title on
the page includes "A Survey of", which the commonly quoted short form drops.
First part read verbatim; remainder extracted.

- **Contribution.** Defines *execution provenance* as a typed graph of a run
  and *evidence tracing* as its projection onto support relations; a
  six-dimension taxonomy and nine provenance relations.
- **Scope (read).** 71 works: 51 peer-reviewed, 17 preprints, 3 standards.
- **Findings about the literature (read).** No benchmark in its catalog
  evaluates the complete provenance chain; little reporting of tamper-evident
  or attested traces.
- **Limitations (read).** A curated review, not systematic; screened by the
  authors with no independent second coder.
- **Transfers.** Vocabulary for the execution graph. pact's `chain_hash` is a
  modest, working instance of a tamper-evident trace, which the survey finds
  rare.
- **Do not generalize.** Its metrics are proposals, not measurements.

### 8. A Survey for LLM Agent Trajectory Analysis: From Failure Attribution to Enhancement

Wang, Wang, Chen, Xie, Chen, Mu, Liu, Wang. arXiv
[2612.05702](https://arxiv.org/abs/2612.05702), v1, December 2026; the abstract
page lists it as accepted by IEEE TSE. First part read verbatim; remainder
extracted.

- **Scope (read).** 55 papers; five dimensions — failure taxonomy, attribution,
  enhancement, monitoring and analysis tools, datasets and benchmarks.
- **Findings (read, abstract).** Step-level attribution accuracy "remains
  limited"; benchmark diversity is "still a bottleneck".
- **Findings (extracted).** Attribution is the most-studied dimension;
  attribution outputs are rarely consumed by enhancement methods.
- **Limitations (extracted).** Cross-study comparison is limited by differing
  datasets and protocols.
- **Transfers.** The stated gap — attribution that never feeds improvement —
  is exactly the loop the study's section 14 formalizes.

## Additional verified sources

### Towards a Science of Scaling Agent Systems

Kim et al. arXiv [2512.08296](https://arxiv.org/abs/2512.08296), v3, April
2026.

- **Setup (read).** 260 configurations, six benchmarks including SWE-bench
  Verified and Terminal-Bench, a single-agent baseline and four multi-agent
  architectures, three model families.
- **Findings (read).** Change against single-agent ranges from +80.8% on
  decomposable financial reasoning to −70.0% on sequential planning. Tasks
  where a single agent already exceeds 45% accuracy see negative returns from
  more agents. Trace-level error amplification is 17.2× for independent agents
  and 4.4× with centralized coordination. All multi-agent variants degrade on
  planning, by 39% to 70%. The model reaches a cross-validated R² of 0.373.
- **Findings (extracted).** Coordination overhead from 58% to 515% by
  architecture; all multi-agent variants slightly worse on SWE-bench Verified.
- **Limitations (extracted).** Prompts not optimized per model; some
  predictors lose significance under cluster-robust inference.
- **Transfers.** The evidence that concurrency is a parameter with an optimum.
  The centralized-verification result supports gates and `merge --verify`.
- **Do not generalize.** An R² of 0.37 is a tendency, not a law; the
  SWE-bench observation was not read verbatim.

### Why Do Multi-Agent LLM Systems Fail?

Cemri et al. arXiv [2503.13657](https://arxiv.org/abs/2503.13657), v3, October
2025.

- **Findings (read).** MAST: 14 failure modes in three categories — system
  design, inter-agent misalignment, task verification — from 1,642 annotated
  traces across seven frameworks; inter-annotator κ = 0.88 on the 150 traces
  used to build the taxonomy.
- **Transfers.** A cross-check for the study's section 5: its three categories
  correspond to planning (C), coordination and context (B, D), and outcome
  (F). Execution inefficiency inside one agent (A) and integration (E) are
  outside MAST's scope, which is consistent with it studying chat-style
  systems rather than worktree fleets.

### Which Agent Causes Task Failures and When?

Zhang et al. arXiv [2505.00212](https://arxiv.org/abs/2505.00212), v3, June
2025.

- **Findings (read).** The abstract reports the best method at 53.5%
  agent-level and 14.2% step-level accuracy, with some methods below random.
- **Transfers.** The baseline that makes confidence language mandatory in any
  attribution output.

### Engineering references

| Source | Used for |
|---|---|
| [Dapper](https://research.google/pubs/dapper-a-large-scale-distributed-systems-tracing-infrastructure/) (Sigelman et al., 2010) | Trace identity carried through a small number of common libraries, with low overhead as a design goal — the model for stamping ids in `stamp_context` and nowhere else |
| [PROV-DM](https://www.w3.org/TR/prov-dm/) (W3C Recommendation, 2013) | Entity / activity / agent as the provenance vocabulary |
| [IEEE 1849-2023 XES](https://www.xes-standard.org/) | The minimum an event log needs for process mining: a case, an activity, a timestamp. pact's `bead`, `kind`, `at` are those three |
| [Event Sourcing](https://martinfowler.com/eaaDev/EventSourcing.html) (Fowler, 2005) | A log of changes as the truth from which state is rebuilt |
| [Temporal: Events and Event History](https://docs.temporal.io/workflow-execution/event) | An append-only history with stated size limits — a precedent for a bounded log |
| [SWE-bench](https://arxiv.org/abs/2310.06770) (Jimenez et al., ICLR 2024) | The form of a verifiable coding task for the experiment workload |
| [MetaGPT](https://arxiv.org/abs/2308.00352) (Hong et al.) | The baseline framework in papers 4 and 10 |

### Sources consulted but not verified

These could not be fetched (access controls or a dead link) and are therefore
**not cited as evidence** anywhere in the study. They are listed so a reader
can follow the topics the brief named.

| Topic | Work | Status |
|---|---|---|
| Critical-path analysis | "Distributed Latency Profiling through Critical Path Tracing", ACM Queue | HTTP 403 |
| Critical-path analysis | CRISP, USENIX ATC 2023 | The URL tried returned 404 |
| Runtime verification | Leucker and Schallhart, "A brief account of runtime verification" | Publisher blocked the fetch |
| Process mining | van der Aalst et al., "Process Mining Manifesto" | Publisher login wall |
| Observability standards | OpenTelemetry GenAI semantic conventions | The page is a "moved" notice pointing to a separate repository; status and span names not read |

The study's use of these topics is limited to design vocabulary that does not
depend on any specific result from them: a critical path is the longest
dependency chain; runtime verification checks a trace against a stated
property, which is what a `pact audit --check` does offline.

## Research applicability at a glance

| Idea | Source | pact | recount | Confidence it transfers |
|---|---|---|---|---|
| Worktree isolation + test-gated merge | 2 | Already the recommended pattern | — | High: same mechanism, small scale |
| Concurrency has an optimum | 9, 2, 6 | `policy.concurrency-cap` | Measure the curve | High that it exists; unknown where |
| Spend after first warning | 1 | — | Metric X10 | Medium: different task type |
| Dependency-guided attribution | 3, 11 | `id`, `cause` | Ranked candidates | Medium: accuracy is low everywhere |
| Sufficiency / selection / utilization | 5 | Structured handoff | Utilization proxies | Medium as a frame; low as numbers |
| Typed messages, contracts, gates | 4 | Handoff fields; gates exist | — | Low until Experiment D |
| Capability-aware assignment | 6 | P9 | Per-class history | Low |
| Provenance graph vocabulary | 7 | — | Execution graph naming | High: it is naming |
| Attribution must feed enhancement | 8 | `policy.*` rows | Validation ladder | High: it is a design goal |
