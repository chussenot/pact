---
title: pact
description: Coordination for coding agents working in the same repository — leases on paths, mail between agents, and the record that makes a fleet's history checkable.
audience: everyone
---

# pact

**pact** is a small, dependency-light CLI that helps multiple coding agents —
Claude Code, Codex, or anything else that can run shell commands — work on the
same repository without stepping on each other.

```bash
mise use -g github:chussenot/pact@latest   # or see Installing pact
pact init                                  # in the repository you want coordinated
```

## The four primitives

| | |
|---|---|
| **[Leases](leases.md)** | a claim on a path, advisory rather than enforced: who holds this, for how long, and what they are doing. It expires or is stolen instead of wedging a repository an agent crashed in. |
| **[Messaging](messaging.md)** | mail between agents that follows the *file*, not the process — so a handoff still arrives after the sender has exited. |
| **[Watching](watch.md)** | subscribe to a path you depend on and get the diff when its holder releases it, instead of asking and hoping. |
| **[Audit](audit.md)** | `pact audit` reads the record back and says what could not have happened: a commit no lease covers, a claim nobody worked under, a wave that started ahead of its gate. |

Everything pact stores is in the repository and in git — `.pact/events.jsonl`,
`.pact/messages.jsonl` and each agent's mailbox — so a fleet's history is
reviewable afterwards rather than reconstructed from transcripts.
[Architecture](architecture.md) has the full map of what is stored where and what
is deliberately not stored at all.

## Start here

- [Installing pact](install.md) — a release tarball, `mise`, or `cargo install`.
- [Onboarding](onboarding.md) — what `pact init` writes and how to check it.
- [CLI reference](cli.md) — every command, flag, exit code and `--json` shape,
  including which commands are for agents and which are for you.
- [Fleet patterns](fleet-patterns.md) — running an orchestrated fleet: the
  topology, and the two rules that make its record trustworthy.

The navigation lists the rest: the concepts above, the reference pages for
[`pact ui`](tui.md), [`pact plan`](plan.md), the [MCP server](mcp.md) and
[telemetry](telemetry.md), this project's own [development](development.md) and
[testing](testing.md) notes, and the [studies](studies/field-runs.md) that each
design decision is measured against.

The repository [README](https://github.com/chussenot/pact#readme) makes the
argument for the design; these pages are the reference and the evidence.
