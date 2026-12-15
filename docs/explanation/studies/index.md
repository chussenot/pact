---
title: Studies
description: Every study behind pact's design in one table — the question each asked, its verdict, and whether the result was adopted, rejected or is still a proposal.
audience: everyone
---

# Studies

The studies are the evidence under the design. Each one asked a question, ran
something to answer it, and recorded what changed. They are records: later pages
add to them, and do not rewrite them.

A verdict here is the page's own. "Adopted" means the result is in pact today.
"On one workload" means exactly that: no study here claims more than it ran.

## What pact was built from

| Study | Question | Verdict |
|---|---|---|
| [Field runs](field-runs.md) | What do repositories built by fleets on pact show? | Evidence record. Its findings shaped leases, messaging, watch and audit. |
| [Dogfooding](dogfooding.md) | What did building pact with pact teach? | Adopted: the CLI changes, and a protocol block tuned twice, after spam and after silence. |
| [Experiments](experiments.md) | Do the primitives hold under contention and faults? | Adopted as harnesses: the soak, the fault injector, TLA+ and the property search. |

## Proposals and integrations

| Study | Question | Verdict |
|---|---|---|
| [System One triage](system-one-triage.md) | Can calibrated verdicts help agents triage mail? | Proposed, narrow: rank mail on the read side only, composed outside pact. The grading run is not done. |
| [worktrunk](worktrunk.md) | Can worktrunk be a fleet's worktree lifecycle layer? | Adopted as a composition, with no code in pact. Field run 2026-12-11. |
| [worktrunk baseline verdict](worktrunk-baseline-verdict.md) | Can `pact merge --verify`'s verdict serve a pre-merge hook? | Proposed: designed, not built. |
| [gitoxide](gitoxide-native-engine.md) | Should `gix` replace pact's Git subprocesses, and would native Git data help a fleet? | Migration rejected. Repository signals pursued with the `git` CLI instead. |
| [Collaborative messaging over DoltLite](collaborative-messaging-doltlite.md) | Should messages sync between machines? | Proposed: scope accepted, backend waits on a feasibility spike. Nothing implemented. |

## Adaptive agent fleet engineering

The [main study](adaptive-agent-fleet-engineering.md) asks how pact and recount
should evolve to measure a fleet and improve it. Its supporting pages:
[decisions](adaptive-agent-fleet-engineering/architecture-decisions.md),
[event model](adaptive-agent-fleet-engineering/event-model.md),
[metrics](adaptive-agent-fleet-engineering/metrics-catalog.md),
[roadmap](adaptive-agent-fleet-engineering/implementation-roadmap.md),
[first milestone](adaptive-agent-fleet-engineering/phase-0-implementation-spec.md) and
[research review](adaptive-agent-fleet-engineering/research-review.md).

Its controlled experiments, all on the pact-bench workloads:

| Experiment | Question | Verdict |
|---|---|---|
| [A](adaptive-agent-fleet-engineering/experiment-a.md) | Where does throughput stop scaling with the number of agents? | Measured: it stops rising at a cap of 4 on one coupled plan. No default changed. |
| [B pilot](adaptive-agent-fleet-engineering/experiment-b-pilot.md) | Does `pact plan next` beat oldest-ready-first? | Inconclusive; superseded by B. |
| [B](adaptive-agent-fleet-engineering/experiment-b.md) | The same, on a plan with a dominant chain | Supported, 18% sooner on one workload. **Adopted** into the protocol block ([policy record](adaptive-agent-fleet-engineering/policy-chain-first-dispatch.md)); a check on an unrelated fleet is still owed. |
| [D](adaptive-agent-fleet-engineering/experiment-d.md) | Do structured handoffs beat free text? | Not supported on this workload. Flags stay optional. |
| [E](adaptive-agent-fleet-engineering/experiment-e.md) | Does merging the mainline before commit shorten a run with conflicts? | Supported on one workload. **Adopted** into the protocol block. |
| [F](adaptive-agent-fleet-engineering/experiment-f.md) | Does naming the branch in the stale-copy warning help? | Not supported. Change reverted. |
