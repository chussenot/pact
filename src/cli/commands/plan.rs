//! `pact plan lint <manifest>` — contention prevention, as a check.
//!
//! Owns one agreement: paths are normalized through the repo root exactly as
//! `lease acquire` would normalize them. A lint that resolved paths differently
//! from the leases it exists to protect would pass a plan whose waves collide,
//! which is precisely the failure it was written to catch.
//!
//! Returns an exit code rather than exiting — errors 1, warnings alone 0, and
//! no new code invented for it. See [`run_plan_lint`].

use anyhow::Result;
use std::path::Path;

use crate::{output, plan, repo};

/// `pact plan lint <manifest>` — the contention-prevention step, as a check.
///
/// Returns the exit code rather than exiting, same shape as [`super::doctor::run_doctor`]: errors
/// are 1, warnings alone are 0. Deliberately NOT a new exit code — the table just
/// retired 3, and "errors found" is already what 1 means for `pact audit`.
pub(in crate::cli) fn run_plan_lint(cwd: &Path, json: bool, manifest: &str) -> Result<i32> {
    // A repo root only so that paths normalize exactly as `lease acquire` would:
    // one file must be one path however the manifest spelled it, or this check and
    // the lease it protects disagree about what they are discussing.
    let root = repo::find_repo_root(cwd)?;
    let report = plan::run(&root, Path::new(manifest))?;
    output::emit(json, &report, plan::render);
    if report.no_context {
        output::warn("no context row recorded: run `pact context set <key> <value>` (starter keys: commit-policy, scheduler, topology-expectation; see docs/how-to/fleet-patterns.md)");
    }
    Ok(i32::from(report.errors() > 0))
}

/// `pact plan add <bead> --from <gate> [--depends-on <bead>...]`.
///
/// The one thing pact knows about late work is what its caller says: pact never
/// reads the tracker, so the origin is an argument rather than a lookup.
pub(in crate::cli) fn run_plan_add(
    cwd: &Path,
    json: bool,
    bead: &str,
    from: &str,
    depends_on: &[String],
) -> Result<()> {
    let root = repo::find_repo_root(cwd)?;
    let added = plan::add(&root, bead, from, depends_on)?;
    output::emit(json, &added, |a| {
        format!(
            "added {} to the plan, from {}{}",
            a.bead,
            a.from,
            if a.depends_on.is_empty() {
                String::new()
            } else {
                format!(", after {}", a.depends_on.join(", "))
            }
        )
    });
    Ok(())
}

/// `pact plan ready` — read-only; an empty answer is still exit 0.
pub(in crate::cli) fn run_plan_ready(cwd: &Path, json: bool) -> Result<()> {
    let root = repo::find_repo_root(cwd)?;
    let ready = plan::ready(&root)?;
    output::emit(json, &ready, plan::render_ready);
    Ok(())
}

/// `pact plan next` — read-only; advice, never an instruction.
pub(in crate::cli) fn run_plan_next(
    cwd: &Path,
    json: bool,
    manifest: Option<&str>,
    limit: Option<usize>,
) -> Result<()> {
    let root = repo::find_repo_root(cwd)?;
    let next = plan::next(&root, manifest.map(Path::new), limit)?;
    output::emit(json, &next, plan::render_next);
    Ok(())
}
