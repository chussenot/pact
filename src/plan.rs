//! `pact plan lint` — check a wave plan BEFORE spawning a fleet.
//!
//! ## Why this exists, and why it is not a lease feature
//!
//! Five field runs (arkanoid, megablast, crucible, grimcast, quern) point the same
//! way: contention is decided at PLANNING time, not at acquire time. quern was
//! deliberately built to contend — 37 agents, deep coupling, three declared hot
//! files — and produced **1 refusal in 64 claims**, its first only as the run wound
//! down. Across all five runs the only sustained contention ever observed was the
//! crucible's, and that one was engineered on purpose.
//!
//! One refusal is not zero, and the lease handled it correctly. The claim is about
//! the RATE: 37 agents on a deliberately coupled codebase produced one, and that
//! number is set by the plan rather than by the arbitration.
//!
//! A lease resolves a collision after two agents have already been sent at one file.
//! A plan that never puts them there costs nothing to arrange and cannot be
//! contended. That work was happening entirely in an orchestrator's head with
//! nothing to check it, which is what this lints.
//!
//! ## Why a manifest, and not the bead graph
//!
//! pact does not read the Beads store. Since 0.9.0 bd is the agents' task tracker,
//! read only through its committed `interactions.jsonl` export, and reaching into it
//! to reconstruct a plan would put a backend back on a pact command's path — the
//! exact dependency that release removed.
//!
//! The plan is not invented here either. Orchestrators already write one: 9 of 24
//! beads in the quern run carry a structured `files:` / `group:` / `slug:` convention
//! inside their descriptions. So the manifest is an EXPORT of a plan that exists,
//! `bd list --json` is the export mechanism, and docs/reference/plan.md shows the transform.
//! One shell pipeline, no second copy to keep in step by hand.
//!
//! ## Deliberately out of scope
//!
//! Reading `.beads`. Inferring which files a bead touches from its prose. Scheduling
//! waves. This lints a plan; it does not make one.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// A path appearing in this many entries or more is worth reporting across waves.
///
/// Three, not two: two entries touching one file is ordinary sequencing (write it,
/// then test it). Three or more is a file the plan keeps coming back to, which is
/// where a frozen interface or an owner would pay off.
const HOT_FILE_ENTRIES: usize = 3;

/// One planned unit of work.
///
/// `id` is opaque to pact and does NOT have to be a bead id — that keeps the charter
/// clean and lets an orchestrator lint a plan before any beads exist.
#[derive(Debug, Clone, Deserialize)]
pub struct Entry {
    pub id: String,
    /// Which wave this runs in. Absent is a warning, not an error: a
    /// partially-planned manifest is the normal intermediate state.
    #[serde(default)]
    pub wave: Option<i64>,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// This entry is a GATE: the plan declares it must close before any bead of a
    /// later wave starts (pact-gyn).
    ///
    /// A verification bead — the test suite, an oracle run, a contract check, a
    /// review. Not a dependency: a gate's dependents are every entry in every
    /// later wave, implied by the wave numbers rather than listed, because listing
    /// them means editing the gate every time a bead is added behind it and a
    /// declaration nobody maintains is worse than none.
    ///
    /// **Declared, never enforced.** pact will not refuse an acquire because a
    /// gate has not closed — see `--check gate-order`, which is where a
    /// declaration becomes a question somebody can answer afterwards.
    #[serde(default)]
    pub gate: bool,
}

/// What the lint found. `error` decides the exit code; everything else is reported.
#[derive(Debug, Serialize)]
pub struct Finding {
    pub kind: String,
    pub error: bool,
    pub detail: String,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub entries: usize,
    pub waves: usize,
    pub findings: Vec<Finding>,
    /// A passing lint found no `context` row anywhere in the event log.
    pub no_context: bool,
}

impl Report {
    pub fn errors(&self) -> usize {
        self.findings.iter().filter(|f| f.error).count()
    }

    pub fn warnings(&self) -> usize {
        self.findings.iter().filter(|f| !f.error).count()
    }
}

/// Parse a manifest that is either a JSON array or one object per line.
///
/// Both, because an orchestrator writing this from a shell loop produces JSONL and
/// one writing it from a script produces an array, and refusing either would just
/// mean a `jq` incantation in the docs.
///
/// **Parse-tolerance is deliberately NOT wanted here**, unlike
/// `beads::interaction_assignees`, which skips a malformed line and carries on. That
/// file is somebody else's export and a partial answer beats no answer. This one is
/// the plan for a fleet a human is about to spawn: a line pact cannot read is a line
/// the human must fix first, so it is an error naming the line number.
pub fn parse(text: &str) -> Result<Vec<Entry>> {
    let trimmed = text.trim_start();
    if trimmed.starts_with('[') {
        return serde_json::from_str(trimmed).context("parsing the manifest as a JSON array");
    }
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let entry: Entry = serde_json::from_str(line)
            .with_context(|| format!("parsing manifest line {}", i + 1))?;
        out.push(entry);
    }
    Ok(out)
}

