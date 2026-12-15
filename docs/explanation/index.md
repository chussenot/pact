---
title: Explanation
description: Understanding-oriented pages — why the protocol is shaped the way it is, what is stored where, and the studies that measured each decision.
audience: everyone
---

# Explanation

Explanation pages answer **"why is it like this?"**. They are read away from the
keyboard, they take a position, and they name the alternative that was rejected —
a lease that expires rather than a lock that blocks, a message addressed to a file
rather than to an agent. Where a claim could be argued either way, the page links
to the study that measured it.

- **[Why pact](why-pact.md)** — start here: the problem several agents in one
  repository create, why each primitive is shaped as it is, the non-goals, and
  where the design came from.
- **[Architecture](architecture.md)** — what is stored where, what is committed,
  one coordination space per repository rather than per checkout, and the
  non-goals in full.
- **[Leases](leases.md)** — the lifecycle: TTL, grace period, steal versus expiry,
  path identity, and the signal ladder for telling a live holder from a dead one.
- **[Messaging](messaging.md)** — the message store, threading, read state,
  addressing a path, and why delivery follows the file.
- **[pact watch](watch.md)** — why interface notification rides `lease release`
  instead of asking agents to remember to tell each other.
- **[Harness detection](harness-detection.md)** — the four fields that say which
  program is running an agent, what pact reads to get them, and what it refuses to
  guess.
- **[Performance](performance.md)** — the design claim about cost, what was
  measured against it, and what the numbers are protecting.

The **studies** are the evidence underneath all of it: the four repositories built
on pact, the soak and fault-injection runs, the experiments on scheduling and
handoffs, and two proposals that were not adopted. The
[studies index](studies/index.md) lists every one with its question and its
verdict.

If you want the procedure rather than the reasoning, that is
[How-to guides](../how-to/index.md); if you want the facts rather than the
argument, [Reference](../reference/index.md).
