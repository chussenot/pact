---
title: Coordinate two agents in one repository
description: A first run through pact, end to end — two agents, one claimed path, a refusal, a message that outlives its sender, and the record you can read back afterwards.
audience: everyone
---

# Coordinate two agents in one repository

In this tutorial you will run **two agents against one checkout** and see the
protocol do the three things it exists for: one agent claims a path, the other is
refused it, and a message is passed between them without a human relaying it. By
the end you will have a coordination record you can read back with `pact audit`.

You do not need to know anything about pact beforehand. You do need:

- `pact` on your `PATH` — [Installing pact](../how-to/install.md) takes a minute.
- `git` with an identity configured (`git config user.email` and `user.name`) —
  `pact init` commits the files it writes, and git refuses to commit without one.
- A directory you do not mind throwing away.
- Two terminals, because the whole point is two identities acting at once.

The commands are written for a shell with `PACT_AGENT` exported per terminal.
Every output below is real, with the paths shortened and the ids from one run —
yours will differ in the parts that identify a run.

## Step 1 — Make a repository and let pact write the protocol

In your first terminal:

```bash
mkdir /tmp/pact-tutorial && cd /tmp/pact-tutorial
git init -q .
pact init
```

`pact init` writes the instruction files an agent reads on startup, and commits
them, so the first thing in your history is the protocol rather than a diff to it:

```
updated /tmp/pact-tutorial/AGENTS.md
updated /tmp/pact-tutorial/CLAUDE.md (imports AGENTS.md for Claude Code)
committed 4 file(s) (f7f2f12)
```

**Check it worked:** `git log --oneline -1` shows a commit that is the first thing
in the repository's history, and `git show --stat HEAD` lists the four files it
wrote. `pact doctor` in the same directory should print no `✗` row.

That block in `AGENTS.md` is the protocol itself — it is what a fresh Claude Code
or Codex session in this repository will read, which is why it is committed rather
than generated on the fly. [Onboarding](../how-to/onboarding.md) says what each
file is for.

## Step 2 — Give each agent its own identity

pact never guesses who you are. In the first terminal:

```bash
export PACT_AGENT=agent-a
pact whoami
```

```
agent      agent-a  (from PACT_AGENT)
repo root  /tmp/pact-tutorial
pact dir   /tmp/pact-tutorial/.pact
```

In the second terminal, in the same directory, export `PACT_AGENT=agent-b` and run
`pact whoami` again. Two shells, two names, one repository.

**Check it worked:** run `pact whoami` with the variable unset and it prints
`agent      (none)` — which is what pact will refuse to attribute a claim to.

## Step 3 — Claim a path before you touch it

Still in the first terminal, make a file to argue over and claim it:

```bash
mkdir -p src && echo 'fn main() {}' > src/main.rs
pact lease acquire src/main.rs --note "refactoring main"
```

```
acquired lease on src/main.rs for agent-a
```

The note is not decoration: it is what the next agent reads when they ask who is
holding the path and why. `pact lease ls` shows the claim, its age, and that note:

```
PATH         AGENT    HELD  STATE   NOTE
src/main.rs  agent-a  11s   active  refactoring main
```

**Check it worked:** `pact lease ls` shows exactly one row, held by `agent-a`.

## Step 4 — Watch the second agent get refused

In the second terminal, try to claim the same path:

```bash
PACT_AGENT=agent-b pact lease acquire src/main.rs --note "docs fix"
echo $?
```

It exits **2**, and says why rather than just no:

```
note: `pact lease acquire src/main.rs --wait 45m0s` blocks here until agent-a
releases it, without ending your turn. `pact watch add src/main.rs` instead if you
have other work to do first AND will still be running to receive the diff
error: lease on src/main.rs is held by agent-a (44m53s left on their hold, last
active 7s ago, taken 7s ago); use --steal to override
```

Three things in that refusal are worth noticing, because they are the difference
between a lock and a claim:

- **It tells you the holder is alive** — "last active 7s ago" — so you can tell a
  working peer from a crashed one before deciding anything.
- **It points at `--wait`**, which blocks inside the command until the path frees
  up. Waiting there costs one call, not a loop of your own turns.
- **It is advisory.** `--steal` overrides a live claim. Nothing in the filesystem
  stops `agent-b` from editing `src/main.rs` anyway; what stops it is knowing that
  `agent-a` is mid-refactor.

**Check it worked:** the exit code is 2. That is the code to branch on — not the
message text. [Leases](../explanation/leases.md) explains why the whole design is
advisory.

