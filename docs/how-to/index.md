---
title: How-to guides
description: Task-oriented pages — install pact, onboard a repository, run a fleet, test it. Each assumes you already know what you want and needs the steps, not the theory.
audience: everyone
---

# How-to guides

A how-to guide here answers **"how do I do this?"** for someone who has already
decided to do it. It gives the steps, the flags that matter, and the result to
expect. It does not teach the concept — where one is needed to use a step
correctly, it links to [Explanation](../explanation/index.md) instead of
explaining inline.

Start with the first two if pact is new to this repository:

- **[Installing pact](install.md)** — a release tarball, `mise`, or from source,
  and what pact does and does not need installed alongside it.
- **[Onboarding a repository](onboarding.md)** — what `pact init` writes, to which
  files, and how to check that a clone will find it again.

Then the ones for how you are running agents:

- **[Fleet patterns](fleet-patterns.md)** — the one orchestrated-wave topology
  whose benefits have been measured, and the three rules that make its record
  trustworthy.
- **[Testing pact](testing.md)** — the test legs, the soak, the fault injector,
  and how to run them without waiting for CI.
- **[Development](development.md)** — build, lint, the CI gates and why each one
  exists, and what a cloud session installs at startup.

If you have not run pact at all yet, start with the
[tutorial](../tutorials/coordinate-two-agents.md): two agents, one repository, ten
minutes, every step checkable. Looking for a flag or an exit code instead?
[Reference](../reference/index.md).