/// Lint `entries`, resolving every path the way `lease acquire` would.
///
/// `repo_root` exists only so paths normalize identically to a real lease — one file
/// must be one path however the manifest spelled it, or the overlap check and the
/// lease it is protecting disagree about what they are talking about.
pub fn lint(repo_root: &Path, entries: &[Entry]) -> Report {
    let mut findings = Vec::new();

    // Normalize, then DEDUPE within the entry. Without the dedupe, one entry listing
    // the same file twice — a copy-paste in a hand-written manifest, or two spellings
    // of one path that normalization collapses — was reported as
    // "x.rs is claimed by 2 entries (a, a)": a false error, naming one entry twice,
    // that would block a run for nothing. An entry cannot contend with itself.
    //
    // Order-preserving, because the first spelling is the one the author wrote and any
    // message quoting the path should quote that.
    let mut dupes: Vec<Finding> = Vec::new();
    let normalized: Vec<(&Entry, Vec<String>)> = entries
        .iter()
        .map(|e| {
            let mut seen = BTreeSet::new();
            let mut files = Vec::new();
            let mut repeated = BTreeSet::new();
            for f in &e.files {
                let norm = crate::lease::normalize_path(repo_root, f);
                if seen.insert(norm.clone()) {
                    files.push(norm);
                } else {
                    repeated.insert(norm);
                }
            }
            // Reported, not swallowed: a repeat is usually a copy-paste, and once it
            // stops being an error nothing else would ever mention it.
            for path in repeated {
                dupes.push(Finding {
                    kind: "duplicate-file-in-entry".into(),
                    error: false,
                    detail: format!(
                        "{} lists {path} more than once — counted once; an entry cannot \
                         contend with itself",
                        e.id
                    ),
                });
            }
            (e, files)
        })
        .collect();
    findings.extend(dupes);

    // Duplicate ids first: every check below keys on id, so a duplicate would make
    // the rest of the report ambiguous rather than wrong.
    let mut seen_ids: BTreeMap<&str, usize> = BTreeMap::new();
    for (e, _) in &normalized {
        *seen_ids.entry(e.id.as_str()).or_default() += 1;
    }
    for (id, n) in seen_ids.iter().filter(|(_, n)| **n > 1) {
        findings.push(Finding {
            kind: "duplicate-id".into(),
            error: true,
            detail: format!("{n} entries share the id {id}"),
        });
    }

    // THE MEGABLAST RULE. Two entries in one wave naming one path is the contention a
    // planner removes for free, and it is the only finding here that is worth
    // stopping a run for.
    let mut per_wave: BTreeMap<i64, BTreeMap<&str, Vec<&str>>> = BTreeMap::new();
    for (e, files) in &normalized {
        let Some(w) = e.wave else { continue };
        let slot = per_wave.entry(w).or_default();
        for f in files {
            slot.entry(f.as_str()).or_default().push(e.id.as_str());
        }
    }
    for (wave, paths) in &per_wave {
        for (path, owners) in paths.iter().filter(|(_, o)| o.len() > 1) {
            findings.push(Finding {
                kind: "intra-wave-overlap".into(),
                error: true,
                detail: format!(
                    "wave {wave}: {path} is claimed by {} entries ({}) — they will \
                     contend, and one of them can move to another wave for free",
                    owners.len(),
                    owners.join(", ")
                ),
            });
        }
    }

    // Cycles. Reported as the cycle, not as "a cycle exists": a reader who has to
    // find it themselves in a 40-entry plan is not much better off.
    let ids: BTreeSet<&str> = entries.iter().map(|e| e.id.as_str()).collect();
    let deps: BTreeMap<&str, Vec<&str>> = entries
        .iter()
        .map(|e| {
            (
                e.id.as_str(),
                e.depends_on.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    for cycle in cycles(&deps) {
        findings.push(Finding {
            kind: "dependency-cycle".into(),
            error: true,
            detail: format!("dependency cycle: {}", cycle.join(" -> ")),
        });
    }
    for e in entries {
        for d in &e.depends_on {
            if !ids.contains(d.as_str()) {
                findings.push(Finding {
                    kind: "unknown-dependency".into(),
                    error: true,
                    detail: format!("{} depends on {d}, which is not in this manifest", e.id),
                });
            }
        }
    }

    // A dependency that runs no earlier than its dependent is a plan that says one
    // thing and schedules another.
    let wave_of: BTreeMap<&str, i64> = entries
        .iter()
        .filter_map(|e| e.wave.map(|w| (e.id.as_str(), w)))
        .collect();
    for e in entries {
        let Some(mine) = wave_of.get(e.id.as_str()) else {
            continue;
        };
        for d in &e.depends_on {
            if let Some(theirs) = wave_of.get(d.as_str()) {
                if theirs >= mine {
                    findings.push(Finding {
                        kind: "dependency-not-earlier".into(),
                        error: true,
                        detail: format!(
                            "{} is in wave {mine} but depends on {d} in wave {theirs} — a \
                             dependency must finish first",
                            e.id
                        ),
                    });
                }
            }
        }
    }

    // Warnings: both directions of "the plan and the work do not line up".
    for (e, files) in &normalized {
        if files.is_empty() {
            findings.push(Finding {
                kind: "entry-claims-no-files".into(),
                error: false,
                detail: format!(
                    "{} names no files, so nothing here can check what it will touch",
                    e.id
                ),
            });
        }
        if e.wave.is_none() {
            findings.push(Finding {
                kind: "entry-has-no-wave".into(),
                error: false,
                detail: format!("{} has no wave, so it is not checked for overlap", e.id),
            });
        }
    }

    // Hot files across waves: informational, and the one output that suggests an
    // interface freeze rather than a reshuffle.
    let mut per_path: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (e, files) in &normalized {
        for f in files {
            per_path
                .entry(f.as_str())
                .or_default()
                .insert(e.id.as_str());
        }
    }
    for (path, owners) in per_path.iter().filter(|(_, o)| o.len() >= HOT_FILE_ENTRIES) {
        findings.push(Finding {
            kind: "hot-file".into(),
            error: false,
            detail: format!(
                "{path} appears in {} entries — the plan keeps returning to it; \
                 freezing its interface early is cheaper than sequencing around it",
                owners.len()
            ),
        });
    }

    // Gate shape (pact-gyn). A gate is a DECLARATION about ordering, so the only
    // things worth checking here are the two that make the declaration
    // meaningless — and both are about the gate itself, never about whether the
    // fleet obeyed it. That question is `pact audit --check gate-order`'s, asked
    // afterwards against what actually happened.
    for e in entries.iter().filter(|e| e.gate) {
        match e.wave {
            // A gate with no wave orders nothing: "must close before a later wave"
            // has no meaning when there is no wave it is later THAN. An error
            // rather than a warning, because unlike a missing wave on an ordinary
            // entry — a normal intermediate state — this one silently disables the
            // very thing the entry was added to declare.
            None => findings.push(Finding {
                kind: "gate-without-wave".into(),
                error: true,
                detail: format!(
                    "{} is a gate but declares no wave — a gate orders the waves \
                     AFTER it, so without one it guards nothing and `--check \
                     gate-order` has nothing to check",
                    e.id
                ),
            }),
            Some(w) => {
                // Declared ceremony guarding nothing. A warning, not an error: a
                // plan under construction legitimately has a gate before the waves
                // it will eventually guard, and failing that would make the
                // manifest harder to write in the order people write them.
                if !entries.iter().any(|o| o.wave.is_some_and(|ow| ow > w)) {
                    findings.push(Finding {
                        kind: "gate-guards-nothing".into(),
                        error: false,
                        detail: format!(
                            "{} is a gate in wave {w}, but no entry runs in a \
                             later wave — nothing is ordered behind it",
                            e.id
                        ),
                    });
                }
            }
        }
    }

    Report {
        entries: entries.len(),
        waves: per_wave.len(),
        findings,
        no_context: false,
    }
}

/// Every dependency cycle, each as the ids on it.
///
/// Iterative DFS with an explicit stack rather than recursion: a hand-written or
/// generated manifest is untrusted input, and a deep chain must not overflow the
/// stack of the tool that was supposed to be checking it.
fn cycles<'a>(deps: &BTreeMap<&'a str, Vec<&'a str>>) -> Vec<Vec<&'a str>> {
    let mut found: Vec<Vec<&str>> = Vec::new();
    let mut done: BTreeSet<&str> = BTreeSet::new();

    for start in deps.keys() {
        if done.contains(start) {
            continue;
        }
        // (node, how many of its edges we have walked)
        let mut stack: Vec<(&str, usize)> = vec![(start, 0)];
        let mut on_path: Vec<&str> = vec![start];
        while let Some((node, edge)) = stack.last_mut() {
            let edges = deps.get(node).map(Vec::as_slice).unwrap_or_default();
            if *edge >= edges.len() {
                done.insert(node);
                on_path.pop();
                stack.pop();
                continue;
            }
            let next = edges[*edge];
            *edge += 1;
            if let Some(at) = on_path.iter().position(|n| *n == next) {
                let mut cycle: Vec<&str> = on_path[at..].to_vec();
                cycle.push(next);
                // One cycle reported once, however many nodes it is entered from.
                let mut key = cycle.clone();
                key.pop();
                key.sort_unstable();
                if !found.iter().any(|c| {
                    let mut k = c.clone();
                    k.pop();
                    k.sort_unstable();
                    k == key
                }) {
                    found.push(cycle);
                }
                continue;
            }
            if !done.contains(next) && deps.contains_key(next) {
                on_path.push(next);
                stack.push((next, 0));
            }
        }
    }
    found
}

pub fn render(r: &Report) -> String {
    let mut out = Vec::new();
    out.push(format!(
        "{} entr{} across {} wave(s)",
        r.entries,
        if r.entries == 1 { "y" } else { "ies" },
        r.waves
    ));
    if r.entries == 0 {
        out.push(String::new());
        out.push(
            "the manifest is empty — nothing to check. If that is a surprise, the export \
             that produced it found no entries."
                .into(),
        );
        return out.join("\n");
    }
    if r.findings.is_empty() {
        out.push(String::new());
        out.push("plan is clean: no two entries in one wave touch the same file".into());
        return out.join("\n");
    }
    let (errs, warns): (Vec<&Finding>, Vec<&Finding>) = r.findings.iter().partition(|f| f.error);
    if !errs.is_empty() {
        out.push(String::new());
        out.push(format!("{} error(s) — fix before spawning", errs.len()));
        // Errors are listed individually however many there are: each one names a
        // specific pair of entries a human has to move, and a count would not be
        // actionable.
        for f in &errs {
            out.push(format!("  ✗ {}", f.detail));
        }
    }
    if !warns.is_empty() {
        out.push(String::new());
        out.push(format!("{} warning(s)", r.warnings()));
        out.extend(coalesce(&warns));
    }
    out.join("\n")
}

/// How many findings of one kind get listed before they collapse into a count.
///
/// Warnings here are mostly SYSTEMIC: a manifest exported before waves were assigned
/// produces "has no wave" once per entry, which on a real 43-entry plan was 43 of 54
/// warnings and buried the two that were specific. That is one fact about the
/// manifest, not 43 facts.
///
/// The same lesson `msg::split_notices` learned from a fleet whose inbox was 41
/// status pings: a report nobody can read is a report nobody reads. Errors are never
/// coalesced — see [`render`].
const LIST_BEFORE_COLLAPSE: usize = 3;

/// Group warnings by kind, listing a few and counting the rest.
fn coalesce(warns: &[&Finding]) -> Vec<String> {
    let mut by_kind: BTreeMap<&str, Vec<&Finding>> = BTreeMap::new();
    for f in warns {
        by_kind.entry(f.kind.as_str()).or_default().push(f);
    }
    let mut out = Vec::new();
    for (kind, group) in by_kind {
        if group.len() <= LIST_BEFORE_COLLAPSE {
            out.extend(group.iter().map(|f| format!("  ! {}", f.detail)));
            continue;
        }
        // The shared clause, taken from the first member so the wording lives in one
        // place — the finding itself — rather than being restated per kind here.
        let shared = group[0]
            .detail
            .split_once(' ')
            .map(|(_, rest)| rest)
            .unwrap_or(&group[0].detail);
        let first: Vec<&str> = group
            .iter()
            .take(LIST_BEFORE_COLLAPSE)
            .map(|f| f.detail.split(' ').next().unwrap_or(""))
            .collect();
        out.push(format!(
            "  ! {} entries [{}]: {} ({}, and {} more)",
            group.len(),
            kind,
            shared,
            first.join(", "),
            group.len() - LIST_BEFORE_COLLAPSE
        ));
    }
    out
}

/// Read, parse and lint. Returns the report; the caller decides the exit code.
/// Where `plan lint` leaves the graph for runtime commands to read.
pub const SNAPSHOT_PATH: &str = ".pact/plan.json";

/// The parts of a plan that stay interesting after the plan has been executed.
///
/// **This started as edges alone**, on the reasoning that `files` and `wave` were
/// the linter's business and answered before any agent ran. That was true while
/// `pact handoff` was the only consumer, and gates made it false: `--check
/// gate-order` asks whether a bead in wave N+1 started before wave N's gates
/// closed, which is a question about waves, asked long afterwards, from a clone.
///
/// `files` is still absent and still the linter's business — contention is decided
/// before the run and nothing downstream re-asks it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    /// RFC3339, when the lint that wrote this ran.
    pub at: String,
    /// `id -> depends_on`, every entry the manifest declared.
    pub edges: BTreeMap<String, Vec<String>>,
    /// `id -> wave`, for the entries that declared one.
    ///
    /// `#[serde(default)]` so a snapshot written before gates existed still
    /// parses, and reads as a plan with no waves — which `gate-order` reports as
    /// "no gates declared" rather than as a plan that violated them all.
    #[serde(default)]
    pub waves: BTreeMap<String, i64>,
    /// The entries the plan declared as gates, sorted.
    #[serde(default)]
    pub gates: Vec<String>,
    /// Beads added by `pact plan add` after the plan was linted (pact-6di.7).
    ///
    /// Under their own key so `edges` and `waves` stay the pre-flight plan, and
    /// `#[serde(default)]` so a snapshot written before this key existed still
    /// parses. An older binary never names the key and ignores it. `write_snapshot`
    /// carries it over: a re-lint rewrites the file whole and must not drop it.
    #[serde(default)]
    pub additions: Vec<Addition>,
}

/// One bead added to the plan after the fact, with where it came from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Addition {
    pub bead: String,
    /// The bead (a gate, usually) whose work filed this one. Already in the plan
    /// or an earlier addition when it was recorded.
    pub from: String,
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// RFC3339, when `plan add` ran.
    pub at: String,
}

impl Snapshot {
    /// `id -> depends_on` for the original plan and every addition. An addition
    /// the manifest has since absorbed keeps the manifest's edges.
    pub fn all_edges(&self) -> BTreeMap<&str, &[String]> {
        let mut out: BTreeMap<&str, &[String]> = self
            .edges
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_slice()))
            .collect();
        for a in &self.additions {
            out.entry(a.bead.as_str()).or_insert(&a.depends_on);
        }
        out
    }

    /// Everything that depends on `id`, in a stable order, added beads included.
    ///
    /// The reverse of what the manifest states, computed here rather than stored:
    /// a manifest declares what an entry needs, and a handoff has to reach what
    /// needs IT. Storing both would be two things to keep in step.
    pub fn dependents(&self, id: &str) -> Vec<&str> {
        self.all_edges()
            .into_iter()
            .filter(|(_, deps)| deps.iter().any(|d| d == id))
            .map(|(k, _)| k)
            .collect()
    }
}

