---
title: Experiment D — structured versus free-text handoffs
description: The runnable protocol for the study's Experiment D — hypothesis, arms, workload, assignment, provenance capture, the recount fields each measure is read from — and the pilot evidence so far, which is not enough to change anything.
audience: contributors
---

# Experiment D — structured versus free-text handoffs

The study defines Experiment D in one table ([the study](../adaptive-agent-fleet-engineering.md),
§14, "D — Structured handoffs"). This page
is the protocol for running it and the record of what has been run. Status,
2026-12-11: **run once under control, on the pact-bench chain: not supported
on that workload** ([results](#first-controlled-run-2026-12-11-results)). Two
earlier uncontrolled pilots exist (below). Nothing so far changes the protocol
block.

`pact handoff`'s four structured flags stay **optional**. The experiment
measures whether they help; it is not a step towards making them mandatory
unless it validates at level L4 of the study's ladder.

## Hypothesis

A handoff that states what is done (`--state`), what was run and what it
showed (`--evidence`), what is left (`--remaining`) and how to check it
(`--accept`) lets its receiver start useful work sooner and land the dependent
bead at least as often on the first verification, compared with `--findings`
free text alone.

Named in advance, as L4 requires:

| Role | Measure | Read from (`recount friction --json`) |
|---|---|---|
| **Primary** | Receiving bead lands verified on its first merge | `plan.beads[to_bead]`: `outcome == "verified-merged"` and `merge_count == 1` |
| Secondary | Send → receiver's first observed activity | `plan.handoffs[].sent_to_first_activity_secs` |
| Secondary | The receiver read it, and how soon | `plan.handoffs[].read_at`, `sent_to_read_secs` |
| Secondary | Receiving bead's span and tokens | `plan.beads[].span_secs`; `agents[]` token figures for the receiver (needs transcripts) |
| Secondary | Re-work on the receiving bead | `merge_count > 1`; `remerge` findings; `git` re-touch candidates (a proxy, never proven re-work) |
| Compliance | Fields actually filled in the structured arm | `plan.handoffs[].fields` (0–4); `form` |
| Guardrails (fixed by the study) | Verified tasks landed; first-pass verification rate; tokens per verified task | `plan.outcomes`; the compare digest |

Not measurable from recorded rows today, so reported by hand or not at all:
**repeated questions** (messages from the receiver back to the sender or the
bead thread after the read — countable from `.pact/messages.jsonl`, not yet a
recount figure); **overhead of writing the handoff** (nothing records how long
the sender spent; the body's length is a weak proxy); **rediscovery** (files the
receiver read that the sender had read — the study's preferred measure, which
needs both transcripts joined and is not built).

Wording rules for any report: `sent_to_first_activity_secs` is observed
activity, usually a lease acquire — **not** a dispatch delay and not proof the
handoff was used. A missing `read` row is unknown, not unread. A missing
interval is missing, not zero. Idle time is never inferred.

The send → activity interval is only comparable on an edge whose receiver was
waiting for **that sender alone**. A receiver with two senders starts after the
later one closes, so the earlier edge's interval includes the wait for the
other sender, and the gap between the two measures the order they closed in,
not the form of the handoff. The NicoloBros pilot below measured exactly that.

## Arms

| Arm | The sender runs | Required |
|---|---|---|
| **A — control** | `pact handoff <bead> --confidence <c> --findings "<text>"` | yes |
| **B — treatment** | the same, plus `--state`, `--evidence`, `--remaining`, `--accept` | yes |
| C — length control | A, with the spawn prompt's handoff paragraph padded to B's length with unstructured guidance | optional; the study names prompt length as a confounder |

The only difference between arms is the handoff paragraph of the **sender's**
spawn prompt. Receivers get the same prompt in every arm, including the line
"read your inheritance: `pact msg thread bead:<id>`".

## Workload and assignment

- **Plan**: a fixed `plan.json` with at least four dependency edges whose
  receivers start only after their sender closes (a gate or a wave boundary),
  on a fixed commit of one repository. The unit of analysis is the **edge**,
  not the agent and not the run.
- **Fleet**: 3–4 concurrent agents. One receiver per edge: a receiver that
  inherits from two senders in different arms cannot be attributed (the
  NicoloBros pilot below did exactly this).
- **Assignment**: per edge, by a seeded shuffle that balances the arms within
  each run, recorded before the first spawn. Alternate the assignment between
  runs of the same plan, so that each edge is seen in both arms. Assign arms only
  to senders that **have** a dependent: the pact pilot assigned them to agents
  and two of its four had none.
- **Repetition**: at least five runs per arm before any claim (the study's L4),
  preceded by one dry run that checks the measures come out.
- **Held constant**: harness, model (`PACT_MODEL`), plan and base commit, the
  pact and recount binaries (by hash), lease TTL, the `--verify` command, the
  merge policy, and every prompt line except the handoff paragraph. Blinding is
  not possible; say so.

## Recording a run

Before the first spawn, from the main checkout:

```sh
RUN=expD-$(date -u +%Y%m%d)-1
pact context set experiment "D-structured-handoffs"
pact context set run "$RUN"
pact context set arm.<sender-bead> structured   # or free; one row per edge
# provenance, so the analysis can tell which binary could write which field
pact context set provenance.pact "$(pact --version | head -2 | tr '\n' ' ') sha256=$(sha256sum "$(command -v pact)" | cut -c1-16)"
pact context set provenance.recount "$(recount --version) sha256=$(sha256sum "$(command -v recount)" | cut -c1-16)"
pact context set provenance.handoff-flags "$(pact handoff --help | grep -oE -- '--(state|evidence|remaining|accept)' | tr '\n' ' ')"
pact context set provenance.repo "$(git rev-parse HEAD)"
```

Every spawned agent exports `PACT_RUN=$RUN`, `PACT_ATTEMPT=1` (2, 3, … on a
retry of the same bead), `PACT_AGENT`, `PACT_MODEL` and `BEADS_ACTOR`, and
resolves `PACT_HARNESS_SUBAGENT` as the protocol block describes, so tokens
join to agents exactly. Enable bd's audit sidecar (`bd config set
audit.enabled true`) so closes are observed rather than estimated.

After the run: `recount friction --since <run start> --json > $RUN.json`.
Comparing two runs is `recount friction --compare a.json b.json`; the analysis
per arm reads `plan.handoffs[]` joined to `plan.beads[]` on `to_bead`, and to
the `arm.*` context rows on `from_bead`.

## Provenance of the tooling this page was checked with

| Binary | Version | Commit | sha256 | Writes / reads |
|---|---|---|---|---|
| pact | 0.19.0 | a78f2d3eb8d2 (features mcp, otel, ui) | `fe373fbbd4c9fcda941cd417876dafcf28a81d24c7d68dac4982796784c3691d` | writes all four `handoff_*` fields, `read` rows, `run`, `attempt` |
| recount | 0.4.1 + `cc/zen-knuth-fgolc0` | 01618a8 | `b1f3047f45683fa2bd2133258e023889cc840029033039556981383bc9ac5cf1` | reads them; `plan.handoffs` exists from 01618a8 on |

A pact before 0.19 writes no `read` row and no structured fields: a run made
with one has no secondary measures and no arm B.

## Pilot evidence so far

Neither pilot was controlled; both are recorded so the next run does not repeat
their design mistakes.

**pact, run `2026-12-10-p2fleet`** (context `experiment=D-handoff-pilot`, arms
per worker). Four workers, two per arm. Only **one** handoff was sent: the
free-text workers' beads had no dependents. That edge, pact-r69 → pact-59j,
structured with all four fields: the receiver read it 98 s after the send, was
first active 100 s after it, and its bead landed verified on its first merge;
the orchestrator also read it, 7 s after the send. n = 1 in one arm and 0 in
the other: **nothing follows from it.** Design lesson: assign arms to edges.

**NicoloBros, run `nb-20261210`** (context `experiment=dogfood-handoff-arms`).
Three edges: nb-5ng → nb-a3s structured, nb-fac → nb-a3s free text, nb-a3s →
nb-qol structured. One receiver inherited from both arms at once, so the two
edges into nb-a3s cannot be told apart. Both handoffs were long and specific;
the free-text one carried its own sections for state, behaviour, remaining work
and build notes. In a capable fleet the structure may be what free text
already contains, which is the null hypothesis this experiment exists to test.

Measured once the run had finished (`recount friction --json`, recount 0.4.1 at
`01618a8`, `plan.handoffs`):

| Edge | Form | Fields | Read by the receiver | First activity | Receiving bead |
|---|---|---|---|---|---|
| nb-fac → nb-a3s | free text | 0 | 624 s after the send | 622 s | verified on its first merge |
| nb-5ng → nb-a3s | structured | 4 | 154 s | 152 s | (same bead) |
| nb-a3s → nb-qol | structured | 4 | 22 s | 38 s | closed, no merge (verification only) |

All three handoffs were read by their receiver. The 470 s between the two edges
into nb-a3s is **send order, not form**: nb-fac closed first, and nb-a3s could
not start until nb-5ng had closed too. Read naively, the table "shows" the
structured arm four times faster. That is the confound the one-receiver-per-edge
rule and the paragraph under the measures exist to prevent, and it is why this
pilot supports no finding.

## First controlled run, 2026-12-11: plan

Bead `pact-8pd`. Written before the first run.

**Workload.** pact-bench `workload-v2` (`c03f73d`), the chain alone: `pb-c01` →
`pb-c02` → `pb-c03` → `pb-c04` → `pb-c05`, so four edges, each receiver with
exactly one sender and starting only after it lands. Harness `34313c2`, with
its task list and plan cut to the five chain beads; cap 1; pact 0.23.0;
headless workers on `claude-sonnet-5-5`. It departs from the protocol above in
one way: one agent at a time, not 3–4, because the chain admits no more.

**Arms and assignment.** Per edge, by sender. The only difference is the
sender's handoff line: arm A asks for `--confidence` and `--findings`; arm B
adds `--state`, `--evidence`, `--remaining` and `--accept`, each with a
five-word hint. Arm C (length control) is not run. Ten runs; structured
senders are `pb-c01` and `pb-c03` in runs 1, 4, 5, 8, 9 and `pb-c02` and
`pb-c04` in runs 2, 3, 6, 7, 10. Every edge is seen five times in each arm: 20
edges per arm. Each run records `arm.<sender>` context rows. One dry run first
(`pb-d00`), to check the measures come out; it is not analysed.

**A ceiling, known in advance.** In the 30 runs of Experiments A and B every
chain receiver landed verified on its first merge with a free-text handoff:
120 edges of 120. The primary measure therefore cannot improve here. It can
only show the structured form doing no worse. What can move, and is named now
as the deciding secondary: the **receiver's span** (`plan.beads[].span_secs`)
and the **receiving agent's output tokens**. The prediction to falsify: both
are lower on structured edges. Also reported: fields filled (compliance) and
the sender's output tokens, as the cost of writing the handoff.

**Reading.** Per arm, over edges: count landed first-try; median and range of
receiver span and receiver output tokens. No claim from the primary alone. A
difference is stated only if the ranges are apart; otherwise the result is "not
supported on this workload", which changes nothing in the protocol block.
`sent_to_first_activity_secs` is reported but not compared: here it is the
merge and the next spawn, not the handoff's form.

## First controlled run, 2026-12-11: results

Run 18:18–18:37 CET as planned: the dry run `pb-d00`, then `pb-d01` to `pb-d10`.
All eleven runs landed 5 of 5 beads verified; none was excluded. Cost $10.06.
The records are in pact-bench under `runs/pb-d*`.

**Compliance.** All 20 structured senders filled all four fields; all 20
free-text senders filled none. Every handoff was read by its receiver (20 of
20 in each arm), 8–12 s after it was sent.

| Over 20 edges per arm | Free text | Structured |
|---|---|---|
| Receiver landed verified on its first merge (primary) | 20 of 20 | 20 of 20 |
| Receiver span, median (range) | 12 s (5–14) | 10.5 s (6–14) |
| Receiver output tokens, median (range) | 1974 (1007–2800) | 1761.5 (1048–2773) |
| Sender output tokens, median (range) | 1799.5 (1496–2773) | 1974 (1605–2800) |

| Edge | Receiver span, free / structured | Receiver output tokens, free / structured |
|---|---|---|
| `pb-c01` → `pb-c02` | 14 (12–14) / 13 (12–14) | 2690 (2499–2800) / 2556 (2516–2773) |
| `pb-c02` → `pb-c03` | 9 (7–13) / 8 (8–10) | 1802 (1605–2001) / 1576 (1496–1694) |
| `pb-c03` → `pb-c04` | 13 (10–14) / 13 (11–13) | 2220 (1947–2682) / 2120 (1829–2328) |
| `pb-c04` → `pb-c05` | 6 (5–6) / 7 (6–10) | 1035 (1007–1323) / 1233 (1048–1365) |

**Result: not supported on this workload.** The primary measure sat at its
ceiling in both arms, as stated in advance. Neither deciding secondary
separates: on every edge the two arms' ranges of receiver span overlap, and so
do their ranges of receiver output tokens.

**A flaw in the assignment, found in the analysis.** The receiver's lower token
median on three edges is not evidence for the hypothesis. The assignment
alternates along the chain, so the receiver of a structured handoff was itself
always a free-text sender, and wrote a shorter handoff of its own. On the one
edge whose receiver sends nothing, `pb-c04` → `pb-c05`, the structured arm's
median is higher. Receiver tokens are aliased with the receiver's own form in
this design. A rerun must assign the form independently of chain position, or
count the receiver's tokens before it writes its handoff.

**The cost side.** A structured sender wrote more: its output-token median was
higher on all four senders, by 100 to 226 tokens (5 to 14%), with overlapping
ranges. That is consistent with the price of four extra fields, and not
established by these runs.

**What this does not show.** The tasks are small and the sender's code is
readable in seconds, so a receiver here hardly needs a handoff at all: a
receiver's whole span is 5 to 14 s. The hypothesis is about work where the
receiver must learn what the sender learned. It needs a workload with
information that is not in the diff (a decision, a dead end, an unverified
assumption), and a control arm that sometimes fails. No such workload exists
yet.

**Decision.** The protocol block does not change. The four flags stay
optional. Level: L2, a trial was run and the prediction did not hold here.

## What would change the protocol block

Only an L4 result: arm B better on the primary measure across at least five
runs per arm, with no guardrail worse and compliance reported. A result on the
secondary measures alone, or from fewer runs, goes in this page as a note and
changes nothing.