## Step 5 — Send a message that outlives the sender

The second agent needs something. It addresses **the file**, not the person, so
the message still lands if `agent-a` has exited and someone else picks the path up:

```bash
PACT_AGENT=agent-b pact msg send --to-owner-of src/main.rs \
  "I need src/main.rs for the docs example; ping me when you release"
```

```
note: src/main.rs resolved to agent-a, last seen 0s ago
sent pact-msg-9187a382c459d266 to agent-a (thread pact-msg-9187a382c459d266)
```

Note the two names in that output: `--to-owner-of` resolved to `agent-a` *now*,
and the message is tagged with the path so whoever leases it next is told it is
waiting for them.

**Check it worked:** the command names a message id and a thread. Yours will
differ; the shape will not.

## Step 6 — Read it, and leave a receipt

In the first terminal:

```bash
PACT_AGENT=agent-a pact msg inbox
```

```
ID                          FROM     WHEN    SUBJECT
pact-msg-9187a382c459d266 * agent-b  0s ago  I need src/main.rs for the docs example; ping me …

1 message(s), 1 unread (*) — `pact msg read <id>` for the full text
```

The `*` is unread state, and it is per agent. Reading it is a separate command, because
that is what turns "sent" into "delivered" for the sender:

```bash
PACT_AGENT=agent-a pact msg read pact-msg-9187a382c459d266
```

```
[pact-msg-9187a382c459d266] from: agent-b  to: read by agent-a
subject: I need src/main.rs for the docs example; ping me when you...
```

**Check it worked:** run `PACT_AGENT=agent-b pact msg sent`, and the summary line
now reads `1 message(s), 0 not read yet (*) by the recipient`. An agent that acted
on a message without marking it read looks, from the other side, exactly like one
that ignored it.

## Step 7 — Release the path

```bash
PACT_AGENT=agent-a pact lease release src/main.rs
```

```
released lease on src/main.rs
```

**Check it worked:** `pact lease ls` is empty, and `agent-b`'s `pact lease acquire
src/main.rs` now succeeds. Releasing is what hands the path on; a lease you forget
to release expires on its own TTL instead, and the difference shows up in the
audit.

## Step 8 — Read the run back

Nothing above was logged to a service. It was written to `.pact/events.jsonl` in
the repository, which is the whole record:

```bash
pact log
```

```
WHEN     AGENT    EVENT     TARGET       DETAIL
11s ago  agent-a  acquired  src/main.rs  refactoring main
11s ago  agent-b  refused   src/main.rs  held by agent-a (45m0s left on their hold…)
4s ago   agent-b  message   agent-a      I need src/main.rs for the docs example…
4s ago   agent-a  read                   read 1 message(s) on pact-msg-9187a382…
0s ago   agent-a  released  src/main.rs  refactoring main
```

The refusals are in there alongside the successful claim. That is deliberate: a
run where nobody was ever refused is a run where nobody was coordinating.

`pact audit` turns that into a summary — how many agents, how many holds, how long
they lasted, which paths were contended:

```bash
pact audit
```

```
6 events from 2 agent(s)
  span   2026-12-14T11:14:51  ->  2026-12-14T11:15:05
  kinds  acquired 2, read 1, refused 1, released 2

hold time over 2 completed hold(s): median 0s, p90 0s, max 0s

most contended paths
  src/main.rs                                  2 hold(s) by 1 agent(s)
```

Abridged. Between `kinds` and the hold times it also reports **contention** — the
ratio of refusals to successful claims, and how many refused paths were never
acquired at all — which is the one number that says whether the agents were
actually competing for the same files.

**Check it worked:** the event count is yours, and every line of it comes from the
repository you just built. [pact audit](../reference/audit.md) documents each
figure and, at least as importantly, what it cannot see.

## Where you have arrived

You ran the protocol rather than read about it:

- a claim on a path, with a note saying why
- a peer refused it, with a live-holeness signal and an exit code to branch on
- a message addressed to the file, delivered, and marked read
- a release, and a record of all of it that `pact audit` can read back

From here:

- **Run a fleet rather than two shells** — [Fleet patterns](../how-to/fleet-patterns.md),
  the one shape whose benefits have been measured.
- **Know what the record proves** — [pact audit](../reference/audit.md) and
  [Architecture](../explanation/architecture.md), which says what is stored where
  and what is deliberately not stored at all.
- **Watch a path you do not own** — [Watch](../explanation/watch.md), so an
  interface change reaches you instead of being discovered at merge time.
- **See it live** — `pact ui` while the two agents are still running.