/// Read the snapshot, or `None` where no lint has written one.
///
/// `None` is not an error here: every consumer decides for itself what to do
/// about a missing graph, and the two consumers disagree. `pact handoff` refuses
/// outright — guessing at edges would deliver somebody's findings to the wrong
/// bead — while `pact audit` reports that coverage could not be computed, which
/// is the same discipline `claim-lease-divergence` follows for a missing sidecar.
pub fn snapshot(repo_root: &Path) -> Option<Snapshot> {
    let raw =
        std::fs::read_to_string(crate::repo::pact_dir_path(repo_root).join("plan.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Write the graph `entries` describes, for runtime commands to read.
///
/// Called by `plan lint` and nowhere else, and only when the lint found no
/// ERRORS. That gate is the point: a manifest with a dependency cycle or an
/// unknown dependency describes a graph nobody should be routing messages along,
/// and writing it anyway would make `pact handoff` deliver against edges the
/// linter has already refused. Warnings do not gate — an entry with no wave is a
/// normal intermediate state and its edges are still true.
///
/// Best-effort by signature. `plan lint` answers a question about a manifest, and
/// it must not start failing because it could not write a convenience for
/// somebody else; an unwritable snapshot simply means `handoff` will refuse until
/// the next successful lint.
pub fn write_snapshot(repo_root: &Path, entries: &[Entry], report: &Report) {
    if report.errors() > 0 {
        return;
    }
    let Ok(dir) = crate::repo::pact_dir(repo_root) else {
        return;
    };
    let mut gates: Vec<String> = entries
        .iter()
        .filter(|e| e.gate)
        .map(|e| e.id.clone())
        .collect();
    gates.sort();
    let snap = Snapshot {
        at: chrono::Utc::now().to_rfc3339(),
        edges: entries
            .iter()
            .map(|e| (e.id.clone(), e.depends_on.clone()))
            .collect(),
        waves: entries
            .iter()
            .filter_map(|e| e.wave.map(|w| (e.id.clone(), w)))
            .collect(),
        gates,
        // The additions are not in the manifest, so the lint cannot rebuild them.
        additions: snapshot(repo_root).map(|s| s.additions).unwrap_or_default(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&snap) {
        let _ = std::fs::write(dir.join("plan.json"), json + "\n");
    }
}

/// `pact plan add`: append one bead to the snapshot, leaving the original plan
/// untouched. Errors are usage errors (exit 5) except a missing snapshot.
///
/// Read-modify-write with no lock: the orchestrator calls this one at a time, and
/// the same file is already rewritten whole by every lint.
pub fn add(repo_root: &Path, bead: &str, from: &str, depends_on: &[String]) -> Result<Addition> {
    let Some(mut snap) = snapshot(repo_root) else {
        anyhow::bail!(
            "no dependency graph at {SNAPSHOT_PATH} — run `pact plan lint <manifest>` first"
        );
    };
    let usage = |m: String| crate::output::exit_with(5, m); // usage error, see docs/reference/cli.md
    let (has_bead, has_from) = {
        let known = snap.all_edges();
        (known.contains_key(bead), known.contains_key(from))
    };
    if has_bead {
        return Err(usage(format!("{bead} is already in the plan")));
    }
    if !has_from {
        return Err(usage(format!(
            "--from {from} is not in the plan or its additions"
        )));
    }
    let added = Addition {
        bead: bead.into(),
        from: from.into(),
        depends_on: depends_on.to_vec(),
        at: chrono::Utc::now().to_rfc3339(),
    };
    snap.additions.push(added.clone());
    let dir = crate::repo::pact_dir(repo_root)?;
    let json = serde_json::to_string_pretty(&snap)?;
    std::fs::write(dir.join("plan.json"), json + "\n").context("writing the plan snapshot")?;
    Ok(added)
}

/// A merge verdict after which the branch is on the shared branch.
const LANDED: [&str; 4] = [
    "verified",
    "landed-on-red",
    "unverified",
    "already-up-to-date",
];

/// A bead of the plan that can start: every dependency merged, no ledger row yet.
#[derive(Debug, Serialize)]
pub struct StartReady {
    pub bead: String,
    pub ready_since: String,
    pub ready_secs: i64,
    /// Ready longer than `policy.dispatch-max`; `null` when that policy is not set.
    pub over_dispatch_max: Option<bool>,
}

/// A branch whose work is released and that no landing `merged` row names.
#[derive(Debug, Serialize)]
pub struct Unmerged {
    pub branch: String,
    pub bead: String,
    pub last_release: String,
    pub waiting_secs: i64,
    /// Waiting longer than `policy.merge-lag-max`; `null` when that policy is not set.
    pub over_merge_lag_max: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct Ready {
    /// False when the ledger has no `merged` row: what has landed is unknown.
    pub merge_state_known: bool,
    pub ready_to_start: Vec<StartReady>,
    pub finished_not_merged: Vec<Unmerged>,
    /// The one `pact merge` line that lands `finished_not_merged` together.
    pub merge_command: Option<String>,
    /// The `policy.*` rows in force; the two thresholds above come from here.
    pub policy: crate::events::Policies,
    pub notes: Vec<String>,
}

fn at_of(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|t| t.with_timezone(&chrono::Utc))
}

/// `pact plan ready`: two lists from the snapshot, the event log and the live
/// leases. Read-only: no `.pact/` is created and no lease is swept.
///
/// What has merged comes only from `merged` rows (their `verdict` and
/// `merged[].branch/bead`), never from the free-text `detail`.
pub fn ready(repo_root: &Path) -> Result<Ready> {
    let rows = crate::events::recent(repo_root, usize::MAX)?;
    let now = chrono::Utc::now();
    let mut notes = Vec::new();
    let policy = crate::events::Policies::of_rows(&rows);
    let over = |secs: i64, p: &crate::events::Policy| p.parsed.map(|max| secs > max as i64);

    let merge_state_known = rows.iter().any(|e| e.kind == "merged");
    let (landed_branches, landed_beads) = landed(&rows);
    if !merge_state_known {
        notes.push("merge state unknown: no `merged` row in the event log, so nothing is listed as merged or as waiting to merge".into());
    }

    let mut ready_to_start = Vec::new();
    if let Some(snap) = snapshot(repo_root) {
        for (bead, deps) in snap.all_edges() {
            if rows.iter().any(|e| e.bead.as_deref() == Some(bead))
                || !deps.iter().all(|d| landed_beads.contains_key(d))
            {
                continue;
            }
            let added = snap
                .additions
                .iter()
                .find(|a| a.bead == bead)
                .and_then(|a| at_of(&a.at));
            let merged_at = deps
                .iter()
                .filter_map(|d| landed_beads.get(d))
                .max()
                .copied();
            let since = if deps.is_empty() {
                added.or(at_of(&snap.at))
            } else {
                merged_at.max(added)
            };
            if let Some(since) = since {
                let ready_secs = (now - since).num_seconds();
                ready_to_start.push(StartReady {
                    bead: bead.into(),
                    ready_since: since.to_rfc3339(),
                    ready_secs,
                    over_dispatch_max: over(ready_secs, &policy.dispatch_max),
                });
            }
        }
        ready_to_start.sort_by_key(|r| std::cmp::Reverse(r.ready_secs));
    } else {
        notes.push(format!("no plan snapshot at {SNAPSHOT_PATH}: run `pact plan lint <manifest>`; nothing to list as ready to start"));
    }

    let mut finished_not_merged = Vec::new();
    if merge_state_known {
        let live = crate::lease::peek(repo_root, false)?;
        // The branch the command runs on is the shared one, not a piece of work.
        let here = crate::repo::RepoContext::resolve(repo_root).branch();
        let branches: BTreeSet<&str> = rows
            .iter()
            .filter(|e| e.bead.is_some() && e.kind != "merged")
            .filter_map(|e| e.branch.as_deref())
            .collect();
        for branch in branches {
            if here.as_deref() == Some(branch) || landed_branches.contains(branch) {
                continue;
            }
            let on_branch = || rows.iter().filter(|e| e.branch.as_deref() == Some(branch));
            // The holder's name only stands in when the lock recorded no branch: an
            // orchestrator writes rows from every worktree and usually holds something.
            let held = live.iter().any(|l| match l.lease.branch.as_deref() {
                Some(b) => b == branch,
                None => on_branch().any(|e| e.agent == l.lease.agent),
            });
            let released = on_branch()
                .filter(|e| e.kind == "released")
                .filter_map(|e| at_of(&e.at))
                .max();
            let (Some(bead), Some(released), false) =
                (crate::merge::bead_of_branch(&rows, branch), released, held)
            else {
                continue;
            };
            let waiting_secs = (now - released).num_seconds();
            finished_not_merged.push(Unmerged {
                branch: branch.into(),
                bead,
                last_release: released.to_rfc3339(),
                waiting_secs,
                over_merge_lag_max: over(waiting_secs, &policy.merge_lag_max),
            });
        }
        finished_not_merged.sort_by_key(|u| std::cmp::Reverse(u.waiting_secs));
    }
    let merge_command = (!finished_not_merged.is_empty()).then(|| {
        let names: Vec<_> = finished_not_merged
            .iter()
            .map(|u| u.branch.as_str())
            .collect();
        format!("pact merge {} --verify '<cmd>'", names.join(" "))
    });
    Ok(Ready {
        merge_state_known,
        ready_to_start,
        finished_not_merged,
        merge_command,
        policy,
        notes,
    })
}

/// Branches and beads a landing `merged` row names, each bead with its latest
/// landing. Only `merged` rows count, never the free-text `detail`.
fn landed(
    rows: &[crate::events::Event],
) -> (
    BTreeSet<&str>,
    BTreeMap<String, chrono::DateTime<chrono::Utc>>,
) {
    let mut branches = BTreeSet::new();
    let mut beads: BTreeMap<String, chrono::DateTime<chrono::Utc>> = BTreeMap::new();
    for e in rows.iter().filter(|e| e.kind == "merged") {
        if !e.verdict.as_deref().is_some_and(|v| LANDED.contains(&v)) {
            continue;
        }
        let Some(at) = at_of(&e.at) else { continue };
        for mb in e.merged.iter().flatten() {
            branches.insert(mb.branch.as_str());
            let bead = mb
                .bead
                .clone()
                .or_else(|| crate::merge::bead_of_branch(rows, &mb.branch));
            if let Some(b) = bead {
                let t = beads.entry(b).or_insert(at);
                *t = (*t).max(at);
            }
        }
    }
    (branches, beads)
}

pub fn render_ready(r: &Ready) -> String {
    use crate::lease::human_secs;
    let mut out: Vec<String> = r.notes.iter().map(|n| format!("note: {n}")).collect();
    if r.ready_to_start.is_empty() && r.finished_not_merged.is_empty() {
        out.push("nothing ready to start, nothing waiting to merge".into());
    }
    if !r.ready_to_start.is_empty() {
        out.push(format!("ready to start ({}):", r.ready_to_start.len()));
        out.extend(r.ready_to_start.iter().map(|b| {
            format!(
                "  {}  ready {}{}",
                b.bead,
                human_secs(b.ready_secs),
                flag(b.over_dispatch_max, &r.policy.dispatch_max, "dispatch-max")
            )
        }));
    }
    if !r.finished_not_merged.is_empty() {
        out.push(format!(
            "finished, not merged ({}):",
            r.finished_not_merged.len()
        ));
        out.extend(r.finished_not_merged.iter().map(|u| {
            format!(
                "  {}  {}  released {} ago{}",
                u.branch,
                u.bead,
                human_secs(u.waiting_secs),
                flag(
                    u.over_merge_lag_max,
                    &r.policy.merge_lag_max,
                    "merge-lag-max"
                )
            )
        }));
        out.extend(r.merge_command.iter().map(|c| format!("  {c}")));
    }
    out.join("\n")
}

/// `  over policy.<name> <value>` when a threshold is crossed, else nothing.
fn flag(over: Option<bool>, p: &crate::events::Policy, name: &str) -> String {
    match (over, &p.value) {
        (Some(true), Some(v)) => format!("  over policy.{name} {v}"),
        _ => String::new(),
    }
}

/// A live lease on a path a candidate declared, as `plan next --manifest` reports it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Held {
    /// The path the manifest declared.
    pub declared: String,
    /// The leased path that overlaps it: the same file, or a directory above or below.
    pub path: String,
    pub agent: String,
    /// From the holder's `acquired` row; `null` when it named none.
    pub bead: Option<String>,
    pub remaining_secs: i64,
}

/// One live, unexpired lease, as `rank` needs it.
#[derive(Debug, Clone)]
pub struct LiveLease {
    pub path: String,
    pub agent: String,
    pub bead: Option<String>,
    pub remaining_secs: i64,
}

/// One bead `plan next` offers.
#[derive(Debug, Serialize)]
pub struct Candidate {
    pub bead: String,
    pub rank: usize,
    pub ready_since: String,
    pub ready_secs: i64,
    /// Unlanded beads that depend on this one, directly or not.
    pub dependents: usize,
    /// The longest chain of unlanded dependents below it; the ranking key.
    pub chain: usize,
    /// Declared files under a live lease. `null`: unknown — no manifest, or no
    /// entry for this bead in it.
    pub held: Option<Vec<Held>>,
    /// Inside the slots `policy.concurrency-cap` leaves; `null` when no cap is set.
    pub within_cap: Option<bool>,
    pub reasons: Vec<String>,
    pub missing: Vec<String>,
}

/// A bead of the plan with no ledger row whose dependencies have not all landed.
#[derive(Debug, Serialize)]
pub struct Blocked {
    pub bead: String,
    pub blocked_by: Vec<String>,
}

/// A bead of the plan that started and went quiet: a ledger row, not landed, no
/// live lease, no finished branch waiting to merge. Stalled, or finished somewhere
/// pact cannot see (a merge outside `pact merge`); pact cannot tell which.
#[derive(Debug, Serialize)]
pub struct Stalled {
    pub bead: String,
    /// The highest `PACT_ATTEMPT` its rows carry; `null`: none declared one.
    pub attempt: Option<u32>,
    pub last_row: String,
    pub quiet_secs: i64,
    /// `attempt >= policy.retry-max`: one more try would exceed it. `null` when
    /// the policy is not set or the attempt is unknown.
    pub retry_budget_spent: Option<bool>,
}

/// What the ledger shows of a started bead.
pub struct Seen {
    pub attempt: Option<u32>,
    pub last_row: String,
    pub quiet_secs: i64,
}

/// Attempts in flight, as far as leases show them.
#[derive(Debug, Serialize)]
pub struct InFlight {
    /// Distinct unlanded beads named by a live lease's `acquired` row.
    pub count: usize,
    pub beads: Vec<String>,
    /// Always `live-leases`: there is no `dispatched` row (pact-892).
    pub source: &'static str,
}

/// `pact plan next`: a ranking, never an instruction.
#[derive(Debug, Serialize)]
pub struct Next {
    /// Always true, so no consumer mistakes this for an instruction (D16).
    pub advisory: bool,
    pub candidates: Vec<Candidate>,
    pub blocked: Vec<Blocked>,
    /// Started beads with no visible activity; never ranked, a retry is the
    /// orchestrator's call.
    pub stalled: Vec<Stalled>,
    pub in_flight: InFlight,
    /// `policy.concurrency-cap` minus `in_flight.count`; `null` when no cap is set.
    pub slots: Option<usize>,
    pub policy: crate::events::Policies,
    /// What could not be evaluated, for the whole answer.
    pub missing: Vec<String>,
    /// Paths leased under a bead whose manifest entry does not list them
    /// (pact-whf). Often legitimate — a contract change reaches its callers —
    /// but invisible to the plan unless said. Empty without `--manifest`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outside_manifest: Vec<OutsideManifest>,
}

/// One path an agent leased under a bead whose manifest entry does not cover it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OutsideManifest {
    pub bead: String,
    pub path: String,
    pub agent: String,
}

/// Every `acquired` row naming a bead that `manifest` lists, on a path none of
/// that bead's files covers. First occurrence of each bead and path, in log order.
fn outside_manifest(
    rows: &[crate::events::Event],
    manifest: &BTreeMap<String, Vec<String>>,
) -> Vec<OutsideManifest> {
    let mut seen = BTreeSet::new();
    rows.iter()
        .filter(|r| {
            r.kind == "acquired" && !crate::lease::is_mutex(r.path.as_deref().unwrap_or(""))
        })
        .filter_map(|r| {
            let (bead, path) = (r.bead.as_deref()?, r.path.as_deref()?);
            let files = manifest.get(bead)?;
            (!files.iter().any(|f| overlaps(f, path)) && seen.insert((bead, path))).then(|| {
                OutsideManifest {
                    bead: bead.to_string(),
                    path: path.to_string(),
                    agent: r.agent.clone(),
                }
            })
        })
        .collect()
}

/// Everything `rank` reads. Built by [`next`]; a test builds it by hand.
pub struct NextInput {
    /// `bead -> depends_on`, the plan and its additions.
    pub edges: BTreeMap<String, Vec<String>>,
    /// Beads a landing `merged` row names.
    pub landed: BTreeSet<String>,
    /// Beads with any ledger row.
    pub started: BTreeSet<String>,
    /// `bead -> what its rows show`; read for [`Stalled`].
    pub seen: BTreeMap<String, Seen>,
    /// Beads with a finished branch `plan ready` lists as unmerged.
    pub unmerged: BTreeSet<String>,
    /// `plan ready`'s startable list.
    pub ready: Vec<StartReady>,
    pub leases: Vec<LiveLease>,
    /// `bead -> declared files`, normalized as `lease acquire` would. `None`: no manifest.
    pub manifest: Option<BTreeMap<String, Vec<String>>>,
    pub policy: crate::events::Policies,
    /// Carried into `missing`: `plan ready`'s notes.
    pub notes: Vec<String>,
}

/// One path equals the other, or one is a directory holding the other.
fn overlaps(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim_end_matches('/'), b.trim_end_matches('/'));
    a == b
        || a.strip_prefix(b).is_some_and(|r| r.starts_with('/'))
        || b.strip_prefix(a).is_some_and(|r| r.starts_with('/'))
}

/// The ranking (D16), a pure function of its input. Order: candidates with no
/// declared file under a live lease first; then the longest chain of unlanded
/// dependents; then oldest ready; then id. It offers nothing whose dependency
/// has not landed and nothing with a ledger row.
pub fn rank(input: &NextInput) -> Next {
    use crate::lease::human_secs;
    let mut dependents_of: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (bead, deps) in &input.edges {
        for d in deps {
            dependents_of
                .entry(d.as_str())
                .or_default()
                .push(bead.as_str());
        }
    }
    // Longest chain of unlanded dependents, and every one of them. A cycle (which
    // lint refuses) is cut where it closes rather than recursing forever.
    fn walk<'a>(
        b: &'a str,
        down: &BTreeMap<&'a str, Vec<&'a str>>,
        landed: &BTreeSet<String>,
        path: &mut Vec<&'a str>,
        seen: &mut BTreeSet<&'a str>,
    ) -> usize {
        path.push(b);
        let mut longest = 0;
        for &d in down.get(b).into_iter().flatten() {
            if landed.contains(d) || path.contains(&d) {
                continue;
            }
            seen.insert(d);
            longest = longest.max(1 + walk(d, down, landed, path, seen));
        }
        path.pop();
        longest
    }

    let mut missing: Vec<String> = input.notes.clone();
    if input.manifest.is_none() {
        missing.push("no manifest: file overlap unknown; pass --manifest to check declared files against live leases".into());
    }
    missing.push("no dispatched rows: in-flight attempts estimated from live leases; an agent spawned that has not yet acquired a lease is not counted, and the bead it was given is still offered".into());
    for (key, p) in input.policy.each() {
        match (&p.value, &p.invalid) {
            (None, _) => missing.push(format!("{key} not set")),
            (Some(v), Some(why)) => missing.push(format!("{key} = {v:?} ignored: {why}")),
            _ => {}
        }
    }

    let mut in_flight: BTreeSet<&str> = BTreeSet::new();
    let mut beadless: BTreeSet<&str> = BTreeSet::new();
    for l in &input.leases {
        match &l.bead {
            Some(b) if !input.landed.contains(b) => {
                in_flight.insert(b);
            }
            Some(_) => {}
            None => {
                beadless.insert(&l.agent);
            }
        }
    }
    if !beadless.is_empty() {
        missing.push(format!(
            "{} holder(s) with a live lease name no bead ({}), so they are not counted in flight",
            beadless.len(),
            beadless.iter().copied().collect::<Vec<_>>().join(", ")
        ));
    }
    let slots = input
        .policy
        .concurrency_cap
        .parsed
        .map(|cap| (cap as usize).saturating_sub(in_flight.len()));

    let mut candidates: Vec<Candidate> = input
        .ready
        .iter()
        .map(|r| {
            let mut seen = BTreeSet::new();
            let chain = walk(
                &r.bead,
                &dependents_of,
                &input.landed,
                &mut Vec::new(),
                &mut seen,
            );
            let deps = input.edges.get(&r.bead).cloned().unwrap_or_default();
            let mut reasons = vec![if deps.is_empty() {
                "no dependencies".to_string()
            } else {
                format!("dependencies landed: {}", deps.join(", "))
            }];
            reasons.push(if seen.is_empty() {
                "no unlanded dependents".to_string()
            } else {
                format!(
                    "critical-path: {} dependent(s) downstream, longest chain {chain}",
                    seen.len()
                )
            });
            let mut ready = format!("ready {}", human_secs(r.ready_secs));
            if let (Some(true), Some(v)) = (r.over_dispatch_max, &input.policy.dispatch_max.value) {
                ready.push_str(&format!(", over policy.dispatch-max {v}"));
            }
            reasons.push(ready);
            let mut missing = Vec::new();
            let held = input.manifest.as_ref().and_then(|m| match m.get(&r.bead) {
                None => {
                    missing.push("no manifest entry for this bead: file overlap unknown".into());
                    None
                }
                Some(files) => Some(
                    files
                        .iter()
                        .flat_map(|f| {
                            input
                                .leases
                                .iter()
                                .filter(|l| overlaps(f, &l.path))
                                .map(|l| Held {
                                    declared: f.clone(),
                                    path: l.path.clone(),
                                    agent: l.agent.clone(),
                                    bead: l.bead.clone(),
                                    remaining_secs: l.remaining_secs,
                                })
                        })
                        .collect::<Vec<_>>(),
                ),
            });
            for h in held.iter().flatten() {
                reasons.push(format!(
                    "deprioritized: declared {} is held by {}{} for {} more",
                    h.declared,
                    h.agent,
                    h.bead
                        .as_ref()
                        .map(|b| format!(" ({b})"))
                        .unwrap_or_default(),
                    human_secs(h.remaining_secs)
                ));
            }
            Candidate {
                bead: r.bead.clone(),
                rank: 0,
                ready_since: r.ready_since.clone(),
                ready_secs: r.ready_secs,
                dependents: seen.len(),
                chain,
                held,
                within_cap: None,
                reasons,
                missing,
            }
        })
        .collect();
    let is_held = |c: &Candidate| c.held.as_ref().is_some_and(|h| !h.is_empty());
    let key = |c: &Candidate| {
        (
            is_held(c),
            std::cmp::Reverse(c.chain),
            std::cmp::Reverse(c.ready_secs),
        )
    };
    candidates.sort_by(|a, b| key(a).cmp(&key(b)).then(a.bead.cmp(&b.bead)));
    // pact-1jl: an order that fell to the id must not read like a judgement.
    for i in 1..candidates.len() {
        if key(&candidates[i]) == key(&candidates[i - 1]) {
            let prev = candidates[i - 1].bead.clone();
            candidates[i]
                .reasons
                .push(format!("tied with {prev} on chain and age: ordered by id"));
        }
    }
    for (i, c) in candidates.iter_mut().enumerate() {
        c.rank = i + 1;
        if let (Some(slots), Some(cap)) = (slots, input.policy.concurrency_cap.parsed) {
            c.within_cap = Some(i < slots);
            if i >= slots {
                c.reasons.push(format!(
                    "beyond policy.concurrency-cap {cap}: {} in flight by live leases, {slots} slot(s)",
                    in_flight.len()
                ));
            }
        }
    }

    let blocked = input
        .edges
        .iter()
        .filter(|(b, _)| !input.started.contains(*b) && !input.landed.contains(*b))
        .filter_map(|(b, deps)| {
            let by: Vec<String> = deps
                .iter()
                .filter(|d| !input.landed.contains(*d))
                .cloned()
                .collect();
            (!by.is_empty()).then(|| Blocked {
                bead: b.clone(),
                blocked_by: by,
            })
        })
        .collect();

    let retry_max = input.policy.retry_max.parsed;
    let stalled = input
        .edges
        .keys()
        .filter(|b| {
            input.started.contains(*b)
                && !input.landed.contains(*b)
                && !in_flight.contains(b.as_str())
                && !input.unmerged.contains(*b)
        })
        .filter_map(|b| {
            let s = input.seen.get(b)?;
            Some(Stalled {
                bead: b.clone(),
                attempt: s.attempt,
                last_row: s.last_row.clone(),
                quiet_secs: s.quiet_secs,
                retry_budget_spent: retry_max.zip(s.attempt).map(|(max, n)| u64::from(n) >= max),
            })
        })
        .collect();

    Next {
        advisory: true,
        candidates,
        blocked,
        stalled,
        in_flight: InFlight {
            count: in_flight.len(),
            beads: in_flight.into_iter().map(String::from).collect(),
            source: "live-leases",
        },
        slots,
        policy: input.policy.clone(),
        missing,
        outside_manifest: Vec::new(),
    }
}

