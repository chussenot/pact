---
title: pact
description: Why pact exists — the problem several agents in one repository create, and the four primitives that answer it.
audience: everyone
---

# pact

**pact** lets several coding agents — Claude Code, Codex, or anything else that
can run shell commands — work in the same repository without destroying each
other's work. It is one small binary. It needs `git` and a filesystem, and
nothing else.

New here: [install it](docs/how-to/install.md), run `pact init` in a repository,
then follow the [ten-minute tutorial](docs/tutorials/coordinate-two-agents.md).

This page is the short form of *why* pact is built the way it is. Open a section
for the reasoning; the full argument is in
[Why pact](docs/explanation/why-pact.md), and what each command does is in the
[documentation](#documentation).

## The problem

Run two or three agents against one repository and each of them is correct
alone. Together:

- Agent A rewrites `src/api.rs` while Agent B edits the same file for something
  unrelated. One of them loses work.
- Agent B renames a function Agent A was about to call. Agent A finds out
  thirty minutes into a build failure.
- Neither can say "I am working on this" or "I changed the signature of X"
  unless you relay it by hand.

**pact takes you out of that relay.** It does not prevent any of this by force.
It gives agents a small shared vocabulary to avoid it on their own, and keeps a
record you can check afterwards.

<details>
<summary>How it fits together (diagram)</summary>

```mermaid
flowchart LR
    A[Agent A] -->|"lease · msg · watch"| P(pact)
    B[Agent B] -->|"lease · msg · watch"| P
    P --> G["AGENTS.md<br/>the protocol agents read"]
    P --> F[".pact/<br/>leases · watches · event log"]
    P --> M[".pact/messages.jsonl<br/>+ read cursors"]
    P -.->|"on lease release,<br/>the diff goes to watchers"| M
```

Every box is a file in the repository. The dotted edge is the only automatic
step: releasing a lease delivers what you changed to whoever subscribed to that
path.

</details>

## Why these four primitives

Each one answers a failure that was observed, not imagined.

<details>
<summary><b>Onboarding</b>, because a protocol nobody reads is not a protocol</summary>

An agent can only follow a convention it has been told. `pact init` writes the
protocol into the files agents already read at the start of a session, and
points every other instruction file at that one copy, because two copies drift.

The failure this prevents is silent: an agent that never learned the protocol
skips leases and messages, and looks exactly like a fleet that never started.
That is why `pact doctor` checks that the protocol is current and reachable.

→ [Onboarding](docs/how-to/onboarding.md)

</details>

<details>
<summary><b>Leases</b>, because advisory beats mandatory when the participants crash</summary>

A lease is a claim on a path, not a lock the filesystem enforces. Agents crash
mid-edit, ignore the tool, or edit through a channel pact never sees. A claim
that expires or can be stolen degrades to "nothing happened"; a real lock
degrades to a repository nobody can unblock.

So the goal is not exclusion. It is a check cheap enough that agents do it, and
an answer honest enough to act on: who holds this, for how long, and what they
are doing.

→ [Leases](docs/explanation/leases.md)

</details>

<details>
<summary><b>Messaging</b>, because a human relay does not scale</summary>

Agents need to hand off context: a renamed function, a changed contract, a
defect in someone else's file. A message is a line in an append-only file pact
owns.

Three properties came from watching this fail. A message can be addressed to a
*path*, because names belong to processes that exit while the work stays. Its id
comes from its content, so a retry lands on the message it repeats. And a sender
can see whether a peer read a decision, because one who cannot see it re-sends.

→ [Messaging](docs/explanation/messaging.md)

</details>

<details>
<summary><b>Watching</b>, because asking agents to remember is not a mechanism</summary>

Asking agents to announce an interface change by hand failed in both directions.
Unrestrained, one fleet sent 85 messages, 41 of them status pings, and a real
`BLOCKER` sat unread for 38 minutes. Restrained, the next three runs sent four
messages between 28 agents, and one of those four is the only reason a runtime
panic did not ship.

So `pact watch` asks for nothing at announce time. You subscribe to a path once,
and the diff arrives as a side effect of `pact lease release`, a command those
same runs performed 31 times out of 31.

→ [pact watch](docs/explanation/watch.md)

</details>

## What pact deliberately is not

No daemon, no MCP write path, no mandatory locking, no config file, no Windows
build, no cross-machine coordination, no database. Each "no" removes something
that could crash, drift or disagree with itself before two agents can work.

<details>
<summary>The reason behind each one</summary>

- **No daemon.** Every command reads state, maybe changes it, and exits. A
  daemon is one more thing to restart before anyone can work.
- **No MCP write path.** A read-only MCP server exists for observers. It cannot
  take a lease or send a message: a claim no working agent stands behind is
  worse than no claim.
- **No mandatory locking.** Advisory degrades safely; mandatory deadlocks at
  2am with nothing to ask why.
- **No config file.** Every knob is a flag, an environment variable or a file
  under `.pact/`. Configuration is a second description of your intent that can
  disagree with the first.
- **No Windows build.** A lease claim depends on `rename` and `hard_link`
  atomicity that POSIX guarantees and Windows does not.
- **No cross-machine coordination.** Everything is files on one filesystem.
  Worktrees of one repository share it; two clones on two machines do not.
- **No database, and no runtime dependency on anyone else's.** Leases are
  files, history and messages are append-only logs. Nothing to migrate and
  nothing to install first.

The full reasoning is in
[Why pact](docs/explanation/why-pact.md#what-pact-deliberately-is-not) and
[Architecture](docs/explanation/architecture.md).

</details>

## Where these features came from

Almost nothing here was designed on a whiteboard. Four repositories were built
by agent fleets coordinating through pact, and a fifth fleet was pointed at pact
itself, every agent required to report, with quoted commands and exit codes,
what pact had done to it. Every finding became a tracked issue citing evidence.

**The habit is the point:** if you run agents against your own repository, ask
each one what the tooling did to it, and require a quoted command as evidence.

<details>
<summary>Four examples of a finding becoming a feature</summary>

- `pact lease ls` used to lead with remaining TTL. A lease 80 seconds old
  printed `3520s`, an operator read that as "long-held", and force-released a
  live agent's claim. Hence age first, an explicit state, and the holder's note.
- `pact msg inbox` used to print every body in full. Seven messages were about
  9KB of an agent's context. Hence one line each.
- `pact msg inbox | head -1` panicked and exited 101. The message had already
  been sent; the agent read the status and sent again. Hence a closed pipe that
  changes nothing about the exit code.
- 51 of 59 messages in one run were never read, because they were addressed to
  agents that had already exited. Hence delivery that follows the file.

</details>

<details>
<summary>The studies: what was measured, and what it changed (<a href="docs/explanation/studies/index.md">all, with verdicts</a>)</summary>

| | |
|---|---|
| [Field runs](docs/explanation/studies/field-runs.md) | the four repositories built on pact — [arkanoid](https://github.com/chussenot/arkanoid), [megablast](https://github.com/chussenot/megablast), [grimcast](https://github.com/chussenot/grimcast), [crucible](https://github.com/chussenot/crucible) — what each measured and what changed |
| [Dogfooding](docs/explanation/studies/dogfooding.md) | building pact with pact: the CLI findings, and the two protocol reversals that overshot in both directions |
| [Experiments](docs/explanation/studies/experiments.md) | the soak, the fault injector, TLA+ and the property search: what each bounds, and why a green run alone proves nothing |
| [Adaptive agent fleet engineering](docs/explanation/studies/adaptive-agent-fleet-engineering.md) | controlled experiments on scheduling, handoffs and merging, and the two practices they promoted into the protocol |
| [System One triage](docs/explanation/studies/system-one-triage.md) | whether calibrated verdicts help agents triage mail, and where a probability must never replace a fact |
| [worktrunk](docs/explanation/studies/worktrunk.md) | whether [worktrunk](https://worktrunk.dev/) can be a fleet's worktree lifecycle layer |
| [gitoxide](docs/explanation/studies/gitoxide-native-engine.md) | whether [gitoxide](https://github.com/GitoxideLabs/gitoxide) should replace pact's Git subprocesses: measured, no migration recommended |
| [Collaborative messaging over DoltLite](docs/explanation/studies/collaborative-messaging-doltlite.md) | proposed: an opt-in mode where messages, and only messages, sync between machines |

</details>

## Documentation

The pages are published as a site with search: **https://chussenot.github.io/pact/**.

They are sorted by what you are trying to do: a **tutorial** teaches by doing,
**how-to guides** give the steps for a task you already chose, **reference** is
for looking a fact up, and **explanation** is for why it is built this way.

<details>
<summary>Tutorial and how-to guides</summary>

| | |
|---|---|
| [Coordinate two agents](docs/tutorials/coordinate-two-agents.md) | two agents on one repository in ten minutes: a claim, a refusal, a message that outlives its sender, and the audit of the run |
| [Install](docs/how-to/install.md) | `mise`, a release download or a source build, and what pact needs installed |
| [Onboarding](docs/how-to/onboarding.md) | what `pact init` writes, to which files, and how to check it |
| [Fleet patterns](docs/how-to/fleet-patterns.md) | how to run a fleet: the orchestrated-wave topology, and the two rules that make its record trustworthy |
| [Testing](docs/how-to/testing.md) | the fleet soak and the fault injector: how to run each, and what they cannot prove |
| [Development](docs/how-to/development.md) | build, test, the CI gates and why each exists |

</details>

<details>
<summary>Reference</summary>

| | |
|---|---|
| [CLI](docs/reference/cli.md) | every command, flag, exit code and `--json` shape, and [who runs what](docs/reference/cli.md#who-runs-what) |
| [Plan](docs/reference/plan.md) | the wave-plan manifest, and why contention is a planning problem |
| [Audit](docs/reference/audit.md) | `pact audit`: what each check proves, and what it cannot see |
| [TUI](docs/reference/tui.md) | `pact ui`: the screens, keybindings, and the `ui` build feature |
| [MCP](docs/reference/mcp.md) | the optional read-only MCP server, and why it cannot write |
| [Telemetry](docs/reference/telemetry.md) | the optional OpenTelemetry export: what leaves the machine and what never does |

</details>

<details>
<summary>Explanation</summary>

| | |
|---|---|
| [Why pact](docs/explanation/why-pact.md) | the full argument this page summarises |
| [Architecture](docs/explanation/architecture.md) | what is stored where, what is committed, and the non-goals in full |
| [Leases](docs/explanation/leases.md) | the lease lifecycle: TTL, grace period, steal versus expiry, path identity |
| [Messaging](docs/explanation/messaging.md) | the message store, threading, read state, and addressing a path |
| [pact watch](docs/explanation/watch.md) | why interface notification rides `lease release` |
| [Harness detection](docs/explanation/harness-detection.md) | how pact works out which program is running an agent, and what it refuses to guess |
| [Performance](docs/explanation/performance.md) | what the lease hot path costs, measured |

</details>
