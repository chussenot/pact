---
title: Development
description: Build, test, the CI gates and why each exists, the shared compile cache, the upstream canary, and what a cloud session installs at start.
audience: contributors
---

# Development

How to build, test and verify pact. The gates here exist because each one
caught something: the notes say which, because a check whose motivation is
forgotten is a check someone deletes.

## Tasks

Via [mise](https://mise.jdx.dev) tasks (`mise tasks ls` to list them):

```bash
mise run build      # cargo build with every feature
mise run test       # cargo test: no features, every feature, then with NO Beads CLI
mise run fmt        # cargo fmt
mise run lint       # clippy -D warnings, every feature and then none
mise run check-docs # scripts/check-docs.sh — README/docs vs the real CLI
mise run otel       # clippy + test the opt-in features in pairs, and prove they add no dependency
mise run check      # fmt-check + lint + test + otel + check-docs + the docs site, same gates as CI
mise run docs-build # build the documentation site, strict, exactly as CI does
mise run docs-serve # serve it at http://127.0.0.1:8000/pact/ with live reload
mise run install    # cargo install with every feature (the binary that ends up on PATH)
```

`check-docs` walks the built binary's `--help` output rather than a hardcoded
list, and fails if [cli.md](../reference/cli.md)'s `Commands` block is missing a subcommand or a
long flag *or* documents one the CLI no longer has, if a flag taking an enum has a
different set of values there than clap accepts, if any relative link in
`README.md` or `docs/` doesn't resolve — including its `#anchor`, which is checked
against the heading it names — if a `pact doctor` check isn't named in
[docs/reference/tui.md](../reference/tui.md)'s Doctor section, or if a page in `docs/` is missing from
`mkdocs.yml`'s `nav` (and so from the published site; see [the documentation
site](#the-documentation-site)). It exists because a README link pointed at a doc
that had been deleted, and nothing noticed.

The enum-value check reads **both** of clap's layouts — the compact
`[possible values: a, b, c]` and the expanded `Possible values:` list it switches
to the moment a variant carries a doc comment. Reading only one covered two flags
out of three, which is the same defect the check exists to catch.

Or run the underlying `cargo` commands directly if you don't use mise.

**Local development builds every feature**, from one list — `PACT_ALL_FEATURES`
in `mise.toml` — so no two tasks can disagree about what "all of them" means. Add
a feature to `Cargo.toml` and it goes there too. What you test is then what you
install, and an opt-in feature nobody compiles rots: `ui` proved that by breaking
while every task was green.

Neither opt-in feature costs anything unasked, which is what makes installing
them all safe: `otel` exports only when the standard `OTEL_*` variables are set
(+0 ms unconfigured, measured), and `mcp` does nothing until a client spawns
`pact mcp serve`.

A third `test` leg runs with **no Beads CLI reachable**, which is the environment
CI actually has and the one a developer machine cannot reproduce — a developer has
`bd` installed. That gap was not hypothetical: exit 3 once had two causes ("no
backend" and "a bare worktree cannot message"), a test asserted the topology one,
and without a backend the other won. It passed locally and failed on every CI push
for four days while local runs were reported as green.

Since 0.9.0 the leg asserts something stronger and simpler: **every pact command
works with no Beads CLI at all.** A bare worktree can message, `msg` spawns
nothing, and the only `bd` call left is the `--version` that `doctor` and `whoami`
report. Keep the leg — it is the only thing standing between that claim and a
future change that quietly reintroduces the dependency.

The **default** build is still gated locally, not only in CI, because some checks
exist only there. `lint` runs clippy with every feature and then with none;
`test` runs the suite both ways. `tests/mcp_absent.rs` is gated
`not(feature = "mcp")` and asserts `pact mcp serve` does not exist without its
feature — an all-features run skips it silently, and it is the one build where
that assertion means anything. The default leg runs *first* on purpose: both legs
write the same `target/debug/pact`, so the last one wins, and a featureless
binary left there is how `./target/debug/pact ui` starts answering "unrecognized
subcommand" for no visible reason.

`mise run otel` deliberately uses feature *pairs* (`ui,otel`, `mcp,otel`) rather
than the full set. That is the opposite job: a `#[cfg]` item that only compiles
when two features are on is invisible to an all-features build and breaks for
whoever enabled just one.

`mise run check` runs its legs **serially**, which is slower and deliberate.
`depends` would run them in parallel, and every leg reaches the binary through
`target/debug/pact` — one path, owned by whichever build finished last. In
parallel, one leg overwrites the artifact another leg's integration tests are
mid-spawn on: `check` failed three times out of three with
`tests/mcp_absent.rs` seeing a binary that *had* the `mcp` subcommand, because
the all-features `test` leg had just replaced it. Serial is also what makes local
match CI, which is serial within a job.

That sharp edge is worth knowing before writing an integration test:
`CARGO_BIN_EXE_pact` is a shared path, not a per-feature-set artifact. Tests that
assert behaviour are immune; one that asserts a feature is *absent* is not, so
`mcp_absent` checks the `features:` line of `pact --version` before trusting what
it spawned and skips loudly if another build got there first.

`otel` is guarded the same way, and for the same reason `ui` needed it: an
off-by-default feature that nothing compiles rots. Its one load-bearing line is
the dependency comparison, because "the exporter adds nothing" is a promise
that has to be enforced rather than remembered:

```bash
test "$(cargo tree --edges normal,build,dev)" \
   = "$(cargo tree --edges normal,build,dev --features otel)"
```

State lives under `.pact/` at the repo root (found by walking up to `.git`):
`.pact/leases/*.lock`, `.pact/events.jsonl` (the bounded lease-event log behind
`pact log`), `.pact/messages.jsonl` and `.pact/read/<agent>.json`. `pact init`
writes `.pact/*` plus `!.pact/events.jsonl` and `!.pact/messages.jsonl`, so
everything under there is ignored except the two files that are history — and
anything else an agent invents is covered without a new rule.

## The documentation site

`docs/` is published at **https://chussenot.github.io/pact/** by
[`docs.yml`](../../.github/workflows/docs.yml), built from
[`mkdocs.yml`](../../mkdocs.yml) with Material for MkDocs. The markdown is the
source and stays exactly what github.com renders — the site is a second view of it,
never a second version.

The pages are sorted on the four Diátaxis axes, as four directories:
`tutorials/` (learning by doing), `how-to/` (a task you already chose),
`reference/` (looking a fact up) and `explanation/` (why it is like this, the
studies included). Each opens with an `index.md` that says what the quadrant is
for, and `navigation.indexes` makes those the section landing pages. A page
belongs to exactly one: mixing a tutorial's steps into a reference page is what
makes both harder to use, and the fix is a link between them, not a merge.

- **Deployed from the default branch only**, on every push. A pull request runs
  the same `mkdocs build` and deploys nothing, so a page that cannot build fails
  the PR instead of the release.
- **`strict: true` in `mkdocs.yml`**, not in the workflow: a relative link that
  does not resolve, an `#anchor` to a heading that has since been reworded, or a
  `nav` entry naming a renamed page is a build failure, locally and in CI. The
  anchors are GitHub's own, so a link means the same thing in both renderers —
  `## Run 4 — crucible` is `#run-4--crucible-built-to-hurt`, two hyphens, because
  GitHub maps each space around the dropped dash to its own hyphen.
  `scripts/check-docs.sh` recomputes the same ids in shell; the two algorithms are
  spelled out in both places on purpose, because when they disagreed, thirteen
  links to `--flag` headings passed the check for months while landing on the
  right page and scrolling to nothing.
- **`nav` is the reading order**, so it is a hand-written list in `mkdocs.yml`
  and a new page has to be added to it. MkDocs only reports an unlisted page at
  INFO, builds without it, and nothing else would notice: that is check 4 in
  `scripts/check-docs.sh`, which fails in both directions.
- **`mise run check` builds the site**, so the gate that exists locally is the
  gate CI runs. `mise run docs-serve` previews it at
  `http://127.0.0.1:8000/pact/` — a path, not the root, because Project Pages
  serve from one and `site_url` is what tells MkDocs so.

Two things about the published pages are decided in
[`scripts/mkdocs_hooks.py`](../../scripts/mkdocs_hooks.py) rather than in the markdown,
because they are the only two places the renderers disagree: heading ids, and
links that leave `docs/` (`../src/events.rs`, `../scripts/pw`) — those are rewritten
to the GitHub blob they point at, so a reference to the source stays a reference.

**Diagrams are the one thing the build does not produce.** The couple of dozen
```` ```mermaid ```` blocks in `docs/` become `<pre class="mermaid">` and are drawn
by [`docs/javascripts/mermaid.mjs`](../javascripts/mermaid.mjs), which
imports a pinned mermaid from jsDelivr when a page loads. The build itself fetches
nothing, so CI stays offline and a reader with no network keeps the diagram source
instead of a hole — but the diagram is the one part of a page that depends on a
third party. The version lives in that one file, and a major of mermaid is a
different rendering engine, so it is pinned rather than floating.

**Material is on a clock.** `mkdocs build` prints its own notice: Material reaches
end of life on 5 May 2027, with critical fixes until then, and Zensical is the same
team's successor with a migration path that reads the existing `mkdocs.yml`. That
is a decision for a later day and not a reason to avoid the theme now, but it
should not be a discovery either.

The toolchain is pinned in two places and they have to agree: `MKDOCS_MATERIAL` in
`mise.toml`, which `mise run docs-*` hands to `uvx`, and the `pip install` line in
`docs.yml`. `uv` is installed as a mise tool for exactly this; `pipx` cannot
install `mkdocs-material` at all, because the package ships no executable of its
own — its entrypoint is `mkdocs`, which comes from a dependency.

Publishing needs a one-time repository setting as well as the workflow: **Settings
→ Pages → Build and deployment → Source: GitHub Actions**. With the source left on
"Deploy from a branch", a green Docs run deploys nothing and says so.

## Cloud sessions

A Claude Code cloud session starts from a fresh container, which has rustup's
stable toolchain and none of the rest: no mise, so no `mise run check`; no
shellcheck, which its `lint-scripts` leg needs; no `cog`, which CI's `commits` job
runs; no `bd`; and no `pact`, which the protocol in `AGENTS.md` and
`scripts/check-docs.sh` call by name. `.claude/hooks/session-start.sh`, registered
in `.claude/settings.json` beside `bd prime`, sets that up before the session's
first command, and only in the cloud (`CLAUDE_CODE_REMOTE=true`). The container is
snapshotted after the hook, so a later session pays only for what changed.

It runs these steps, each a no-op when already done:

1. **mise, pinned, from its GitHub release.**
2. **`MISE_ENV=cloud`**, written to the session's environment too. This is the
   reason `mise.cloud.toml` exists: the sandbox answers 403 on `api.github.com`
   for every repository but this one, so no mise backend that lists versions can
   work there, while a direct release download does. `mise.cloud.toml` therefore
   supplies the same tools at the same versions from pinned release URLs, each
   with a sha256 that mise checks before installing, because a release asset can
   be replaced under an unchanged URL.
3. **The current stable toolchain, with rustfmt and clippy, through rustup.**
   This matches what CI installs. The image's own stable lagged it by three
   months (1.97.0 against 1.99.1 on the day this was written), and a clippy older
   than CI's is a lint gate CI does not share.
4. **`mise install`**, which gets `bd`, `cog`, `shellcheck`, `mbx` and
   [`recount`](https://github.com/chussenot/recount), linked into
   `~/.local/bin` so scripts find them without mise activated. recount joins
   a `pact audit` finding to the agent transcript behind it
   ([audit.md](../reference/audit.md#the-recount-join-ladder)), so a session can read a
   finding's testimony instead of guessing at its motive.
5. **The build cache** ([below](#the-build-cache)). The hook puts mbx's Cargo
   shim first on `PATH`, so a plain `cargo test <filter>` is cached too, not
   only `mise run`. It also sets the cache's disk budget explicitly, a 12 GiB
   ceiling and a 2 GiB free-space floor, keeping any value already set. mbx's
   default floor is 10% of the disk `df` reports, which here is far larger than
   the session's fixed allowance. Left at that default, mbx read the disk as
   permanently low and evicted on every build.
6. **The beads database.** `bd bootstrap` builds it from the committed
   `.beads/issues.jsonl`, and an import then catches a snapshotted container up
   with the export: a row is taken only when it is newer, and nothing is deleted.
   The export is how beads travel here, because this repository has no Dolt
   remote. So after filing or closing one, run
   `bd export -o .beads/issues.jsonl` and commit the file.
7. **A warm build**, through mbx. It builds the test targets for the default build first and
   then every feature, the order `mise run test` keeps, so `target/debug/pact` is
   the all-features binary. Then `mise run install` puts this checkout's `pact` on
   `PATH`. After changing the code, run `mise run install` again, as `CLAUDE.md`
   asks. `PACT_SESSION_SKIP_BUILD=1` skips this step.
8. **A probe of the hosts the work depends on**, handed to the session as
   context. The environment's allowed domains need `index.crates.io` and
   `static.crates.io` (cargo), `static.rust-lang.org` (rustup), `github.com` and
   `release-assets.githubusercontent.com` (mise and the pinned tools), plus
   `docs.rs`.

On a laptop, `mise install` installs the same five tools through the backends
`mise.toml` names. A version bump is a bump in both files, and `bd`'s pin also
matches `canary.yml`'s `pinned` leg, the version this project develops against.

## The build cache

`mise.toml` wraps every cargo that mise runs in
[mbx](https://github.com/jdx/mr-boxington) (mr-boxington), through mise's
`wrappers` key, which needs mise 2026.9.2 or newer. mbx keeps one store of
compiler outputs per machine, keyed so that equivalent compilations match
whatever the checkout's path. Cargo still plans and runs everything, and an
invocation mbx does not support runs as plain cargo.

It exists for the way this repository is worked on. A fleet runs one worktree
per agent, and each new worktree starts with an empty `target/`. Measured in a
cloud session on the all-features test build of a fresh worktree:

| | wall time |
|---|---|
| plain cargo, empty target dir | 30 s |
| mbx, store already warm from another worktree | 11 s (159 cache hits) |

The store fills only from builds mbx itself compiles. A `target/` that existed
before mbx was adopted as it stood, and contributes nothing to the store, so
the first worktree after switching pays full price.

What to know:

- **`target/` becomes a symlink** into `~/.cache/mbx/targets/`. Restored
  artifacts are hard links to read-only store objects. Cargo, plain or wrapped,
  still builds over them: a plain `cargo test` after an mbx restore was checked
  and is unaffected. `CARGO_BIN_EXE_pact` and `./target/debug/pact` resolve
  through the link as before. worktrunk's `wt step copy-ignored` would copy the
  link itself into a new worktree; the committed `.config/wt.toml` excludes it
  ([studies/worktrunk.md](../explanation/studies/worktrunk.md#how-it-should-be-wired)).
- **What the cache saves is the dependencies.** The pact crate and its test
  crates are compiled per checkout: their source paths differ from worktree to
  worktree, and `mbx explain --last` lists them as misses for that reason.
  `build.rs` also stamps `PACT_BUILD_TIME` into the binary, a new compiler
  input on every build, which costs the first rebuild in a checkout its
  incremental state (8 s instead of 1.4 s). After that, mbx's learned
  incremental state brings each edit back to about 1.5 s. Pinning the stamp
  was measured and bought nothing: a fresh worktree took about 11 s with or
  without it, and with or without `MBX_SHARE_WORKSPACE_ROOT`. So the stamp
  stays, and `pact --version` keeps saying when a binary was built.
- **`mbx stats`** reports what the cache saved and how big it is.
  `mbx gc --dry-run` previews a collection, and `mbx clean` drops this checkout's
  managed target while keeping the shared store.
- **To opt out for one command**, call rustup's cargo directly
  (`~/.cargo/bin/cargo`).

CI does not use it. CI runs plain cargo under `Swatinem/rust-cache`, and none of
the gates depend on the cache.

## Beyond the gates: the fleet soak

`mise run fleet` runs scripted workers through the coordination protocol at
concurrency, to soak-test the primitives under contention. It is deliberately not
part of `check` — minutes long, probabilistic, and it needs a Beads CLI. See
[testing.md](testing.md), which also states plainly what it cannot prove.

## Opt-in features

Three features are off by default. Two of them, `otel` and `mcp`, are asserted
to add **zero** dependencies — `mise run otel` and CI compare `cargo tree --edges
normal,build,dev` with and without each of `otel`, `mcp` and `mcp,otel`, and
require the trees to be character-for-character equal.

| Feature | Adds | Built by |
|---|---|---|
| `ui` | `pact ui`, the ratatui dashboard (this one *does* add ratatui) | every mise task |
| `otel` | OpenTelemetry export, hand-rolled OTLP/HTTP+JSON over `std::net` | every mise task; feature pairs in `mise run otel` |
| `mcp` | `pact mcp serve`, hand-rolled JSON-RPC over stdio | every mise task; feature pairs in `mise run otel` |

The zero-dependency rule is why both are hand-written rather than built on an
SDK: `opentelemetry-otlp` pulls tonic and tokio in every feature combination
(measured — see `src/otel.rs`), and an MCP SDK would charge an async runtime for
newline-delimited JSON-RPC framing that fits in fifty lines of `serde_json` and
`std::io`.

Each needs its own CI leg because a feature nobody compiles rots: `ui` went
unbuilt long enough to break, which is the reason these legs exist at all. `mcp`
additionally needs the *default* build tested, because the thing to prove there
is an absence — `tests/mcp_absent.rs` asserts `pact mcp serve` does not exist
without the feature, and it is gated `not(feature = "mcp")` so it runs in exactly
the build it describes.

## Canary: pact against a real Beads CLI

> **Being repointed (pact-as5.7). Everything below describes what the canary
> asserted while messages were bd beads.** Most of those assumptions no longer
> exist: pact does not write to bd, so there is no send round-trip to replay and no
> version warning to fire. The one coupling left to protect is that pact's *read*
> of `.beads/interactions.jsonl` stays tolerant of what a real bd writes. Until
> that bead lands, treat this section as history and expect the `doctor`
> version-warning leg to fail — the behaviour it asserts was removed in 0.9.0.

`tests/cli.rs` stubs `bd`. That is right for a unit suite, and it means nothing
checks the assumptions pact makes about *somebody else's* CLI: `--include-infra`,
`--parent` threading, whether `--json` hydrates `labels`, and the shapes those
commands return. Each was verified by hand against one version, once, and
trusted from then on.

So a scheduled workflow installs a real `bd` release and runs
[`scripts/canary.sh`](../../scripts/canary.sh) against it: `bd init`, `pact init`,
`pact doctor`, a two-identity message round-trip (send → inbox → read →
`--unread-only` is empty → the sender can see it was read), a lease
acquire/list/release, and one assertion about what `bd` must *not* do: that it
performs no git operations in the main worktree. Weekly, plus
`workflow_dispatch`.

That last one guards a decision rather than a behaviour. pact runs the Beads
backend in the main worktree so every linked worktree shares one store, which
means a sibling worktree causes `bd` to run in a checkout someone else may be
working in. Measured, `bd` neither commits nor touches the index there, so pact
ships no mitigation — and the canary stages decoy work, sends a message from a
real linked worktree, and fails if `HEAD` moved, if staging changed, or if an
index lock was left behind. See
[architecture.md](../explanation/architecture.md#what-that-routing-does-not-do--and-why-it-is-checked-weekly). It is **not** in `ci.yml`
and **not** a required check — it depends on a third party's release process and
the network, and a canary that can block a merge gets disabled the first time
upstream has a bad day.

It runs two legs, and the pairing is the diagnosis:

| pinned | latest | what it means |
| --- | --- | --- |
| pass | pass | nothing to do |
| **fail** | **fail** | **pact broke.** The version pact claims to support no longer works. Look at your own change first. |
| pass | **fail** | **upstream drifted.** A newer `bd` changed something pact depends on. Decide whether to adapt or to widen the tested range. |
| **fail** | pass | odd, and worth reading closely — usually a flaky run or a yanked release rather than a real signal. |

*pinned* is the newest release inside pact's tested range; *latest* is whatever
`bd` shipped most recently. The range used to be read out of `TESTED_BD_MIN` /
`TESTED_BD_MAX_EXCLUSIVE` in `src/beads.rs` rather than restated in the workflow,
because a second copy of it drifts from the code it describes — which was the
failure the canary existed to catch. **Those constants no longer exist**: with no bd
call on any pact command's path there is nothing for a version window to gate, so
the two legs are now just "a pinned release" and "the newest release".

The *latest* leg used to assert that a `bd` outside the tested range made
`pact doctor` emit its version warning — the difference between "the warning logic
passes a unit test" and "the warning fires on real drift". That warning was removed
in 0.9.0, so that assertion now fails on a healthy build. It is pact-as5.7's to
replace.

A failure opens an issue labelled `canary` with the leg, the `bd` version and a
link to the run — or comments on the open one, so a persistent break is one
thread rather than a weekly pile. Run it locally with `scripts/canary.sh`; it
needs `bd`, `jq` and `git`.

## Releasing: push version tags one at a time

`release.yml` triggers on a version tag push. **GitHub creates no tag push events
at all when more than three tags arrive in one push** — no error, no skipped run,
nothing in the Actions tab to notice the absence of.

This repository ran the experiment by accident:

| pushed together | Release runs fired |
|---|---|
| 0.11.1, 0.12.0 | 2 |
| 0.13.0, 0.14.0, 0.15.0, 0.15.1 | 0 |

Master was pushed each time a version landed, so CI fired on all four and every
individual signal stayed green. The tags accumulated locally and went up together
afterwards, and four versions sat on master with no release for five days. A
downstream project proving out 0.15 was running a 0.12.0 binary the whole time,
because `mise install` and `gh release list` both agreed 0.12.0 was the newest
thing there was.

So: `git push origin <tag>`, one per tag.

[`.github/workflows/release-drift.yml`](../../.github/workflows/release-drift.yml)
is the backstop — a nightly job that diffs the version tags on master against
`gh release list` and goes red on any tag with no release. It reports and does
not publish: republishing a tag has a blast radius, and the failure this catches
is "nobody looked", which a red job fixes. Re-push a missed tag on its own and
`release.yml` picks it up.