/// `pact plan next`: gathers [`NextInput`] read-only — no `.pact/` is created
/// and no lease is swept — and ranks it.
pub fn next(repo_root: &Path, manifest: Option<&Path>, limit: Option<usize>) -> Result<Next> {
    let rows = crate::events::recent(repo_root, usize::MAX)?;
    let ready = ready(repo_root)?;
    let landed = landed(&rows).1.into_keys().collect();
    let started = rows.iter().filter_map(|e| e.bead.clone()).collect();
    let now = chrono::Utc::now();
    let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
    for r in &rows {
        let Some(b) = &r.bead else { continue };
        let quiet_secs = at_of(&r.at).map_or(0, |t| (now - t).num_seconds());
        let s = seen.entry(b.clone()).or_insert(Seen {
            attempt: None,
            last_row: String::new(),
            quiet_secs,
        });
        s.attempt = s.attempt.max(r.attempt);
        s.last_row.clone_from(&r.at);
        s.quiet_secs = quiet_secs;
    }
    let unmerged = ready
        .finished_not_merged
        .iter()
        .map(|u| u.bead.clone())
        .collect();
    let edges = snapshot(repo_root)
        .map(|s| {
            s.all_edges()
                .into_iter()
                .map(|(b, d)| (b.to_string(), d.to_vec()))
                .collect()
        })
        .unwrap_or_default();
    // `peek`, never `list`: a question must not reclaim the locks it reads.
    let leases = crate::lease::peek(repo_root, true)?
        .into_iter()
        .filter(|e| !e.expired)
        .map(|e| {
            let bead = rows
                .iter()
                .rev()
                .find(|r| {
                    r.kind == "acquired"
                        && r.agent == e.lease.agent
                        && r.path.as_deref() == Some(e.lease.path.as_str())
                })
                .and_then(|r| r.bead.clone());
            LiveLease {
                path: e.lease.path,
                agent: e.lease.agent,
                bead,
                remaining_secs: e.remaining_secs,
            }
        })
        .collect();
    let manifest = match manifest {
        None => None,
        Some(m) => {
            let text =
                std::fs::read_to_string(m).with_context(|| format!("reading {}", m.display()))?;
            Some(
                parse(&text)?
                    .into_iter()
                    .map(|e| {
                        let files = e
                            .files
                            .iter()
                            .map(|f| crate::lease::normalize_path(repo_root, f))
                            .collect();
                        (e.id, files)
                    })
                    .collect(),
            )
        }
    };
    let outside = manifest.as_ref().map(|m| outside_manifest(&rows, m));
    let mut out = rank(&NextInput {
        edges,
        landed,
        started,
        seen,
        unmerged,
        policy: ready.policy.clone(),
        notes: ready.notes.clone(),
        ready: ready.ready_to_start,
        leases,
        manifest,
    });
    if let Some(n) = limit {
        out.candidates.truncate(n);
    }
    out.outside_manifest = outside.unwrap_or_default();
    Ok(out)
}

