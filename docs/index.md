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

New to pact? **[Coordinate two agents in one repository](tutorials/coordinate-two-agents.md)**
runs the whole protocol in about ten minutes, with something to check at every
step.

## Where to look

The documentation is organised by what you are trying to do, not by feature. Pick
the quadrant that matches the question in front of you:

| | | |
|---|---|---|
| **[Tutorials](tutorials/index.md)** | I am new — walk me through it | a first run, start to finish, every step verifiable |
| **[How-to guides](how-to/index.md)** | I know what I want — how do I do it? | install, onboard a repository, run a fleet, test it |
| **[Reference](reference/index.md)** | I need the facts | every command, flag, exit code, JSON shape, audit check |
| **[Explanation](explanation/index.md)** | Why is it built this way? | the design arguments, and the studies that measured them |

## The four primitives

| | |
|---|---|
| **[Leases](explanation/leases.md)** | a claim on a path, advisory rather than enforced: who holds this, for how long, and what they are doing. It expires or is stolen instead of wedging a repository an agent crashed in. |
| **[Messaging](explanation/messaging.md)** | mail between agents that follows the *file*, not the process — so a handoff still arrives after the sender has exited. |
| **[Watching](explanation/watch.md)** | subscribe to a path you depend on and get the diff when its holder releases it, instead of asking and hoping. |
| **[Audit](reference/audit.md)** | `pact audit` reads the record back and says what could not have happened: a commit no lease covers, a claim nobody worked under, a wave that started ahead of its gate. |

Everything pact stores is in the repository and in git — `.pact/events.jsonl`,
`.pact/messages.jsonl` and each agent's mailbox — so a fleet's history is
reviewable afterwards rather than reconstructed from transcripts.
[Architecture](explanation/architecture.md) has the full map of what is stored
where and what is deliberately not stored at all.

**[Why pact](explanation/why-pact.md)** makes the argument for the design: the
problem, why each primitive is shaped as it is, and what pact refuses to be.