pub fn render_next(n: &Next) -> String {
    let mut out = vec!["advisory: a ranking, not an instruction".to_string()];
    if n.candidates.is_empty() {
        out.push("no candidate: nothing in the plan is ready to start".into());
    }
    for c in &n.candidates {
        let mark = match (&c.held, c.within_cap) {
            (Some(h), _) if !h.is_empty() => "  held",
            (_, Some(false)) => "  over cap",
            _ => "",
        };
        out.push(format!("{}. {}{mark}", c.rank, c.bead));
        out.extend(c.reasons.iter().map(|r| format!("     {r}")));
        out.extend(c.missing.iter().map(|m| format!("     unknown: {m}")));
    }
    if !n.blocked.is_empty() {
        out.push(format!("blocked ({}):", n.blocked.len()));
        out.extend(
            n.blocked
                .iter()
                .map(|b| format!("  {}  waits on {}", b.bead, b.blocked_by.join(", "))),
        );
    }
    if !n.outside_manifest.is_empty() {
        out.push(format!(
            "held outside the manifest ({}): leased under a bead whose entry does not list the path",
            n.outside_manifest.len()
        ));
        out.extend(
            n.outside_manifest
                .iter()
                .map(|o| format!("  {}  {}  by {}", o.bead, o.path, o.agent)),
        );
    }
    if !n.stalled.is_empty() {
        out.push(format!(
            "stalled ({}): started, no live lease, no unmerged branch — stalled, or landed outside pact merge",
            n.stalled.len()
        ));
        out.extend(n.stalled.iter().map(|s| {
            let attempt = s
                .attempt
                .map_or("attempt unknown".to_string(), |a| format!("attempt {a}"));
            let budget = match (s.retry_budget_spent, &n.policy.retry_max.value) {
                (Some(true), Some(v)) => format!(", policy.retry-max {v} spent"),
                (Some(false), Some(v)) => format!(", within policy.retry-max {v}"),
                _ => String::new(),
            };
            format!(
                "  {}  quiet {}, {attempt}{budget}",
                s.bead,
                crate::lease::human_secs(s.quiet_secs)
            )
        }));
    }
    out.push(format!(
        "in flight (estimated from live leases): {}{}",
        n.in_flight.count,
        n.slots
            .map(|s| format!(", {s} slot(s) under the cap"))
            .unwrap_or_default()
    ));
    out.extend(n.missing.iter().map(|m| format!("unknown: {m}")));
    out.join("\n")
}

pub fn run(repo_root: &Path, manifest: &Path) -> Result<Report> {
    let text = std::fs::read_to_string(manifest)
        .with_context(|| format!("reading {}", manifest.display()))?;
    let entries = parse(&text)?;
    let mut report = lint(repo_root, &entries);
    // Any context row counts: "for the run" is not delimited, see pact-6di.2.
    report.no_context = report.errors() == 0
        && !crate::events::recent(repo_root, usize::MAX)?
            .iter()
            .any(|e| e.kind == crate::events::CONTEXT_KIND);
    // The snapshot is a by-product of a lint that PASSED, never of a lint that
    // merely ran — see `write_snapshot`.
    write_snapshot(repo_root, &entries, &report);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join(".git")).unwrap();
        tmp
    }

    fn entry(id: &str, wave: Option<i64>, files: &[&str], deps: &[&str]) -> Entry {
        Entry {
            id: id.into(),
            wave,
            files: files.iter().map(|s| (*s).into()).collect(),
            depends_on: deps.iter().map(|s| (*s).into()).collect(),
            gate: false,
        }
    }

    fn kinds(r: &Report) -> Vec<&str> {
        r.findings.iter().map(|f| f.kind.as_str()).collect()
    }

    /// pact-gyn: the two ways a gate declaration is meaningless, and neither is
    /// about whether anyone obeyed it.
    ///
    /// A gate with no wave is an ERROR because, unlike a missing wave on an
    /// ordinary entry — a normal intermediate state — it silently disables the one
    /// thing the entry was added to declare. A gate with nothing behind it is a
    /// WARNING because a plan under construction legitimately has the gate before
    /// the waves it will eventually guard.
    #[test]
    fn gate_shape_is_checked_and_conduct_is_not() {
        let tmp = root();

        let no_wave = lint(
            tmp.path(),
            &[Entry {
                id: "g-tst".into(),
                wave: None,
                files: vec!["t.rs".into()],
                depends_on: vec![],
                gate: true,
            }],
        );
        assert!(kinds(&no_wave).contains(&"gate-without-wave"));
        assert_eq!(no_wave.errors(), 1, "it disables the declaration silently");

        let lonely = lint(
            tmp.path(),
            &[Entry {
                id: "g-tst".into(),
                wave: Some(9),
                files: vec!["t.rs".into()],
                depends_on: vec![],
                gate: true,
            }],
        );
        assert!(kinds(&lonely).contains(&"gate-guards-nothing"));
        assert_eq!(
            lonely.errors(),
            0,
            "a plan under construction is not broken"
        );

        // A gate with a later wave behind it is clean — and note nothing here
        // checks whether the fleet obeyed it. That is `--check gate-order`'s
        // question, asked afterwards against what actually happened.
        let ok = lint(
            tmp.path(),
            &[
                Entry {
                    id: "g-tst".into(),
                    wave: Some(0),
                    files: vec!["t.rs".into()],
                    depends_on: vec![],
                    gate: true,
                },
                Entry {
                    id: "m-imp".into(),
                    wave: Some(1),
                    files: vec!["i.rs".into()],
                    depends_on: vec![],
                    gate: false,
                },
            ],
        );
        assert!(!kinds(&ok).iter().any(|k| k.starts_with("gate-")), "{ok:?}");
    }

    /// The snapshot carries what `--check gate-order` needs, and only that.
    #[test]
    fn the_snapshot_records_waves_and_gates_but_not_files() {
        let tmp = root();
        let entries = [
            Entry {
                id: "g-tst".into(),
                wave: Some(0),
                files: vec!["t.rs".into()],
                depends_on: vec![],
                gate: true,
            },
            Entry {
                id: "m-imp".into(),
                wave: Some(1),
                files: vec!["i.rs".into()],
                depends_on: vec!["g-tst".into()],
                gate: false,
            },
        ];
        let report = lint(tmp.path(), &entries);
        write_snapshot(tmp.path(), &entries, &report);

        let snap = snapshot(tmp.path()).expect("a clean lint writes one");
        assert_eq!(snap.gates, vec!["g-tst".to_string()]);
        assert_eq!(snap.waves.get("m-imp"), Some(&1));
        assert_eq!(snap.dependents("g-tst"), vec!["m-imp"]);
        // `files` is the linter's business and is answered before any agent runs.
        let raw = std::fs::read_to_string(tmp.path().join(".pact/plan.json")).unwrap();
        assert!(
            !raw.contains("t.rs"),
            "the snapshot is not the manifest: {raw}"
        );
    }

    #[test]
    fn a_clean_plan_has_nothing_to_say() {
        let tmp = root();
        let entries = [
            entry("a", Some(1), &["src/a.rs"], &[]),
            entry("b", Some(1), &["src/b.rs"], &[]),
            entry("c", Some(2), &["src/c.rs"], &["a"]),
        ];
        let r = lint(tmp.path(), &entries);
        assert_eq!(r.errors(), 0, "{:?}", r.findings);
        assert_eq!(r.warnings(), 0, "{:?}", r.findings);
        assert_eq!(r.waves, 2);
        assert!(render(&r).contains("plan is clean"));
    }

    /// The megablast rule, and the reason this command exists.
    #[test]
    fn two_entries_on_one_file_in_one_wave_is_an_error() {
        let tmp = root();
        let entries = [
            entry("writer", Some(1), &["src/shared.rs"], &[]),
            entry("tester", Some(1), &["src/shared.rs"], &[]),
        ];
        let r = lint(tmp.path(), &entries);
        assert_eq!(r.errors(), 1, "{:?}", r.findings);
        let d = &r.findings[0].detail;
        assert!(d.contains("src/shared.rs"), "{d}");
        assert!(d.contains("writer") && d.contains("tester"), "{d}");
    }

    /// The same file in DIFFERENT waves is ordinary sequencing, not a problem.
    #[test]
    fn the_same_file_in_two_waves_is_fine() {
        let tmp = root();
        let entries = [
            entry("write", Some(1), &["src/a.rs"], &[]),
            entry("test", Some(2), &["src/a.rs"], &["write"]),
        ];
        assert_eq!(lint(tmp.path(), &entries).errors(), 0);
    }

    /// One path however the manifest spelled it, so the check and a real lease agree.
    #[test]
    fn overlap_is_detected_across_different_spellings_of_one_path() {
        let tmp = root();
        let entries = [
            entry("a", Some(1), &["src/a.rs"], &[]),
            entry("b", Some(1), &["./src/../src/a.rs"], &[]),
        ];
        let r = lint(tmp.path(), &entries);
        assert!(
            kinds(&r).contains(&"intra-wave-overlap"),
            "normalization must make these one path: {:?}",
            r.findings
        );
    }

    /// A false error that would have blocked a run: one entry listing a path twice
    /// was reported as "claimed by 2 entries (a, a)". An entry cannot contend with
    /// itself.
    #[test]
    fn a_file_listed_twice_in_one_entry_is_not_contention() {
        let tmp = root();
        let entries = [entry("a", Some(1), &["x.rs", "x.rs"], &[])];
        let r = lint(tmp.path(), &entries);
        assert_eq!(r.errors(), 0, "{:?}", r.findings);
        assert!(
            kinds(&r).contains(&"duplicate-file-in-entry"),
            "counted once, but still worth mentioning: {:?}",
            r.findings
        );
    }

    /// Two SPELLINGS of one path inside one entry collapse the same way, since
    /// normalization runs before the dedupe.
    #[test]
    fn two_spellings_of_one_path_in_one_entry_collapse_quietly() {
        let tmp = root();
        let entries = [entry("a", Some(1), &["x.rs", "./x.rs"], &[])];
        let r = lint(tmp.path(), &entries);
        assert_eq!(r.errors(), 0, "{:?}", r.findings);
    }

    /// And the dedupe must not hide REAL contention between two entries.
    #[test]
    fn deduping_within_an_entry_still_catches_overlap_between_entries() {
        let tmp = root();
        let entries = [
            entry("a", Some(1), &["x.rs", "x.rs"], &[]),
            entry("b", Some(1), &["x.rs"], &[]),
        ];
        let r = lint(tmp.path(), &entries);
        let overlap: Vec<&Finding> = r
            .findings
            .iter()
            .filter(|f| f.kind == "intra-wave-overlap")
            .collect();
        assert_eq!(overlap.len(), 1, "{:?}", r.findings);
        assert!(
            overlap[0].detail.contains("(a, b)"),
            "{}",
            overlap[0].detail
        );
    }

    #[test]
    fn an_empty_manifest_says_so_rather_than_calling_itself_clean() {
        let tmp = root();
        let r = lint(tmp.path(), &[]);
        let text = render(&r);
        assert!(text.contains("empty"), "{text}");
        assert!(!text.contains("plan is clean"), "{text}");
    }

    /// Unknown fields are IGNORED, so an orchestrator can carry its own metadata in
    /// the same file without pact having to know about it.
    #[test]
    fn unknown_fields_are_ignored_rather_than_rejected() {
        let parsed =
            parse(r#"{"id":"a","wave":1,"files":["x.rs"],"owner":"nobody","slug":"whatever"}"#)
                .expect("unknown fields must not be an error");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "a");
    }

    #[test]
    fn a_dependency_cycle_is_named_not_merely_announced() {
        let tmp = root();
        let entries = [
            entry("a", None, &["x.rs"], &["b"]),
            entry("b", None, &["y.rs"], &["c"]),
            entry("c", None, &["z.rs"], &["a"]),
        ];
        let r = lint(tmp.path(), &entries);
        let cyc: Vec<&Finding> = r
            .findings
            .iter()
            .filter(|f| f.kind == "dependency-cycle")
            .collect();
        assert_eq!(cyc.len(), 1, "one cycle, reported once: {:?}", r.findings);
        for id in ["a", "b", "c"] {
            assert!(cyc[0].detail.contains(id), "{}", cyc[0].detail);
        }
    }

    #[test]
    fn a_self_dependency_is_a_cycle() {
        let tmp = root();
        let entries = [entry("a", None, &["x.rs"], &["a"])];
        assert!(kinds(&lint(tmp.path(), &entries)).contains(&"dependency-cycle"));
    }

    /// A long chain must not overflow the stack of the tool checking it.
    #[test]
    fn a_deep_chain_is_linted_without_recursing() {
        let tmp = root();
        let ids: Vec<String> = (0..5000).map(|i| format!("n{i}")).collect();
        let entries: Vec<Entry> = ids
            .iter()
            .enumerate()
            .map(|(i, id)| Entry {
                id: id.clone(),
                wave: None,
                files: vec![format!("f{i}.rs")],
                depends_on: ids.get(i + 1).cloned().into_iter().collect(),
                gate: false,
            })
            .collect();
        let r = lint(tmp.path(), &entries);
        assert!(
            !kinds(&r).contains(&"dependency-cycle"),
            "a chain is not a cycle"
        );
    }

    #[test]
    fn a_dependency_scheduled_no_earlier_is_an_error() {
        let tmp = root();
        let entries = [
            entry("late", Some(1), &["a.rs"], &["early"]),
            entry("early", Some(1), &["b.rs"], &[]),
        ];
        let r = lint(tmp.path(), &entries);
        assert!(
            kinds(&r).contains(&"dependency-not-earlier"),
            "{:?}",
            r.findings
        );
    }

    #[test]
    fn an_unknown_dependency_is_an_error() {
        let tmp = root();
        let entries = [entry("a", Some(1), &["a.rs"], &["ghost"])];
        assert!(kinds(&lint(tmp.path(), &entries)).contains(&"unknown-dependency"));
    }

    #[test]
    fn a_duplicate_id_is_an_error_because_every_other_check_keys_on_it() {
        let tmp = root();
        let entries = [
            entry("a", Some(1), &["x.rs"], &[]),
            entry("a", Some(2), &["y.rs"], &[]),
        ];
        assert!(kinds(&lint(tmp.path(), &entries)).contains(&"duplicate-id"));
    }

    #[test]
    fn a_file_less_or_wave_less_entry_warns_but_does_not_fail() {
        let tmp = root();
        let entries = [entry("a", None, &[], &[])];
        let r = lint(tmp.path(), &entries);
        assert_eq!(r.errors(), 0);
        let k = kinds(&r);
        assert!(k.contains(&"entry-claims-no-files"), "{k:?}");
        assert!(k.contains(&"entry-has-no-wave"), "{k:?}");
    }

    #[test]
    fn a_path_the_plan_keeps_returning_to_is_reported_but_not_an_error() {
        let tmp = root();
        let entries = [
            entry("a", Some(1), &["src/api.rs"], &[]),
            entry("b", Some(2), &["src/api.rs"], &[]),
            entry("c", Some(3), &["src/api.rs"], &[]),
        ];
        let r = lint(tmp.path(), &entries);
        assert_eq!(r.errors(), 0);
        let hot: Vec<&Finding> = r.findings.iter().filter(|f| f.kind == "hot-file").collect();
        assert_eq!(hot.len(), 1);
        assert!(hot[0].detail.contains("3 entries"), "{}", hot[0].detail);
    }

    /// A systemic warning is one fact about the manifest, not one per entry. A real
    /// 43-entry export produced 43 "has no wave" warnings out of 54 and buried the
    /// two that were specific.
    #[test]
    fn a_systemic_warning_collapses_instead_of_flooding_the_report() {
        let tmp = root();
        let entries: Vec<Entry> = (0..20)
            .map(|i| entry(&format!("e{i}"), None, &["shared.rs"], &[]))
            .collect();
        let r = lint(tmp.path(), &entries);
        assert_eq!(
            r.errors(),
            0,
            "no waves means no overlap check, so no errors"
        );
        let text = render(&r);
        let listed = text
            .lines()
            .filter(|l| l.trim_start().starts_with('!'))
            .count();
        assert!(
            listed <= 4,
            "20 identical warnings must not print 20 lines:\n{text}"
        );
        assert!(text.contains("20 entries"), "{text}");
        assert!(text.contains("and 17 more"), "{text}");
    }

    /// Errors are never collapsed: each names a specific pair a human has to move.
    #[test]
    fn errors_are_always_listed_individually() {
        let tmp = root();
        let mut entries = Vec::new();
        for i in 0..8 {
            entries.push(entry(
                &format!("a{i}"),
                Some(1),
                &[&format!("f{i}.rs")],
                &[],
            ));
            entries.push(entry(
                &format!("b{i}"),
                Some(1),
                &[&format!("f{i}.rs")],
                &[],
            ));
        }
        let r = lint(tmp.path(), &entries);
        assert_eq!(r.errors(), 8);
        let text = render(&r);
        assert_eq!(
            text.lines()
                .filter(|l| l.trim_start().starts_with('✗'))
                .count(),
            8,
            "every overlap must be named:\n{text}"
        );
    }

    #[test]
    fn both_a_json_array_and_jsonl_parse_to_the_same_plan() {
        let arr = r#"[{"id":"a","wave":1,"files":["x.rs"]},{"id":"b","wave":2,"files":["y.rs"]}]"#;
        let jsonl = "{\"id\":\"a\",\"wave\":1,\"files\":[\"x.rs\"]}\n\
                     {\"id\":\"b\",\"wave\":2,\"files\":[\"y.rs\"]}\n";
        let a = parse(arr).expect("array");
        let b = parse(jsonl).expect("jsonl");
        assert_eq!(a.len(), 2);
        assert_eq!(b.len(), 2);
        assert_eq!(a[0].id, b[0].id);
        assert_eq!(a[1].wave, b[1].wave);
    }

    /// Blank lines are skipped; a shell loop writing this will leave them.
    #[test]
    fn blank_lines_in_jsonl_are_skipped() {
        let jsonl = "\n{\"id\":\"a\",\"files\":[]}\n\n";
        assert_eq!(parse(jsonl).expect("jsonl").len(), 1);
    }

    /// The opposite policy from `interaction_assignees`, and on purpose.
    #[test]
    fn a_malformed_line_is_an_error_naming_the_line() {
        let jsonl = "{\"id\":\"a\",\"files\":[]}\nnot json at all\n";
        let err = parse(jsonl).expect_err("must not be tolerated");
        let text = format!("{err:#}");
        assert!(text.contains("line 2"), "must name the line: {text}");
    }

    #[test]
    fn an_entry_missing_its_id_is_an_error() {
        assert!(parse("{\"wave\":1,\"files\":[]}\n").is_err());
    }

    // ---- plan next: the ranking as a pure function ----

    use crate::events::{Policies, Policy};

    fn sr(bead: &str, secs: i64) -> StartReady {
        StartReady {
            bead: bead.into(),
            ready_since: format!("t-{secs}"),
            ready_secs: secs,
            over_dispatch_max: None,
        }
    }

    fn lease(path: &str, agent: &str, bead: Option<&str>) -> LiveLease {
        LiveLease {
            path: path.into(),
            agent: agent.into(),
            bead: bead.map(Into::into),
            remaining_secs: 600,
        }
    }

    fn set(v: &str, parsed: Option<u64>) -> Policy {
        Policy {
            value: Some(v.into()),
            parsed,
            invalid: parsed.is_none().then(|| "not a whole number".into()),
        }
    }

    /// a -> b -> c, and d alone: `edges` is `bead -> depends_on`.
    fn input(ready: Vec<StartReady>) -> NextInput {
        let e = |deps: &[&str]| deps.iter().map(|d| d.to_string()).collect::<Vec<_>>();
        NextInput {
            edges: [
                ("a".to_string(), e(&[])),
                ("b".to_string(), e(&["a"])),
                ("c".to_string(), e(&["b"])),
                ("d".to_string(), e(&[])),
            ]
            .into(),
            landed: BTreeSet::new(),
            started: BTreeSet::new(),
            seen: BTreeMap::new(),
            unmerged: BTreeSet::new(),
            ready,
            leases: vec![],
            manifest: None,
            policy: Policies::default(),
            notes: vec![],
        }
    }

    fn order(n: &Next) -> Vec<&str> {
        n.candidates.iter().map(|c| c.bead.as_str()).collect()
    }

    #[test]
    fn rank_orders_by_chain_then_age_then_id() {
        /// (ready beads with their ready_secs, expected order, why)
        type Case<'a> = (&'a [(&'a str, i64)], &'a [&'a str], &'a str);
        let cases: &[Case] = &[
            (
                &[("d", 900), ("a", 10)],
                &["a", "d"],
                "a unblocks a chain of 2; d none",
            ),
            (
                &[("a", 10), ("d", 900)],
                &["a", "d"],
                "input order does not matter",
            ),
            (
                &[("d", 10), ("x", 900)],
                &["x", "d"],
                "equal chain: oldest first",
            ),
            (
                &[("y", 60), ("x", 60)],
                &["x", "y"],
                "equal chain and age: id",
            ),
        ];
        for (ready, want, why) in cases {
            let n = rank(&input(ready.iter().map(|(b, s)| sr(b, *s)).collect()));
            assert_eq!(order(&n), *want, "{why}");
            let ranks: Vec<usize> = n.candidates.iter().map(|c| c.rank).collect();
            assert_eq!(ranks, (1..=want.len()).collect::<Vec<_>>(), "{why}");
        }
    }

    /// pact-1jl: the later of two tied candidates says the id decided; an order
    /// decided by chain or age says nothing of the kind.
    #[test]
    fn a_tie_broken_by_id_says_so_on_the_later_candidate() {
        let tied = |n: &Next, i: usize| {
            n.candidates[i]
                .reasons
                .iter()
                .any(|r| r.starts_with("tied with"))
        };
        let n = rank(&input(vec![sr("y", 60), sr("x", 60)]));
        assert!(!tied(&n, 0));
        assert!(
            n.candidates[1]
                .reasons
                .contains(&"tied with x on chain and age: ordered by id".to_string()),
            "{:?}",
            n.candidates[1].reasons
        );
        let n = rank(&input(vec![sr("d", 10), sr("x", 900)]));
        assert!(!tied(&n, 0) && !tied(&n, 1));
    }

    #[test]
    fn rank_is_deterministic_and_counts_only_unlanded_dependents() {
        let mut i = input(vec![sr("a", 5), sr("d", 5)]);
        let first = rank(&i);
        assert_eq!(order(&first), order(&rank(&i)));
        assert_eq!(
            (first.candidates[0].dependents, first.candidates[0].chain),
            (2, 2)
        );
        assert!(first.candidates[0].reasons[1].contains("critical-path: 2 dependent(s)"));
        // c landed (out of order, say): a's chain shrinks to b.
        i.landed.insert("c".into());
        let n = rank(&i);
        assert_eq!((n.candidates[0].dependents, n.candidates[0].chain), (1, 1));
    }

    #[test]
    fn blocked_beads_name_what_they_wait_for_and_skip_started_ones() {
        let mut i = input(vec![sr("a", 5)]);
        i.started.insert("d".into());
        let n = rank(&i);
        let b: Vec<(&str, &[String])> = n
            .blocked
            .iter()
            .map(|b| (b.bead.as_str(), b.blocked_by.as_slice()))
            .collect();
        assert_eq!(
            b,
            [("b", &["a".to_string()][..]), ("c", &["b".to_string()][..])]
        );
    }

    #[test]
    fn a_started_bead_gone_quiet_is_stalled_and_checked_against_retry_max() {
        let seen = |attempt| Seen {
            attempt,
            last_row: "2026-12-10T10:00:00Z".into(),
            quiet_secs: 600,
        };
        let mut i = input(vec![]);
        for b in ["a", "b", "c", "d"] {
            i.started.insert(b.into());
        }
        i.seen = [
            ("a".to_string(), seen(Some(2))),
            ("b".to_string(), seen(Some(1))),
            ("c".to_string(), seen(None)),
            ("d".to_string(), seen(Some(9))),
        ]
        .into();
        i.landed.insert("d".into()); // landed: never stalled
        i.unmerged.insert("c".into()); // waiting to merge: not stalled
        i.leases.push(LiveLease {
            path: "x".into(),
            agent: "w".into(),
            bead: Some("b".into()),
            remaining_secs: 60,
        }); // in flight: not stalled
        let spent = |n: &Next| -> Vec<(String, Option<bool>)> {
            n.stalled
                .iter()
                .map(|s| (s.bead.clone(), s.retry_budget_spent))
                .collect()
        };
        assert_eq!(
            spent(&rank(&i)),
            [("a".to_string(), None)],
            "no policy: unknown"
        );
        i.policy = Policies::from_context(&[("policy.retry-max".into(), "2".into())].into());
        assert_eq!(spent(&rank(&i)), [("a".to_string(), Some(true))]);
        i.leases.clear();
        i.policy = Policies::from_context(&[("policy.retry-max".into(), "3".into())].into());
        assert_eq!(
            spent(&rank(&i)),
            [
                ("a".to_string(), Some(false)),
                ("b".to_string(), Some(false))
            ]
        );
    }

    #[test]
    fn without_a_manifest_overlap_is_unknown_not_empty() {
        let n = rank(&input(vec![sr("a", 5)]));
        assert!(n.candidates[0].held.is_none());
        assert!(n.missing.iter().any(|m| m.starts_with("no manifest")));
    }

    #[test]
    fn a_declared_file_under_a_live_lease_is_held_and_ranked_last() {
        // (lease path, declared file, overlaps?)
        let cases = [
            ("src/a.rs", "src/a.rs", true),
            ("src/", "src/a.rs", true),
            ("src", "src/a.rs", true),
            ("src/a.rs", "src", true),
            ("src/ab.rs", "src/a.rs", false),
            ("srcx/a.rs", "src/a.rs", false),
        ];
        for (held, declared, want) in cases {
            let mut i = input(vec![sr("a", 5), sr("d", 5)]);
            i.leases = vec![lease(held, "w1", Some("z"))];
            i.manifest = Some(
                [
                    ("a".to_string(), vec![declared.to_string()]),
                    ("d".to_string(), vec!["other.rs".to_string()]),
                ]
                .into(),
            );
            let n = rank(&i);
            let a = n.candidates.iter().find(|c| c.bead == "a").unwrap();
            assert_eq!(
                a.held.as_ref().unwrap().is_empty(),
                !want,
                "{held} vs {declared}"
            );
            assert_eq!(
                order(&n)[0],
                if want { "d" } else { "a" },
                "{held} vs {declared}"
            );
            if want {
                assert!(
                    a.reasons.iter().any(|r| r.contains("held by w1 (z)")),
                    "{:?}",
                    a.reasons
                );
            }
        }
    }

    #[test]
    fn a_bead_missing_from_the_manifest_says_so() {
        let mut i = input(vec![sr("a", 5)]);
        i.manifest = Some(BTreeMap::new());
        let n = rank(&i);
        assert!(n.candidates[0].held.is_none());
        assert!(n.candidates[0].missing[0].contains("no manifest entry"));
    }

    #[test]
    fn absent_and_invalid_policies_are_reported_never_defaulted() {
        let mut i = input(vec![sr("a", 5)]);
        i.policy.retry_max = set("lots", None);
        let n = rank(&i);
        for key in [
            "policy.concurrency-cap",
            "policy.dispatch-max",
            "policy.merge-lag-max",
        ] {
            assert!(
                n.missing.contains(&format!("{key} not set")),
                "{key}: {:?}",
                n.missing
            );
        }
        assert!(n
            .missing
            .iter()
            .any(|m| m.contains("policy.retry-max = \"lots\" ignored")));
        assert_eq!(n.slots, None);
        assert_eq!(n.candidates[0].within_cap, None);
    }

    #[test]
    fn the_cap_counts_beads_in_flight_by_live_leases_and_says_it_estimates() {
        // (cap, leases' beads, expected slots, within_cap per rank)
        type Case<'a> = (u64, &'a [Option<&'a str>], usize, &'a [bool]);
        let cases: &[Case] = &[
            (3, &[Some("x")], 2, &[true, true]),
            (2, &[Some("x"), Some("x")], 1, &[true, false]),
            (1, &[Some("x"), Some("y")], 0, &[false, false]),
            // A bead-less holder is not counted, and is named as missing.
            (2, &[None], 2, &[true, true]),
            // A lease on a landed bead is not an attempt in flight.
            (2, &[Some("landed")], 2, &[true, true]),
        ];
        for (cap, beads, slots, within) in cases {
            let mut i = input(vec![sr("a", 5), sr("d", 5)]);
            i.landed.insert("landed".into());
            i.policy.concurrency_cap = set(&cap.to_string(), Some(*cap));
            i.leases = beads
                .iter()
                .enumerate()
                .map(|(n, b)| lease(&format!("f{n}"), &format!("w{n}"), *b))
                .collect();
            let n = rank(&i);
            assert_eq!(n.slots, Some(*slots), "cap {cap} {beads:?}");
            let got: Vec<bool> = n.candidates.iter().map(|c| c.within_cap.unwrap()).collect();
            assert_eq!(got, *within, "cap {cap} {beads:?}");
            assert_eq!(n.in_flight.source, "live-leases");
            assert!(n
                .missing
                .iter()
                .any(|m| m.starts_with("no dispatched rows")));
            if beads.contains(&None) {
                assert!(
                    n.missing.iter().any(|m| m.contains("name no bead")),
                    "{:?}",
                    n.missing
                );
            }
        }
    }

    #[test]
    fn a_cycle_does_not_recurse_forever() {
        let mut i = input(vec![sr("a", 5)]);
        i.edges.insert("a".into(), vec!["c".into()]);
        let n = rank(&i);
        assert_eq!(n.candidates[0].chain, 2);
    }

    #[test]
    fn over_dispatch_max_is_a_reason() {
        let mut s = sr("a", 5000);
        s.over_dispatch_max = Some(true);
        let mut i = input(vec![s]);
        i.policy.dispatch_max = set("30m", Some(1800));
        let n = rank(&i);
        assert!(n.candidates[0]
            .reasons
            .iter()
            .any(|r| r.ends_with("over policy.dispatch-max 30m")));
    }
}
