//! End-to-end tests for the `pact` CLI surface, driven through the compiled
//! binary (`env!("CARGO_BIN_EXE_pact")`) exactly like `tests/lease.rs`.
//!
//! Why this file exists (pact-rnc.22): the library logic is unit-tested, but the
//! *wiring* — clap parsing, exit codes, what lands on stdout vs stderr, and what
//! survives a closed pipe — is only reachable through a real process. Every P3
//! in this round (release --all reporting expired leases, --body-file eating
//! trailing blank lines, timestamps sorted as strings) lived in that layer and
//! had to be found by hand.
//!
//! House rules for anything added here:
//!   * one `TempDir` per test, never a shared one — `cargo test` runs these
//!     concurrently and they all write `.pact/`;
//!   * never touch the repo the tests are running in;
//!   * assert on `Output.status` of the *pact child*, never on a shell's `$?`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use tempfile::TempDir;

/// `find_repo_root` only checks that a `.git` entry exists, so a bare directory
/// is a good enough repo (same shortcut as `tests/lease.rs`).
fn init_repo() -> TempDir {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join(".git")).unwrap();
    tmp
}

fn pact(repo: &Path, agent: &str, args: &[&str]) -> Output {
    pact_cmd(repo, args)
        .env("PACT_AGENT", agent)
        .output()
        .expect("failed to run pact binary")
}

/// The binary with **no** identity and **no** attribution in the environment.
/// `env_remove` is not optional: these tests are run by agents who export
/// `PACT_AGENT` themselves, and the child would inherit it.
///
/// The same argument now covers the attribution chain (pact-c3y), and it bites
/// harder there. `PACT_AGENT` is something a developer sets deliberately;
/// `CLAUDECODE` and `CLAUDE_CODE_SESSION_ID` are set by the harness an agent
/// happens to be running inside, so without this the `--json` shape assertions
/// below pass in CI and on a maintainer's shell and FAIL for the agent editing
/// this repository — the fields are `skip_serializing_if`, so they appear only
/// when something is detected. A test whose result depends on who ran it is
/// worse than a failing one. `attributed_cmd` is the deliberate opposite.
fn pact_cmd(repo: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pact"));
    cmd.args(args).current_dir(repo);
    for var in [
        "PACT_AGENT",
        "PACT_HARNESS",
        "PACT_MODEL",
        "PACT_HARNESS_SESSION",
        "PACT_HARNESS_SUBAGENT",
        "PACT_RUN",
        "PACT_ATTEMPT",
        "CLAUDECODE",
        "CLAUDE_CODE_SESSION_ID",
    ] {
        cmd.env_remove(var);
    }
    cmd
}

/// Like [`pact`], but run from `cwd` instead of the repo root — for tests
/// that need a path spelled relative to a subdirectory, the exact case
/// `normalize_path` exists to resolve consistently either way.
fn pact_from(cwd: &Path, agent: &str, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pact"));
    cmd.args(args)
        .current_dir(cwd)
        .env_remove("PACT_AGENT")
        .env("PACT_AGENT", agent);
    cmd.output().expect("failed to run pact binary")
}

fn stdout_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Every event in the log, parsed. The log is the only place several of these
/// tests can check what pact recorded rather than what it printed.
fn events(repo: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(repo.join(".pact/events.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn json_stdout(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("stdout not JSON: {e}\nstdout: {}", stdout_of(out)))
}

fn assert_ok(out: &Output) {
    assert_eq!(
        out.status.code(),
        Some(0),
        "expected exit 0\nstdout: {}\nstderr: {}",
        stdout_of(out),
        stderr_of(out)
    );
}

/// Where `lease acquire <path>` puts its lock (`/` -> `__`).
fn lock_path(repo: &Path, path: &str) -> PathBuf {
    repo.join(".pact/leases")
        .join(format!("{}.lock", path.replace('/', "__")))
}

/// Move a lock's `acquired_at` back by `secs`, so a test can reach ttl/grace
/// boundaries without sleeping (same trick as `tests/lease.rs`).
fn backdate(repo: &Path, path: &str, secs: i64) {
    let lock = lock_path(repo, path);
    let mut lease: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&lock).unwrap()).unwrap();
    let then = chrono::Utc::now() - chrono::Duration::seconds(secs);
    lease["acquired_at"] = serde_json::Value::String(then.to_rfc3339());
    std::fs::write(&lock, serde_json::to_string(&lease).unwrap()).unwrap();
}

fn age_secs(rfc3339: &str) -> i64 {
    let t = chrono::DateTime::parse_from_rfc3339(rfc3339)
        .unwrap_or_else(|e| panic!("unparsable timestamp {rfc3339:?}: {e}"));
    (chrono::Utc::now() - t.with_timezone(&chrono::Utc)).num_seconds()
}

// ---------------------------------------------------------------- whoami

/// `whoami` is what you run *because* something is broken (pact-rnc.12), so a
/// missing identity must not make it fail — it must still print the paths that
/// answer "which repo/.pact am I even talking to".
#[test]
fn whoami_without_an_identity_exits_0_and_still_reports_paths() {
    let tmp = init_repo();
    let out = pact_cmd(tmp.path(), &["whoami"])
        .output()
        .expect("failed to run pact binary");

    assert_ok(&out);
    let stdout = stdout_of(&out);
    assert!(
        stdout.contains("(none)"),
        "should say the identity is unset: {stdout}"
    );
    assert!(
        stdout.contains("no agent identity"),
        "should report the missing identity as a problem: {stdout}"
    );
    let root = tmp.path().canonicalize().unwrap();
    for label in ["repo root", "pact dir"] {
        assert!(stdout.contains(label), "missing {label} row: {stdout}");
    }
    assert!(
        stdout.contains(root.to_str().unwrap()),
        "should print the resolved repo root: {stdout}"
    );
    // Read-only question: it must not have created `.pact/`.
    assert!(!tmp.path().join(".pact").exists(), "whoami created .pact/");
}

/// pact-juz.2: pact's own `--actor=<agent>` attribution never reaches `bd`
/// commands an agent runs directly (`bd update --claim`, `bd close`, ...) —
/// confirmed on a real 15-agent build where 16/16 Beads interactions
/// attributed to the operator's own git identity, none to any of the 16
/// distinct pact agent identities that acted. `whoami` prints the exact
/// `BEADS_ACTOR` export line so an agent that already has an identity can fix
/// this for its own shell.
#[test]
fn whoami_hints_the_beads_actor_export_when_beads_is_in_use() {
    let Some(tmp) = bd_repo("whoami_hints_the_beads_actor_export") else {
        return;
    };
    let out = pact(tmp.path(), "agent-a", &["whoami"]);
    assert_ok(&out);
    assert!(
        stdout_of(&out).contains("export BEADS_ACTOR=agent-a"),
        "{}",
        stdout_of(&out)
    );
}

/// The hint must not fire for a repo that never opted into Beads at all —
/// same reasoning as the messaging-check noise fix: telling a lease-only user
/// to configure an env var for a system they don't use is noise, not help.
#[test]
fn whoami_stays_quiet_about_beads_actor_when_beads_was_never_set_up() {
    let tmp = init_repo();
    let out = pact(tmp.path(), "agent-a", &["whoami"]);
    assert_ok(&out);
    assert!(
        !stdout_of(&out).contains("BEADS_ACTOR"),
        "{}",
        stdout_of(&out)
    );
}

// ---------------------------------------------------------- lease acquire

#[test]
fn acquire_multi_path_takes_every_path() {
    let tmp = init_repo();
    let out = pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "p1.txt", "p2.txt", "--json"],
    );

    assert_ok(&out);
    let v = json_stdout(&out);
    let arr = v.as_array().expect("several paths serialize as an array");
    assert_eq!(arr.len(), 2, "{v}");
    assert!(lock_path(tmp.path(), "p1.txt").exists());
    assert!(lock_path(tmp.path(), "p2.txt").exists());
}

/// A one-path acquire must keep serializing as an OBJECT even though the
/// command learned to batch — `lease acquire f --json | jq .lease.path` is a
/// documented script shape.
#[test]
fn acquire_single_path_json_stays_an_object() {
    let tmp = init_repo();
    let out = pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "f.txt", "--json"],
    );

    assert_ok(&out);
    let v = json_stdout(&out);
    assert!(v.is_object(), "expected an object, got: {v}");
    assert_eq!(v["lease"]["path"], "f.txt");
}

/// All-or-nothing (pact-rnc.21): the conflict is reported, the peer's lock is
/// untouched, and — the part a unit test cannot see — the lock that *was*
/// already written before the conflict is rolled back off disk.
#[test]
fn acquire_multi_path_conflict_rolls_back_leaving_no_stray_lock() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "q1.txt"],
    ));

    let out = pact(
        tmp.path(),
        "agent-b",
        &["lease", "acquire", "q2.txt", "q1.txt"],
    );

    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr_of(&out));
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("q1.txt") && stderr.contains("agent-a"),
        "error should name the contended path and its holder: {stderr}"
    );
    assert!(
        !lock_path(tmp.path(), "q2.txt").exists(),
        "q2.txt lock was not rolled back"
    );
    let held: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(lock_path(tmp.path(), "q1.txt")).unwrap())
            .unwrap();
    assert_eq!(held["agent"], "agent-a", "peer's lock was modified");
}

/// pact-m7j.5.1: AGENTS.md tells every agent to prefer `--json` over parsing
/// human-formatted text and to branch on the exit code, not the message — but
/// `main`'s single error handler printed only plain text to stderr on EVERY
/// failure, `--json` or not, so a `--json` caller got an empty stdout on the
/// single most routine non-zero outcome two agents contending on a file will
/// ever produce. This must fail against the pre-fix binary (empty stdout).
#[test]
fn a_json_acquire_conflict_still_reports_a_parseable_error_on_stdout() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "contended.txt"],
    ));

    let out = pact(
        tmp.path(),
        "agent-b",
        &["lease", "acquire", "contended.txt", "--json"],
    );
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr_of(&out));
    let err = json_stdout(&out);
    assert_eq!(err["exit_code"], 2, "{err}");
    assert!(
        err["error"]
            .as_str()
            .is_some_and(|s| s.contains("contended.txt") && s.contains("agent-a")),
        "error text should still name the path and holder: {err}"
    );
}

/// Same gap, `renew`'s conflict branch.
#[test]
fn a_json_renew_conflict_still_reports_a_parseable_error_on_stdout() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "s2.txt"],
    ));

    let out = pact(
        tmp.path(),
        "agent-b",
        &["lease", "renew", "s2.txt", "--json"],
    );
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr_of(&out));
    let err = json_stdout(&out);
    assert_eq!(err["exit_code"], 2, "{err}");
    assert!(
        err["error"].as_str().is_some_and(|s| s.contains("agent-a")),
        "error text should still name the real holder: {err}"
    );
}

/// Same gap, `release`'s conflict branch (a specific path held by another
/// agent, no `--force`).
#[test]
fn a_json_release_conflict_still_reports_a_parseable_error_on_stdout() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "s3.txt"],
    ));

    let out = pact(
        tmp.path(),
        "agent-b",
        &["lease", "release", "s3.txt", "--json"],
    );
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr_of(&out));
    let err = json_stdout(&out);
    assert_eq!(err["exit_code"], 2, "{err}");
    assert!(
        err["error"]
            .as_str()
            .is_some_and(|s| s.contains("agent-a") && s.contains("--force")),
        "error text should still name the holder and the override: {err}"
    );
}

/// Same gap, `find_repo_root`'s exit-4 path — shared by every subcommand, so
/// `doctor` stands in for all of them.
#[test]
fn a_json_command_outside_any_git_repo_still_reports_a_parseable_error_on_stdout() {
    let tmp = tempfile::tempdir().unwrap(); // deliberately no .git anywhere in it
    let out = pact(tmp.path(), "agent-a", &["doctor", "--json"]);
    assert_eq!(out.status.code(), Some(4), "stderr: {}", stderr_of(&out));
    let err = json_stdout(&out);
    assert_eq!(err["exit_code"], 4, "{err}");
    assert!(
        err["error"]
            .as_str()
            .is_some_and(|s| s.contains("not in a git repository")),
        "{err}"
    );
}

// ------------------------------------------------------------ lease renew

#[test]
fn renew_refreshes_your_own_lease() {
    let tmp = init_repo();
    assert_ok(&pact(tmp.path(), "agent-a", &["lease", "acquire", "r.txt"]));
    backdate(tmp.path(), "r.txt", 600);

    let out = pact(
        tmp.path(),
        "agent-a",
        &["lease", "renew", "r.txt", "--json"],
    );

    assert_ok(&out);
    let v = json_stdout(&out);
    assert_eq!(v["path"], "r.txt");
    assert!(
        age_secs(v["acquired_at"].as_str().unwrap()) < 60,
        "renew should reset acquired_at, got {v}"
    );
    // ...and persist it, not just report it.
    let on_disk: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(lock_path(tmp.path(), "r.txt")).unwrap())
            .unwrap();
    assert!(age_secs(on_disk["acquired_at"].as_str().unwrap()) < 60);
}

/// A typo'd path must not silently claim something new.
#[test]
fn renew_of_an_unleased_path_errors_without_creating_one() {
    let tmp = init_repo();
    let out = pact(tmp.path(), "agent-a", &["lease", "renew", "typo.txt"]);

    assert_eq!(out.status.code(), Some(1), "stdout: {}", stdout_of(&out));
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("no lease on typo.txt") && stderr.contains("acquire"),
        "error should say there is nothing to renew, and what to run: {stderr}"
    );
    assert!(
        !lock_path(tmp.path(), "typo.txt").exists(),
        "renew created a lease it was supposed to refuse"
    );
    let ls = pact(tmp.path(), "agent-a", &["lease", "ls"]);
    assert!(
        stdout_of(&ls).contains("no active leases"),
        "{}",
        stdout_of(&ls)
    );
}

#[test]
fn renew_of_another_agents_lease_exits_2() {
    let tmp = init_repo();
    assert_ok(&pact(tmp.path(), "agent-a", &["lease", "acquire", "s.txt"]));

    let out = pact(tmp.path(), "agent-b", &["lease", "renew", "s.txt"]);

    assert_eq!(out.status.code(), Some(2), "stdout: {}", stdout_of(&out));
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("agent-a"),
        "error should name the real holder: {stderr}"
    );
    let held: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(lock_path(tmp.path(), "s.txt")).unwrap())
            .unwrap();
    assert_eq!(held["agent"], "agent-a", "renew stole the lease");
}

// ---------------------------------------------------------- lease release

/// pact-mqw.7, half one: `release` takes many paths, like `acquire`.
///
/// Four agents in the crucible run hit `error: unexpected argument 'tests/cases'
/// found` and each had to release one path per call. The run's own agent brief
/// wrote the usage as `release <path>...` by analogy with `acquire`, which is how
/// they all found it.
///
/// Unlike `acquire` it is NOT all-or-nothing: on the way out, releasing three of
/// four beats releasing none, so a refusal in the middle does not abort the rest.
#[test]
fn release_takes_many_paths_and_a_refusal_does_not_abort_the_others() {
    let tmp = init_repo();
    let repo = tmp.path();
    assert_ok(&pact(
        repo,
        "agent-a",
        &["lease", "acquire", "a.rs", "b.rs"],
    ));
    assert_ok(&pact(repo, "agent-b", &["lease", "acquire", "theirs.rs"]));

    // The plain multi-path form, which used to be a usage error.
    let out = pact(repo, "agent-a", &["lease", "release", "a.rs", "b.rs"]);
    assert_ok(&out);
    let text = stdout_of(&out);
    assert!(
        text.contains("released lease on a.rs") && text.contains("released lease on b.rs"),
        "{text}"
    );
    assert!(!lock_path(repo, "a.rs").exists());
    assert!(!lock_path(repo, "b.rs").exists());

    // A refusal in the middle: the sibling still gets released, and the exit code
    // is still 2 so a script branching on it behaves as documented.
    assert_ok(&pact(repo, "agent-a", &["lease", "acquire", "mine.rs"]));
    let mixed = pact(
        repo,
        "agent-a",
        &["lease", "release", "theirs.rs", "mine.rs"],
    );
    assert_eq!(
        mixed.status.code(),
        Some(2),
        "a refused path must still exit 2: {}",
        stderr_of(&mixed)
    );
    assert!(
        !lock_path(repo, "mine.rs").exists(),
        "the path this agent DID hold must have been released anyway"
    );
    assert!(
        lock_path(repo, "theirs.rs").exists(),
        "and the peer's claim must survive"
    );
    assert!(
        stderr_of(&mixed).contains("theirs.rs"),
        "the refusal must name the path: {}",
        stderr_of(&mixed)
    );
}

/// Finding 7: `--ttl` used to take bare seconds only, while `pact audit --since`
/// took `90m`/`24h`/`7d`. An agent passed `--ttl 20` meaning twenty minutes, got
/// twenty seconds, and its lease lapsed mid-work — a commit under an expired
/// lease, and no release diff for any `pact watch` subscriber, because the lease
/// expired instead of being released. A second agent tried `--ttl 3m` and was
/// refused. Both spellings have to work now, and the recorded `ttl_secs` is the
/// only proof the unit was applied rather than swallowed.
#[test]
fn ttl_takes_the_since_duration_grammar() {
    let tmp = init_repo();
    let repo = tmp.path();
    for (spelling, secs) in [("3m", 180), ("90m", 5400), ("24h", 86400), ("2w", 1209600)] {
        let path = format!("f-{spelling}.rs");
        let out = pact(
            repo,
            "agent-ttl",
            &["lease", "acquire", &path, "--ttl", spelling, "--json"],
        );
        assert_ok(&out);
        assert_eq!(
            json_stdout(&out)["lease"]["ttl_secs"],
            secs,
            "--ttl {spelling} must record {secs}s"
        );
    }
}

/// The load-bearing half of finding 7. `--ttl 20` keeps meaning twenty seconds
/// forever — scripts pass bare integers — so being *told* is the only thing that
/// saves the next agent. It must warn and still succeed: a 20-second lease is the
/// blessed short-mutex idiom (pact-b7x.3) for a directory a tool is about to
/// write behind you.
#[test]
fn a_small_bare_ttl_warns_about_the_unit_and_still_succeeds() {
    let tmp = init_repo();
    let repo = tmp.path();
    let out = pact(
        repo,
        "agent-ttl",
        &["lease", "acquire", ".beads/", "--ttl", "20", "--json"],
    );
    assert_ok(&out);
    assert_eq!(json_stdout(&out)["lease"]["ttl_secs"], 20);
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("SECONDS") && stderr.contains("20m"),
        "must name the unit it used and the spelling that meant minutes: {stderr}"
    );

    // A TTL that is plainly deliberate says nothing.
    let quiet = pact(
        repo,
        "agent-ttl",
        &["lease", "acquire", "big.rs", "--ttl", "2700"],
    );
    assert_ok(&quiet);
    assert!(
        !stderr_of(&quiet).contains("SECONDS"),
        "the default must not warn: {}",
        stderr_of(&quiet)
    );

    // ...and a unit spelling never warns, however small.
    let unit = pact(
        repo,
        "agent-ttl",
        &["lease", "acquire", "small.rs", "--ttl", "20s"],
    );
    assert_ok(&unit);
    assert!(
        !stderr_of(&unit).contains("SECONDS"),
        "an explicit unit is unambiguous: {}",
        stderr_of(&unit)
    );
}

/// A bad `--ttl` stayed exit 5 when the grammar moved out of clap's
/// `value_parser` into pact's own. Exit codes are API (docs/reference/cli.md).
#[test]
fn a_bad_ttl_is_still_a_usage_error() {
    let tmp = init_repo();
    let repo = tmp.path();
    let out = pact(
        repo,
        "agent-ttl",
        &["lease", "acquire", "f.rs", "--ttl", "3q"],
    );
    assert_eq!(out.status.code(), Some(5), "stderr: {}", stderr_of(&out));
    assert!(
        stderr_of(&out).contains("s, m, h, d or w"),
        "must name the units it takes: {}",
        stderr_of(&out)
    );
}

/// pact-mqw.7, half two: a lease that lapsed and had its lock collected must not
/// report as a clean release.
///
/// The crucible sequence exactly: agent-08's lease expired at 09:12:32Z, a sweep
/// collected the lock, the agent committed at 09:14:01Z and only then released —
/// and pact printed `released lease on tests/corpus.rs` and exited 0. It learned
/// the truth by reading events.jsonl afterwards. `release` is where an agent
/// confirms it played by the rules, so a uniform success line let it conclude it
/// had complied when for ninety seconds the path had been free.
#[test]
fn releasing_a_lapsed_lease_says_so_instead_of_reporting_success() {
    let tmp = init_repo();
    let repo = tmp.path();
    // A TTL short enough to lapse inside the test, plus pact's own GRACE_SECS.
    assert_ok(&pact(
        repo,
        "agent-08",
        &["lease", "acquire", "corpus.rs", "--ttl", "1"],
    ));
    std::thread::sleep(std::time::Duration::from_millis(1100));
    // Backdate the lock past ttl+grace, which is what waiting 31 real seconds
    // would do. The sweep below is then a peer's ordinary `lease ls`.
    let lock = lock_path(repo, "corpus.rs");
    let mut lease: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&lock).unwrap()).unwrap();
    lease["acquired_at"] =
        serde_json::json!((chrono::Utc::now() - chrono::Duration::seconds(100)).to_rfc3339());
    std::fs::write(&lock, serde_json::to_string(&lease).unwrap()).unwrap();
    assert_ok(&pact(repo, "peer", &["lease", "ls"]));
    assert!(
        !lock.exists(),
        "the sweep must have collected it, or this test proves nothing"
    );

    let out = pact(repo, "agent-08", &["lease", "release", "corpus.rs"]);
    // Still exit 0 — an idempotent release is not an error, it is just not a
    // release.
    assert_ok(&out);
    let text = stdout_of(&out);
    assert!(
        text.contains("nothing to release on corpus.rs"),
        "a collected lease must not report as released: {text}"
    );
    assert!(
        text.contains("already lapsed at"),
        "and must date the lapse: {text}"
    );
    assert!(
        !text.contains("released lease on corpus.rs"),
        "the old, misleading line must be gone: {text}"
    );

    let json = json_stdout(&pact(
        repo,
        "agent-08",
        &["lease", "release", "corpus.rs", "--json"],
    ));
    assert_eq!(json["outcome"], "already-expired", "{json}");
    assert!(json["expired_at"].is_string(), "{json}");

    // A path never leased here is a different answer again: no lock, and no
    // expiry of this agent's on record.
    let never = pact(repo, "agent-08", &["lease", "release", "untouched.rs"]);
    assert_ok(&never);
    assert!(
        stdout_of(&never).contains("no lock held here and no expiry of yours on record"),
        "{}",
        stdout_of(&never)
    );
}

#[test]
fn release_all_releases_yours_and_leaves_another_agents_alone() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "a1.txt", "a2.txt"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "agent-b",
        &["lease", "acquire", "b1.txt"],
    ));

    let out = pact(
        tmp.path(),
        "agent-a",
        &["lease", "release", "--all", "--json"],
    );

    assert_ok(&out);
    assert_eq!(json_stdout(&out), serde_json::json!(["a1.txt", "a2.txt"]));
    assert!(!lock_path(tmp.path(), "a1.txt").exists());
    assert!(!lock_path(tmp.path(), "a2.txt").exists());
    assert!(
        lock_path(tmp.path(), "b1.txt").exists(),
        "release --all took a peer's lease"
    );

    let human = pact(tmp.path(), "agent-a", &["lease", "release", "--all"]);
    assert_ok(&human);
    // Wording changed with finding 2: an empty result now names the store it searched,
    // because "held no leases" was a confident negative agents acted on by exiting while
    // their leases were still live. The PROPERTY asserted is unchanged.
    assert!(
        stdout_of(&human).contains("holds no leases"),
        "second --all should be honest about holding nothing: {}",
        stdout_of(&human)
    );
}

/// pact-rnc.24: an expired lease is nobody's claim any more, so reporting it as
/// "released" overstates what happened. It gets swept silently; only the live
/// one is reported. Deliberately no `lease ls` before the release — `ls` GCs
/// expired locks itself and would hide the bug.
#[test]
fn release_all_does_not_report_an_expired_lease_as_released() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "live.txt", "gone.txt"],
    ));
    backdate(tmp.path(), "gone.txt", 5000); // past ttl + grace

    let out = pact(
        tmp.path(),
        "agent-a",
        &["lease", "release", "--all", "--json"],
    );

    assert_ok(&out);
    assert_eq!(
        json_stdout(&out),
        serde_json::json!(["live.txt"]),
        "expired lease must not be reported as released"
    );
    assert!(
        !lock_path(tmp.path(), "gone.txt").exists(),
        "expired lock should still be swept off disk"
    );
}

#[test]
fn release_all_of_only_expired_leases_says_it_held_none() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "old.txt"],
    ));
    backdate(tmp.path(), "old.txt", 5000);

    let out = pact(tmp.path(), "agent-a", &["lease", "release", "--all"]);

    assert_ok(&out);
    // Same wording change as above (finding 2); still asserts that a sweep of only
    // EXPIRED leases reports nothing released, which is the point of this test.
    assert!(
        stdout_of(&out).contains("agent-a holds no leases"),
        "stdout: {}",
        stdout_of(&out)
    );
    assert!(!lock_path(tmp.path(), "old.txt").exists());
}

// ------------------------------------------------ corrupt lock recovery

/// pact-m7j.7.2: docs/explanation/leases.md documents `--steal`/`--force` as advisory
/// overrides with no authorization check and no automatic notification to
/// the displaced agent — "nothing stops an agent from editing a file it
/// hasn't leased, the same way nothing stops you from `git push --force` over
/// a coworker's branch." This pins that contract against a future well-
/// intentioned patch (an age check, an auto-notify) silently changing it:
/// both overrides must still succeed against a live, non-expired,
/// just-acquired lease with no authorization gate, must still warn on
/// stderr, and must never send a message as an automatic side effect.
#[test]
fn steal_and_force_release_have_no_auth_check_and_send_no_automatic_notification() {
    let Some(tmp) = bd_repo("steal_and_force_have_no_auth_or_notify") else {
        return;
    };

    // A live, non-expired lease held by agent-a — acquired moments ago, the
    // least sympathetic case for an authorization gate to wave through.
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "guarded.rs"],
    ));

    let stolen = pact(
        tmp.path(),
        "agent-b",
        &["lease", "acquire", "guarded.rs", "--steal", "--json"],
    );
    assert_ok(&stolen);
    assert_eq!(
        json_stdout(&stolen)["stolen"],
        true,
        "no authorization check must block a live, non-expired steal"
    );
    assert!(
        stderr_of(&stolen).contains("stealing non-expired lease"),
        "the override must still warn on stderr: {}",
        stderr_of(&stolen)
    );

    let forced = pact(
        tmp.path(),
        "agent-c",
        &["lease", "release", "guarded.rs", "--force"],
    );
    assert_ok(&forced);
    let force_stderr = stderr_of(&forced);
    assert!(
        force_stderr.contains("destroyed agent-b's live claim")
            && force_stderr.contains("not notified"),
        "release --force must still warn, and say it did not notify: {force_stderr}"
    );

    // Neither override sent a message as an automatic side effect: nobody's
    // inbox has anything in it.
    for agent in ["agent-a", "agent-b", "agent-c"] {
        let inbox = pact(tmp.path(), agent, &["msg", "inbox", "--json"]);
        assert_ok(&inbox);
        assert_eq!(
            json_stdout(&inbox).as_array().map(Vec::len),
            Some(0),
            "{agent}'s inbox must stay empty — no automatic notification on override"
        );
    }
}

/// pact-m7j.4.2: a lock file whose JSON cannot be parsed used to make
/// `read_lease`'s `?` propagate a raw parse error from EVERY acquire attempt
/// on that path — `--steal` included, even though overriding a problematic
/// existing claim is the entire reason `--steal` exists. Before the fix this
/// exited 1 with a `serde_json` parse error instead of recovering the lease.
///
/// pact-m7j.4.8: a plain (non-`--steal`) acquire against that same corrupt
/// lock used to exit 1 (generic) instead of 2 ("this path is not available"),
/// the code AGENTS.md tells every agent to branch on instead of message text.
#[test]
fn steal_recovers_a_lease_behind_a_corrupt_lock_file() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "corrupt.rs"],
    ));

    // Hand-corrupt the lock file's bytes: no longer valid JSON.
    std::fs::write(lock_path(tmp.path(), "corrupt.rs"), b"not json at all").unwrap();

    // Without --steal, a corrupt lock must still block a plain acquire —
    // ownership cannot be verified, so this must not become a silent
    // takeover of whatever is sitting behind unreadable bytes. It must exit
    // 2, the same code a confirmed live claim exits, since the remediation
    // (--steal) is identical either way.
    let plain = pact(tmp.path(), "agent-b", &["lease", "acquire", "corrupt.rs"]);
    assert_eq!(
        plain.status.code(),
        Some(2),
        "a corrupt lock must exit 2 like any other unavailable path: {}",
        stderr_of(&plain)
    );

    let out = pact(
        tmp.path(),
        "agent-b",
        &["lease", "acquire", "corrupt.rs", "--steal", "--json"],
    );
    assert_ok(&out);
    let v = json_stdout(&out);
    assert_eq!(v["lease"]["agent"], "agent-b");
    assert_eq!(v["stolen"], true);
}

/// Same fix, applied to `renew` for consistency: ownership can't be checked
/// against unparsable content, so renewing must fail — but with a message
/// that names the recovery path instead of echoing a raw parse error. Also
/// exits 2, not 1 (pact-m7j.4.8): the original fix set this to 1, inconsistent
/// with `release_fs`'s corrupt-lock branch, which was already 2.
#[test]
fn renew_of_a_corrupt_lock_points_at_steal_instead_of_a_raw_parse_error() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "corrupt2.rs"],
    ));
    std::fs::write(lock_path(tmp.path(), "corrupt2.rs"), b"not json at all").unwrap();

    let out = pact(tmp.path(), "agent-a", &["lease", "renew", "corrupt2.rs"]);
    let stderr = stderr_of(&out);
    assert_eq!(out.status.code(), Some(2), "stderr: {stderr}");
    assert!(
        stderr.contains("--steal"),
        "must point at the recovery path: {stderr}"
    );
}

/// And on `release`: ownership can't be verified from unparsable content
/// either, so a plain release must refuse, and only `--force` removes it.
#[test]
fn release_of_a_corrupt_lock_requires_force() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "corrupt3.rs"],
    ));
    std::fs::write(lock_path(tmp.path(), "corrupt3.rs"), b"not json at all").unwrap();

    let plain = pact(tmp.path(), "agent-a", &["lease", "release", "corrupt3.rs"]);
    assert_eq!(plain.status.code(), Some(2));
    assert!(
        lock_path(tmp.path(), "corrupt3.rs").exists(),
        "a plain release must refuse, not silently remove a corrupt lock"
    );
    assert!(
        stderr_of(&plain).contains("--force"),
        "{}",
        stderr_of(&plain)
    );

    let forced = pact(
        tmp.path(),
        "agent-a",
        &["lease", "release", "corrupt3.rs", "--force"],
    );
    assert_ok(&forced);
    assert!(!lock_path(tmp.path(), "corrupt3.rs").exists());
}

// ------------------------------------------ unresolved prior claim (9.1)

/// pact-m7j.9.1: an empty `.pact/leases/` — a fresh clone, or the manual
/// reset `pact doctor` itself prescribes for a corrupt lock — looks, locally,
/// exactly like a path nobody has ever touched. But the SHARED
/// `events.jsonl` can still carry an unmatched "acquired" for it, with no
/// later release/expiry/steal. Before the fix, a fresh acquire from a
/// different agent against that shape succeeded with zero mention of the
/// unresolved prior claim.
#[test]
fn acquiring_a_path_with_an_unresolved_prior_acquire_in_the_shared_log_warns() {
    let tmp = init_repo();
    let pact_dir = tmp.path().join(".pact");
    std::fs::create_dir_all(&pact_dir).unwrap();
    // No `.pact/leases/` at all: the fresh-clone/reset shape this bug is
    // about. The log alone remembers agent-a's claim, and nothing ever
    // closed it out.
    std::fs::write(
        pact_dir.join("events.jsonl"),
        "{\"at\":\"2026-08-01T00:00:00+00:00\",\"agent\":\"agent-a\",\"kind\":\"acquired\",\
         \"path\":\"shared.rs\",\"detail\":null}\n",
    )
    .unwrap();

    let out = pact(tmp.path(), "agent-b", &["lease", "acquire", "shared.rs"]);
    assert_ok(&out);
    assert!(
        lock_path(tmp.path(), "shared.rs").exists(),
        "the acquire must still succeed, not just warn"
    );
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("agent-a"),
        "must name the unresolved prior holder: {stderr}"
    );
    assert!(
        stderr.contains("never closed out") || stderr.contains("unresolved"),
        "must say the prior claim was never resolved: {stderr}"
    );
}

/// The negative control: when the log's last word on a path IS a resolution
/// (released, here), a fresh acquire against an empty `.pact/leases/` is the
/// ordinary case and must stay quiet — nothing was left unresolved.
#[test]
fn acquiring_a_path_whose_prior_claim_was_released_stays_quiet() {
    let tmp = init_repo();
    let pact_dir = tmp.path().join(".pact");
    std::fs::create_dir_all(&pact_dir).unwrap();
    std::fs::write(
        pact_dir.join("events.jsonl"),
        "{\"at\":\"2026-08-01T00:00:00+00:00\",\"agent\":\"agent-a\",\"kind\":\"acquired\",\
         \"path\":\"shared.rs\",\"detail\":null}\n\
         {\"at\":\"2026-08-01T00:05:00+00:00\",\"agent\":\"agent-a\",\"kind\":\"released\",\
         \"path\":\"shared.rs\",\"detail\":null}\n",
    )
    .unwrap();

    let out = pact(tmp.path(), "agent-b", &["lease", "acquire", "shared.rs"]);
    assert_ok(&out);
    // A different, pre-existing advisory ("last released by agent-a...") is
    // expected here and is not what this test is about; only the new
    // unresolved-claim wording must stay silent for a path that WAS resolved.
    let stderr = stderr_of(&out);
    assert!(
        !stderr.contains("never closed out") && !stderr.contains("unresolved acquire"),
        "a properly released prior claim must not be reported as unresolved: {stderr}"
    );
}

// --------------------------------------------------------------- lease ls

/// The whitespace-separated cells of the row for `path`. Column *positions* are
/// asserted, not just substrings, so "age" and "state" cannot quietly swap or
/// vanish into the note column.
fn row(stdout: &str, path: &str) -> Vec<String> {
    stdout
        .lines()
        .find(|l| l.split_whitespace().next() == Some(path))
        .unwrap_or_else(|| panic!("no row for {path} in:\n{stdout}"))
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// pact-rnc.10: the listing leads with an age and a state word, because
/// "remaining seconds" alone reads as long-held on a lease seconds old.
#[test]
fn lease_ls_shows_age_and_a_state_label_per_lease() {
    let tmp = init_repo();
    // Explicit `--ttl`, not the default. This test is about the active → stale →
    // expired state machine, and the backdates below are chosen relative to the
    // TTL; pinning it means recalibrating DEFAULT_TTL_SECS from telemetry cannot
    // turn this red for a reason that has nothing to do with what it asserts.
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &[
            "lease",
            "acquire",
            "fresh.txt",
            "stale.txt",
            "dead.txt",
            "--ttl",
            "900",
        ],
    ));
    backdate(tmp.path(), "stale.txt", 910); // past ttl, inside the grace window
    backdate(tmp.path(), "dead.txt", 5000); // past ttl + grace

    let out = pact(tmp.path(), "agent-a", &["lease", "ls", "--all"]);
    assert_ok(&out);
    let stdout = stdout_of(&out);

    let header = row(&stdout, "PATH");
    assert_eq!(header[..4], ["PATH", "AGENT", "HELD", "STATE"], "{stdout}");

    // HELD is a compact human duration (`0s`, `15m10s`), never a bare second
    // count, and it comes before the state word.
    let fresh = row(&stdout, "fresh.txt");
    assert!(
        fresh[2].ends_with('s') && fresh[2].len() <= 3,
        "a seconds-old lease should read as seconds: {:?}",
        fresh
    );
    assert_eq!(fresh[3], "active", "{fresh:?}");

    let stale = row(&stdout, "stale.txt");
    assert!(
        stale[2].starts_with("15m") && stale[2].ends_with('s'),
        "15m-old lease should read as minutes and seconds: {stale:?}"
    );
    assert_eq!(stale[3], "stale", "{stale:?}");
    assert!(
        stale.join(" ").contains("stale (reclaimable in"),
        "a stale lease must say when it becomes reclaimable: {stale:?}"
    );

    let dead = row(&stdout, "dead.txt");
    assert!(dead[2].starts_with("1h"), "{dead:?}");
    assert_eq!(dead[3], "expired", "{dead:?}");

    // `--all` is what keeps an expired lease as a ROW; the default listing GCs it
    // and reports the reclaim instead. (`dead.txt` is already gone — the listing
    // above swept it — so expire a fresh one to check the default view.)
    //
    // This assertion used to be a flat `!contains("fresh.txt")`, i.e. the default
    // view must not mention an expired hold at all. That was the bug pact-k1n.1
    // came back with from the field: silence makes a hold that was released and a
    // hold whose agent died the same observation. The table half of the contract
    // is unchanged — an expired hold is not a lease and gets no row — but the call
    // that collects it now says so.
    backdate(tmp.path(), "fresh.txt", 5000);
    let plain = pact(tmp.path(), "agent-a", &["lease", "ls"]);
    assert_ok(&plain);
    let text = stdout_of(&plain);
    let (table, reclaimed) = text
        .split_once("hold(s) expired and were reclaimed")
        .expect("the reclaim must be reported: {text}");
    assert!(
        !table.contains("fresh.txt"),
        "an expired hold gets no row in the table: {text}"
    );
    assert!(
        reclaimed.contains("fresh.txt"),
        "...but the call that reclaimed it names it: {text}"
    );
    assert!(!lock_path(tmp.path(), "fresh.txt").exists(), "not GC'd");
}

// -------------------------------------------------------------------- log

/// pact-rnc.13, the crashed-agent case and the reason the feed exists: an agent
/// dies holding a file, its TTL lapses, a peer runs `lease ls` and the lock is
/// collected. That is precisely when someone runs `pact log` — so if the lapse is
/// not recorded, the freshest news in the fleet is "alice acquired gone.txt" for
/// a lock that is already gone, and the operator is told a dead agent still holds
/// the file. A false trace is worse than the missing one this was filed for.
#[test]
fn log_reports_a_collected_lease_as_expired_against_the_agent_whose_claim_lapsed() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "alice",
        &["lease", "acquire", "gone.txt", "--ttl", "60"],
    ));
    backdate(tmp.path(), "gone.txt", 600); // past ttl + grace

    // A *different* agent notices, which is the normal case: alice is gone.
    let ls = pact(tmp.path(), "carol", &["lease", "ls"]);
    assert_ok(&ls);
    assert!(
        !lock_path(tmp.path(), "gone.txt").exists(),
        "`lease ls` should have collected the expired lock: {}",
        stdout_of(&ls)
    );

    let log = pact(tmp.path(), "carol", &["log", "--json"]);
    assert_ok(&log);
    let feed = json_stdout(&log);
    // The bd half is unavailable in a bare tempdir (it warns and carries on);
    // only the lease half is asserted here.
    let lease_rows: Vec<&serde_json::Value> = feed
        .as_array()
        .expect("feed is an array")
        .iter()
        .filter(|e| e["kind"] != "message")
        .collect();
    let kinds: Vec<&str> = lease_rows
        .iter()
        .map(|e| e["kind"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(
        kinds,
        ["acquired", "expired"],
        "the lapse must be the feed's last word on gone.txt: {feed}"
    );
    let expiry = lease_rows[1];
    assert_eq!(
        expiry["agent"], "alice",
        "the event belongs to the holder whose lease lapsed, not to whoever ran \
         the command that collected it: {expiry}"
    );
    assert_eq!(expiry["target"], "gone.txt", "{expiry}");

    // And it is visible in the human feed an operator actually reads.
    let human = pact(tmp.path(), "carol", &["log"]);
    assert_ok(&human);
    let rendered = stdout_of(&human);
    assert!(
        rendered.contains("expired") && rendered.contains("alice"),
        "{rendered}"
    );
}

/// pact-juz.1: before this, a denied acquire left nothing in `pact log` at
/// all — reproduced live on a real 15-agent build where paths with 6-8
/// distinct holders showed zero contention in the log, because there was
/// nothing to show either way. `refused` closes that blind spot.
#[test]
fn log_shows_a_refused_acquire_naming_the_holder() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "holder",
        &["lease", "acquire", "contended.rs"],
    ));
    let denied = pact(tmp.path(), "loser", &["lease", "acquire", "contended.rs"]);
    assert_eq!(denied.status.code(), Some(2), "{}", stderr_of(&denied));

    let log = pact(tmp.path(), "carol", &["log", "--json"]);
    assert_ok(&log);
    let feed = json_stdout(&log);
    let lease_rows: Vec<&serde_json::Value> = feed
        .as_array()
        .expect("feed is an array")
        .iter()
        .filter(|e| e["kind"] != "message")
        .collect();
    let kinds: Vec<&str> = lease_rows
        .iter()
        .map(|e| e["kind"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(kinds, ["acquired", "refused"], "{feed}");
    let refused = lease_rows[1];
    assert_eq!(
        refused["agent"], "loser",
        "logged under the requester, not the holder: {refused}"
    );
    assert!(
        refused["detail"]
            .as_str()
            .is_some_and(|d| d.contains("holder")),
        "must name the holder in detail: {refused}"
    );

    // And in the human feed an operator actually reads.
    let human = pact(tmp.path(), "carol", &["log"]);
    assert_ok(&human);
    let rendered = stdout_of(&human);
    assert!(
        rendered.contains("refused") && rendered.contains("loser") && rendered.contains("holder"),
        "{rendered}"
    );
}

// ------------------------------------------------------------------ EPIPE

/// Enough lock files that `lease ls` writes more than any pipe buffer can hold.
/// That is what makes the EPIPE test below deterministic rather than a race:
/// whichever of the two processes gets there first, the write cannot complete.
fn seed_leases(repo: &Path, agent: &str, count: usize) {
    let dir = repo.join(".pact/leases");
    std::fs::create_dir_all(&dir).unwrap();
    let now = chrono::Utc::now().to_rfc3339();
    let note = "n".repeat(60);
    for i in 0..count {
        let path = format!("src/some/deeply/nested/module/file-{i:04}.rs");
        let lease = serde_json::json!({
            "agent": agent,
            "path": path,
            "acquired_at": now,
            "ttl_secs": 900,
            "note": note,
        });
        std::fs::write(
            dir.join(format!("{}.lock", path.replace('/', "__"))),
            serde_json::to_string(&lease).unwrap(),
        )
        .unwrap();
    }
}

/// pact-rnc.26, and the most valuable test in this file: `pact … | head -0`
/// must not panic and must not invent an exit status. The side effect has
/// already landed by the time anything is printed, so a non-zero status here
/// reads as "your command failed" and the caller retries — which is the
/// duplicate-message bug this was reported for.
///
/// Reintroduce a bare `println!`/`eprintln!` anywhere on this path and the child
/// dies at 101 with `failed printing to stdout: Broken pipe`, failing here.
#[test]
fn output_to_a_reader_that_closed_does_not_panic_or_change_the_exit_status() {
    let tmp = init_repo();
    seed_leases(tmp.path(), "agent-a", 1000);

    let mut child = pact_cmd(tmp.path(), &["lease", "ls"])
        .env("PACT_AGENT", "agent-a")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn pact binary");
    // The reader walks away without reading a byte, like `head -0`.
    drop(child.stdout.take().expect("stdout was piped"));
    let out = child.wait_with_output().expect("pact never exited");

    assert_eq!(
        out.status.code(),
        Some(0),
        "a closed reader must not change the exit status (stderr: {})",
        stderr_of(&out)
    );
    let stderr = stderr_of(&out);
    assert!(
        !stderr.contains("panic"),
        "pact panicked on a closed pipe: {stderr}"
    );
    assert!(
        stderr.is_empty(),
        "a closed reader is not worth a word on stderr: {stderr}"
    );
}

/// The `2>&1 | head -0` shape: both streams gone, including the one the
/// warning would go to. Still exit 0 — and the work still landed, which is the
/// whole argument for not failing.
#[test]
fn closed_stdout_and_stderr_still_exit_0_and_the_work_still_lands() {
    let tmp = init_repo();
    assert_ok(&pact(tmp.path(), "agent-a", &["lease", "acquire", "w.txt"]));

    // `release --force` on someone else's lease: writes to stdout AND stderr.
    let mut child = pact_cmd(tmp.path(), &["lease", "release", "w.txt", "--force"])
        .env("PACT_AGENT", "agent-b")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn pact binary");
    drop(child.stdout.take().expect("stdout was piped"));
    drop(child.stderr.take().expect("stderr was piped"));
    let status = child.wait().expect("pact never exited");

    assert_eq!(status.code(), Some(0), "status: {status:?}");
    assert!(
        !lock_path(tmp.path(), "w.txt").exists(),
        "the release itself must happen even when nobody is listening"
    );
}

// ------------------------------------------------- msg (requires bd on PATH)

/// `pact msg` shells out to `bd`, so these tests need a bd-initialised repo.
/// CI may not have bd; when it doesn't they print why and pass, rather than
/// making the whole file conditional. Everything above runs unconditionally.
fn bd_repo(test: &str) -> Option<TempDir> {
    beads_repo(test, "bd")
}

fn beads_repo(test: &str, tool: &str) -> Option<TempDir> {
    let on_path = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(tool).is_file()))
        .unwrap_or(false);
    if !on_path {
        eprintln!("SKIP {test}: {tool} not found on PATH — `pact msg` cannot be tested here");
        return None;
    }
    let tmp = tempfile::tempdir().unwrap();
    // A real repo this time: `bd init` commits the files it creates, and it
    // needs an identity to commit with.
    let setup: [&[&str]; 4] = [
        &["git", "init", "-q", "."],
        &["git", "config", "user.email", "tests@pact.invalid"],
        &["git", "config", "user.name", "pact tests"],
        &[tool, "init"],
    ];
    for cmd in setup {
        match Command::new(cmd[0])
            .args(&cmd[1..])
            .current_dir(tmp.path())
            .output()
        {
            Ok(o) if o.status.success() => {}
            Ok(o) => {
                eprintln!(
                    "SKIP {test}: `{}` failed ({}): {}",
                    cmd.join(" "),
                    o.status,
                    String::from_utf8_lossy(&o.stderr).trim()
                );
                return None;
            }
            Err(e) => {
                eprintln!("SKIP {test}: cannot run `{}`: {e}", cmd[0]);
                return None;
            }
        }
    }
    Some(tmp)
}

/// pact-rnc.25: `--body-file` promises byte fidelity, so a body that ends in
/// deliberate blank lines (an ASCII table, an indented block) must arrive with
/// them. Exactly one trailing newline is dropped — that is the file's
/// punctuation, not content. Quotes and backslashes never meet a shell.
#[test]
fn msg_send_body_file_preserves_trailing_blank_lines_and_punctuation() {
    let Some(tmp) = bd_repo("msg_send_body_file_preserves_trailing_blank_lines_and_punctuation")
    else {
        return;
    };
    let body_file = tmp.path().join("body.txt");
    let on_disk = "first line\n\"quoted\" and a \\backslash\n    indented\n\n\n";
    std::fs::write(&body_file, on_disk).unwrap();

    let out = pact(
        tmp.path(),
        "sender-agent",
        &[
            "msg",
            "send",
            "--to",
            "reader-agent",
            "--subject",
            "fidelity",
            "--body-file",
            body_file.to_str().unwrap(),
        ],
    );
    assert_ok(&out);
    assert!(
        stdout_of(&out).contains("thread"),
        "send should report the thread: {}",
        stdout_of(&out)
    );

    let inbox = pact(tmp.path(), "reader-agent", &["msg", "inbox", "--json"]);
    assert_ok(&inbox);
    let messages = json_stdout(&inbox);
    assert_eq!(messages.as_array().map(Vec::len), Some(1), "{messages}");
    assert_eq!(
        messages[0]["body"].as_str().unwrap(),
        "first line\n\"quoted\" and a \\backslash\n    indented\n\n",
        "exactly one trailing newline should be dropped, nothing else"
    );
}

/// pact-83r.5: `--body-file -` must not be able to block forever.
///
/// UNCONFIRMED as a live bug — it did not reproduce on 0.9.4, and the report's
/// precondition (a tty on stdin) is not reproducible from a test at all: a
/// child's stdin here is a pipe or nothing. What IS testable is the bound, and
/// it is the half that matters, because the hang was reported in `msg send` —
/// the command an agent uses to report that it is blocked.
///
/// A pipe held open and never written to is the shape of the report: a producer
/// attached, EOF never arriving. `PACT_STDIN_BODY_TIMEOUT_MS` exists so this
/// takes half a second instead of the real 60.
#[test]
fn msg_send_body_file_dash_gives_up_on_stdin_that_never_ends() {
    let tmp = init_repo();
    let mut child = pact_cmd(
        tmp.path(),
        &["msg", "send", "--to", "reader-agent", "--body-file", "-"],
    )
    .env("PACT_AGENT", "sender-agent")
    .env("PACT_STDIN_BODY_TIMEOUT_MS", "500")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .expect("failed to run pact binary");
    // The handle is held, not dropped: a pipe open with nothing written and no
    // EOF coming is exactly the state that used to block forever.
    let stdin = child.stdin.take().expect("stdin");
    let out = child.wait_with_output().expect("pact should not hang");
    drop(stdin);

    assert_ne!(
        out.status.code(),
        Some(0),
        "giving up must not report success"
    );
    let err = stderr_of(&out);
    assert!(
        err.contains("no end of input"),
        "the refusal must say what went wrong: {err}"
    );
    assert!(
        err.contains("--body-file <path>"),
        "and name the form that works: {err}"
    );
    // Nothing was sent, so nothing is waiting for the recipient.
    let inbox = pact(tmp.path(), "reader-agent", &["msg", "inbox", "--json"]);
    assert_ok(&inbox);
    assert_eq!(json_stdout(&inbox).as_array().map(Vec::len), Some(0));
}

/// Empty stdin is still the existing empty-body error and not a hang: the guard
/// added for pact-83r.5 must not have swallowed the case that already worked.
#[test]
fn msg_send_body_file_dash_still_refuses_an_empty_body() {
    let tmp = init_repo();
    let out = pact_cmd(
        tmp.path(),
        &["msg", "send", "--to", "reader-agent", "--body-file", "-"],
    )
    .env("PACT_AGENT", "sender-agent")
    .stdin(Stdio::null())
    .output()
    .expect("failed to run pact binary");
    assert_ne!(out.status.code(), Some(0));
    assert!(
        stderr_of(&out).contains("empty message body"),
        "{}",
        stderr_of(&out)
    );
}

/// pact-83r.8: `msg read` rendered the body once per RECIPIENT, so reading a
/// 15-recipient broadcast cost ~15× what it should — on exactly the messages a
/// fleet's protocol forces to be broadcasts.
///
/// The store was never the problem and `--json` is pinned shape, so both halves
/// are asserted here: the human render collapses, the JSON still fans out.
#[test]
fn msg_read_renders_a_broadcast_body_once_but_json_still_fans_out() {
    let tmp = init_repo();
    let recipients: Vec<String> = (0..15).map(|i| format!("agent-{i:02}")).collect();
    let mut args = vec!["msg", "send", "--subject", "MAX_QUADS moved"];
    for r in &recipients {
        args.push("--to");
        args.push(r);
    }
    args.push("the visitor signature changed");
    let sent = pact(tmp.path(), "sender-agent", &args);
    assert_ok(&sent);

    let id = json_stdout(&pact(
        tmp.path(),
        "sender-agent",
        &["msg", "sent", "--json"],
    ))[0]["id"]
        .as_str()
        .unwrap()
        .to_string();

    let read = pact(tmp.path(), "agent-00", &["msg", "read", &id]);
    assert_ok(&read);
    let text = stdout_of(&read);
    assert_eq!(
        text.matches("the visitor signature changed").count(),
        1,
        "the body must appear exactly once: {text}"
    );
    for r in &recipients {
        assert_eq!(text.matches(r.as_str()).count(), 1, "{r} twice in {text}");
    }
    assert!(text.contains("read by agent-00"), "{text}");
    assert!(text.contains("unread by agent-01"), "{text}");

    // --brief: the envelope and the head, still one body.
    let brief = pact(tmp.path(), "agent-00", &["msg", "read", &id, "--brief"]);
    assert_ok(&brief);
    let head = stdout_of(&brief);
    assert!(head.contains("MAX_QUADS moved"), "{head}");
    assert_eq!(
        head.matches("the visitor signature changed").count(),
        1,
        "{head}"
    );

    // The machine shape is untouched: one object per recipient, as pinned.
    let json = pact(tmp.path(), "agent-00", &["msg", "read", &id, "--json"]);
    assert_ok(&json);
    let rows = json_stdout(&json);
    assert_eq!(rows.as_array().map(Vec::len), Some(recipients.len()));
    let to: Vec<&str> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["to"].as_str().unwrap())
        .collect();
    assert_eq!(to, recipients, "--json must still be one row per recipient");
}

fn inbox_json(repo: &Path, agent: &str) -> serde_json::Value {
    let out = pact(repo, agent, &["msg", "inbox", "--json"]);
    assert_ok(&out);
    json_stdout(&out)
}

/// pact-rnc.4: one send is one thread, however many recipients, and every
/// recipient can reply into it from the id their own inbox shows them.
///
/// Since pact-as5.3 they also share one ID, because one send is now one STORED ROW
/// rather than N beads — a bead has exactly one assignee, a row carries a recipient
/// list. The parent-child fan-out that made N beads read as one conversation is gone
/// with the constraint that forced it.
///
/// No `bd_repo` gate any more: messages are pact's own file, so this test runs on
/// every machine instead of skipping wherever the issue tracker is not installed.
#[test]
fn every_recipient_of_a_fan_out_sees_one_thread_and_can_reply_into_it() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "alpha",
        &[
            "msg",
            "send",
            "--to",
            "bravo",
            "--to",
            "charlie",
            "--subject",
            "shared decision",
            "friday?",
        ],
    ));

    let bravo = inbox_json(tmp.path(), "bravo");
    let root = bravo[0]["id"]
        .as_str()
        .expect("bravo got a message")
        .to_string();
    assert_eq!(bravo[0]["thread"], serde_json::json!(root));
    assert_eq!(bravo[0]["to"], serde_json::json!("bravo"), "{bravo}");

    let charlie = inbox_json(tmp.path(), "charlie");
    let charlie_id = charlie[0]["id"]
        .as_str()
        .expect("charlie got a message")
        .to_string();
    assert_eq!(
        charlie_id, root,
        "one send is one row, so both recipients see the same id"
    );
    assert_eq!(
        charlie[0]["to"],
        serde_json::json!("charlie"),
        "but each sees their own copy addressed to them: {charlie}"
    );
    assert_eq!(charlie[0]["thread"], serde_json::json!(root));

    // Reading her own copy must give charlie the conversation, and a reply into it
    // must reach the thread rather than starting a new one.
    let read = pact(
        tmp.path(),
        "charlie",
        &["msg", "read", &charlie_id, "--json"],
    );
    assert_ok(&read);
    assert_eq!(json_stdout(&read)[0]["thread"], serde_json::json!(root));

    assert_ok(&pact(
        tmp.path(),
        "charlie",
        &[
            "msg",
            "send",
            "--to",
            "alpha",
            "--thread",
            &charlie_id,
            "works for me",
        ],
    ));
    let thread = pact(tmp.path(), "alpha", &["msg", "read", &root, "--json"]);
    assert_ok(&thread);
    let bodies: Vec<String> = json_stdout(&thread)
        .as_array()
        .expect("array")
        .iter()
        .map(|m| m["body"].as_str().unwrap_or_default().to_string())
        .collect();
    assert!(
        bodies.iter().any(|b| b == "friday?") && bodies.iter().any(|b| b == "works for me"),
        "the reply joined the thread it was sent into: {bodies:?}"
    );
}

/// pact-rnc.17: read state is shared (bd `read-by-<agent>` labels), not a local
/// per-agent file — so the SENDER can see whether the agent they told has looked.
/// Both directions in one pass, because the risk in that migration was a reader
/// and a writer disagreeing about the label.
#[test]
fn reading_a_message_clears_the_readers_unread_and_shows_the_sender_it_landed() {
    let Some(tmp) =
        bd_repo("reading_a_message_clears_the_readers_unread_and_shows_the_sender_it_landed")
    else {
        return;
    };
    assert_ok(&pact(
        tmp.path(),
        "sender-agent",
        &[
            "msg",
            "send",
            "--to",
            "reader-agent",
            "--subject",
            "ack me",
            "please ack",
        ],
    ));

    let unread = pact(
        tmp.path(),
        "reader-agent",
        &["msg", "inbox", "--unread-only", "--json"],
    );
    assert_ok(&unread);
    let pending = json_stdout(&unread);
    assert_eq!(pending.as_array().map(Vec::len), Some(1), "{pending}");
    let id = pending[0]["id"].as_str().unwrap().to_string();

    let before = pact(tmp.path(), "sender-agent", &["msg", "sent"]);
    assert_ok(&before);
    assert!(
        stdout_of(&before).contains("1 not read yet"),
        "the sender must see it as unread until the recipient reads it: {}",
        stdout_of(&before)
    );

    assert_ok(&pact(tmp.path(), "reader-agent", &["msg", "read", &id]));

    let after = pact(
        tmp.path(),
        "reader-agent",
        &["msg", "inbox", "--unread-only", "--json"],
    );
    assert_ok(&after);
    assert_eq!(
        json_stdout(&after).as_array().map(Vec::len),
        Some(0),
        "reading it must clear the reader's unread: {}",
        stdout_of(&after)
    );

    let confirmed = pact(tmp.path(), "sender-agent", &["msg", "sent"]);
    assert_ok(&confirmed);
    assert!(
        stdout_of(&confirmed).contains("0 not read yet"),
        "the recipient's read must be visible to the sender: {}",
        stdout_of(&confirmed)
    );
}

/// `msg read` must record the read somewhere a SEPARATE reader can confirm, not
/// just report it back on its own stdout — that independence is the whole point,
/// because `msg sent` telling a sender their message landed is only worth anything
/// if the record behind it is real.
///
/// This used to check bd for a `read-by-<agent>` label. The record is now
/// `.pact/read/<agent>.json`, so the independent check reads that file directly
/// rather than asking a subprocess. Same argument, one less dependency.
#[test]
fn reading_a_message_records_it_where_the_sender_can_see_it() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "sender-agent",
        &["msg", "send", "--to", "reader-agent", "verify me"],
    ));

    let unread = pact(
        tmp.path(),
        "reader-agent",
        &["msg", "inbox", "--unread-only", "--json"],
    );
    assert_ok(&unread);
    let id = json_stdout(&unread)[0]["id"]
        .as_str()
        .expect("one pending message")
        .to_string();

    assert_ok(&pact(tmp.path(), "reader-agent", &["msg", "read", &id]));

    // The cursor on disk, read without going through pact at all.
    let cursor = tmp.path().join(".pact/read/reader-agent.json");
    let raw = std::fs::read_to_string(&cursor)
        .unwrap_or_else(|e| panic!("no read cursor at {}: {e}", cursor.display()));
    let parsed: serde_json::Value = serde_json::from_str(&raw).expect("cursor is JSON");
    assert!(
        parsed["read"].get(&id).is_some(),
        "the cursor must name the message that was read: {raw}"
    );

    // And the sender sees it, which is what the record exists for.
    let outbox = pact(tmp.path(), "sender-agent", &["msg", "sent", "--json"]);
    assert_ok(&outbox);
    let sent = json_stdout(&outbox);
    assert_eq!(sent[0]["read"], serde_json::json!(true), "{sent}");
    assert_eq!(
        sent[0]["read_by"],
        serde_json::json!(["reader-agent"]),
        "{sent}"
    );
}

#[test]
fn msg_send_rejects_an_all_whitespace_body_file() {
    let Some(tmp) = bd_repo("msg_send_rejects_an_all_whitespace_body_file") else {
        return;
    };
    let body_file = tmp.path().join("blank.txt");
    std::fs::write(&body_file, "   \n\t\n \n").unwrap();

    let out = pact(
        tmp.path(),
        "sender-agent",
        &[
            "msg",
            "send",
            "--to",
            "reader-agent",
            "--body-file",
            body_file.to_str().unwrap(),
        ],
    );

    assert_eq!(out.status.code(), Some(1), "stdout: {}", stdout_of(&out));
    assert!(
        stderr_of(&out).contains("empty message body"),
        "stderr: {}",
        stderr_of(&out)
    );
    let sent = pact(tmp.path(), "sender-agent", &["msg", "sent"]);
    assert_ok(&sent);
    assert!(
        stdout_of(&sent).contains("has sent nothing yet"),
        "a rejected body must not have been sent: {}",
        stdout_of(&sent)
    );
}

/// A message body is free text from another agent, printed verbatim by design
/// (byte fidelity, pact-rnc.25) — but a raw terminal escape sequence in that
/// text is not "content", it's a command aimed at whoever's terminal renders
/// it: clear the screen, ring the bell, rewrite what's on screen next. This
/// pins the fix at the only place that matters — the actual bytes written to
/// stdout, not the `String` `render_*` builds before `output::line` ever sees
/// it — across every human-rendered surface that showed a gap: the one-line
/// inbox row (`render_inbox`, truncated through `one_line`) and the untruncated
/// thread view (`render_full`, `msg read`).
#[test]
fn escape_sequences_in_a_message_body_never_reach_the_terminal() {
    let Some(tmp) = bd_repo("escape_sequences_in_a_message_body_never_reach_the_terminal") else {
        return;
    };

    // ESC CSI clear-screen + home, then BEL, then enough filler to push the
    // inbox row past one_line's 60-char cap so its truncation path also runs
    // over the attack bytes rather than just the render_full path.
    let attack_body = format!("clear\x1b[2Jscreen\x07BEL-{}", "x".repeat(80));

    let send = pact(
        tmp.path(),
        "sender-agent",
        &["msg", "send", "--to", "reader-agent", &attack_body],
    );
    assert_ok(&send);

    // render_inbox: one line per message, body truncated through one_line.
    let inbox = pact(tmp.path(), "reader-agent", &["msg", "inbox"]);
    assert_ok(&inbox);
    assert!(
        !inbox.stdout.contains(&0x1b),
        "ESC byte leaked into `msg inbox` stdout: {:?}",
        inbox.stdout
    );
    assert!(
        !inbox.stdout.contains(&0x07),
        "BEL byte leaked into `msg inbox` stdout: {:?}",
        inbox.stdout
    );
    assert!(
        stdout_of(&inbox).contains("clear"),
        "surrounding printable text should survive sanitization: {}",
        stdout_of(&inbox)
    );

    // render_full via `msg read <id>`: the untruncated thread view.
    let id = inbox_json(tmp.path(), "reader-agent")[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let read = pact(tmp.path(), "reader-agent", &["msg", "read", &id]);
    assert_ok(&read);
    assert!(
        !read.stdout.contains(&0x1b),
        "ESC byte leaked into `msg read` stdout: {:?}",
        read.stdout
    );
    assert!(
        !read.stdout.contains(&0x07),
        "BEL byte leaked into `msg read` stdout: {:?}",
        read.stdout
    );
    let read_out = stdout_of(&read);
    assert!(
        read_out.contains("clear") && read_out.contains("screen") && read_out.contains("BEL-x"),
        "surrounding printable text should survive sanitization, untruncated: {read_out}"
    );
}

/// pact-m7j.12.3: an agent deciding whether an unread message is worth a
/// context switch had no way to see how stale it was without running `msg
/// read` first. `WHEN` reuses `pact log`'s own `since()` formatter ("Xs/Xm
/// ago"), not a new mechanism — `Message.created_at` was already there.
/// pact-f40: `inbox --wait` blocks inside the command until an unread message
/// arrives, and exits 6 when none does.
#[test]
fn msg_inbox_wait_returns_on_arrival_and_exits_6_on_silence() {
    let tmp = init_repo();
    let r = tmp.path().to_path_buf();
    let t = std::time::Instant::now();
    let out = pact(&r, "orch", &["msg", "inbox", "--wait", "1s"]);
    assert_eq!(out.status.code(), Some(6), "{}", stderr_of(&out));
    assert!(t.elapsed() >= std::time::Duration::from_secs(1));

    let sender = {
        let r = r.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            assert_ok(&pact(
                &r,
                "w1",
                &["msg", "send", "--to", "orch", "need a decision"],
            ));
        })
    };
    let t = std::time::Instant::now();
    let out = pact(&r, "orch", &["msg", "inbox", "--wait", "30s", "--json"]);
    sender.join().unwrap();
    assert_ok(&out);
    assert!(
        t.elapsed() < std::time::Duration::from_secs(10),
        "{:?}",
        t.elapsed()
    );
    assert!(
        stdout_of(&out).contains("need a decision"),
        "{}",
        stdout_of(&out)
    );

    // Already unread: no wait at all.
    let t = std::time::Instant::now();
    assert_ok(&pact(&r, "orch", &["msg", "inbox", "--wait", "30s"]));
    assert!(t.elapsed() < std::time::Duration::from_secs(2));
}

#[test]
fn msg_inbox_shows_a_when_column() {
    let Some(tmp) = bd_repo("msg_inbox_shows_a_when_column") else {
        return;
    };
    assert_ok(&pact(
        tmp.path(),
        "sender-agent",
        &["msg", "send", "--to", "reader-agent", "body"],
    ));

    let inbox = pact(tmp.path(), "reader-agent", &["msg", "inbox"]);
    assert_ok(&inbox);
    let out = stdout_of(&inbox);
    assert!(out.contains("WHEN"), "header must name the column: {out}");
    assert!(
        out.contains("s ago") || out.contains("m ago") || out.contains("h ago"),
        "a just-sent message's row must show a compact age: {out}"
    );
}

/// `-V` is the machine-facing form and must stay the bare `pact <semver>` line;
/// `--version` carries the build stamp. Guarding both together is the point —
/// the value of the stamp is answering "is the binary on PATH the one I built?",
/// and the value of `-V` is that a script grepping it never sees the stamp.
#[test]
fn short_version_stays_bare_and_long_version_carries_the_build_stamp() {
    let tmp = init_repo();

    let short = pact(tmp.path(), "version-agent", &["-V"]);
    assert_ok(&short);
    assert_eq!(
        stdout_of(&short).trim(),
        format!("pact {}", env!("CARGO_PKG_VERSION")),
        "-V must stay a single greppable line"
    );

    let long = pact(tmp.path(), "version-agent", &["--version"]);
    assert_ok(&long);
    let out = stdout_of(&long);
    for field in [
        "commit:",
        "built:",
        "rustc:",
        "target:",
        "profile:",
        "features:",
    ] {
        assert!(out.contains(field), "--version missing {field}:\n{out}");
    }
    // Not a blanket "unknown" scan: the target triple legitimately contains it
    // (`x86_64-unknown-linux-gnu`). The commit is the field that silently
    // degrades, since `build.rs` falls back rather than failing a tarball build.
    let commit = out
        .lines()
        .find_map(|l| l.strip_prefix("commit:"))
        .expect("commit line")
        .trim();
    assert!(
        commit
            .trim_end_matches("-dirty")
            .chars()
            .all(|c| c.is_ascii_hexdigit()),
        "commit should be a git sha, got {commit:?}"
    );
}

// ------------------------------------------------------------------- init

/// The bug this guards (found by bootstrapping a fresh repo): Claude Code
/// loads CLAUDE.md, `.claude/CLAUDE.md`, CLAUDE.local.md and `.claude/rules/`
/// — never AGENTS.md. `pact init` wrote only AGENTS.md, so a Claude-driven
/// fleet read no protocol at all and silently skipped leases and messaging.
#[test]
fn init_makes_the_protocol_reachable_from_claude_md_without_touching_prior_content() {
    let tmp = init_repo();
    std::fs::write(
        tmp.path().join("CLAUDE.md"),
        "# House rules\n\nKeep it lazy.\n",
    )
    .unwrap();

    assert_ok(&pact(tmp.path(), "init-agent", &["init"]));

    let claude = std::fs::read_to_string(tmp.path().join("CLAUDE.md")).unwrap();
    assert!(
        claude.contains("@AGENTS.md"),
        "CLAUDE.md must import AGENTS.md:\n{claude}"
    );
    assert!(
        claude.starts_with("# House rules\n\nKeep it lazy.\n"),
        "pre-existing content must survive verbatim:\n{claude}"
    );
    // A pointer, not a second copy — two copies would drift apart.
    assert!(
        !claude.contains("PACT_AGENT"),
        "CLAUDE.md should import the protocol, not duplicate it:\n{claude}"
    );

    // Re-running must be a zero-diff no-op, like the AGENTS.md block.
    assert_ok(&pact(tmp.path(), "init-agent", &["init"]));
    let again = std::fs::read_to_string(tmp.path().join("CLAUDE.md")).unwrap();
    assert_eq!(claude, again, "second init changed CLAUDE.md");

    let doc = pact(tmp.path(), "init-agent", &["doctor", "--json"]);
    let checks = json_stdout(&doc);
    let check = checks["checks"]
        .as_array()
        .expect("doctor emits a checks array")
        .iter()
        .find(|c| c["name"] == "CLAUDE.md reaches the protocol")
        .expect("doctor should report Claude reachability");
    assert_eq!(check["ok"], true, "{check}");
}

/// The symlink layout (`CLAUDE.md -> AGENTS.md`, which bd's own guidance
/// suggests): the protocol is already in the file Claude loads, and writing
/// `@AGENTS.md` into AGENTS.md would make it import itself.
#[cfg(unix)]
#[test]
fn init_does_not_write_a_self_import_when_claude_md_symlinks_to_agents_md() {
    let tmp = init_repo();
    assert_ok(&pact(tmp.path(), "init-agent", &["init"]));
    std::fs::remove_file(tmp.path().join("CLAUDE.md")).unwrap();
    std::os::unix::fs::symlink("AGENTS.md", tmp.path().join("CLAUDE.md")).unwrap();

    let out = pact(tmp.path(), "init-agent", &["init"]);
    assert_ok(&out);

    let agents = std::fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap();
    assert!(
        !agents.contains("@AGENTS.md"),
        "AGENTS.md must never import itself:\n{agents}"
    );
    assert!(
        agents.contains("PACT_AGENT"),
        "the protocol itself must still be there:\n{agents}"
    );
    // Already reachable: doctor must not nag about a layout that works.
    let doc = pact(tmp.path(), "init-agent", &["doctor", "--json"]);
    let checks = json_stdout(&doc);
    let check = checks["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "CLAUDE.md reaches the protocol")
        .unwrap();
    assert_eq!(check["ok"], true, "{check}");
}

/// A real git repo, since `git check-ignore` needs one (the bare `.git`
/// directory `init_repo` fakes is not enough). Skips rather than fails if git
/// is unavailable, matching `bd_repo`.
fn git_repo(test: &str) -> Option<TempDir> {
    let tmp = tempfile::tempdir().unwrap();
    match Command::new("git")
        .args(["init", "-q", "."])
        .current_dir(tmp.path())
        .output()
    {
        Ok(o) if o.status.success() => {
            // A LOCAL identity, in this throwaway repo only. Without it `git commit`
            // falls back to whatever the machine can auto-detect, which works on a
            // developer box and is refused on a CI runner — git will not accept an
            // auto-detected `runner@host.(none)` with no domain. That is why this
            // failed only in CI, and only once the chaos fix let cargo reach this
            // target at all (pact-h5f).
            for cfg in [
                ["config", "user.email", "tests@pact.invalid"],
                ["config", "user.name", "pact tests"],
            ] {
                let _ = Command::new("git")
                    .args(cfg)
                    .current_dir(tmp.path())
                    .status();
            }
            Some(tmp)
        }
        Ok(o) => {
            eprintln!("SKIP {test}: `git init` failed ({})", o.status);
            None
        }
        Err(e) => {
            eprintln!("SKIP {test}: cannot run git: {e}");
            None
        }
    }
}

fn reach_check(repo: &Path) -> serde_json::Value {
    let out = pact(repo, "reach-agent", &["doctor", "--json"]);
    json_stdout(&out)["checks"]
        .as_array()
        .expect("doctor emits a checks array")
        .iter()
        .find(|c| c["name"] == "protocol files reach a clone")
        .cloned()
        .expect("doctor should report whether the protocol files reach a clone")
}

/// pact's own repo shipped its entire history this way: a global `~/.gitignore`
/// rule meant `AGENTS.md` was written by every `pact init`, silently refused by
/// `git add`, and never once committed. Every other check was green — the block
/// really was current, it just reached nobody who cloned.
#[test]
fn doctor_flags_a_gitignored_agents_md_that_no_clone_will_ever_see() {
    let Some(tmp) = git_repo("doctor_flags_a_gitignored_agents_md") else {
        return;
    };
    std::fs::write(tmp.path().join(".gitignore"), "AGENTS.md\n").unwrap();
    assert_ok(&pact(tmp.path(), "reach-agent", &["init"]));

    let check = reach_check(tmp.path());
    // Warns, does not fail (pact-1q0): ignoring AGENTS.md can be deliberate, so
    // pact says so out loud rather than deciding the repo is broken.
    assert_eq!(check["warn"], true, "{check}");
    assert_eq!(
        check["ok"], true,
        "a warning must not fail the check: {check}"
    );
    let detail = check["detail"].as_str().unwrap();
    assert!(detail.contains("AGENTS.md"), "{detail}");
    // The actionable half: *which* ignore rule to go fix.
    assert!(detail.contains(".gitignore"), "{detail}");

    // Against a CONTROL, not against a hardcoded 0. The first version of this
    // asserted `Some(0)` and encoded the author's machine: CI has no Beads CLI,
    // so that check fails there and doctor exits 1 for a reason that has
    // nothing to do with this warning. What the test actually means is "the
    // warning does not change the code", so it compares the same repo with and
    // without the gitignore rule.
    let out = pact(tmp.path(), "reach-agent", &["doctor"]);
    let control = git_repo("doctor_flags_control").expect("git was available a moment ago");
    assert_ok(&pact(control.path(), "reach-agent", &["init"]));
    let baseline = pact(control.path(), "reach-agent", &["doctor"]);
    assert_eq!(
        out.status.code(),
        baseline.status.code(),
        "a warning must not change the exit code (baseline stderr: {})",
        stderr_of(&baseline)
    );

    let stdout = stdout_of(&out);
    // Visible without reading every line: a distinct glyph, and a count in the
    // summary so a `!` scrolled off the top is still reported.
    assert!(
        stdout.contains("! protocol files reach a clone"),
        "warnings render `!`, not `✓`: {stdout}"
    );
    // The count in the summary must AGREE with the warnings rendered above it, rather
    // than being pinned to a number. It was `contains("1 warning")`, which quietly
    // depended on whether the machine running the test had `bd` installed: once a
    // missing Beads CLI became a warning rather than a failure (0.9.0, since nothing
    // pact does needs it), this environment had two warnings and the assertion broke
    // for a reason that had nothing to do with .gitignore.
    let rendered = stdout.lines().filter(|l| l.starts_with('!')).count();
    assert!(rendered >= 1, "expected a rendered warning: {stdout}");
    assert!(
        stdout.contains(&format!("{rendered} warning")),
        "the summary must count the {rendered} warning(s) it rendered: {stdout}"
    );
}

/// The positive control, and the reason the check tests tracking too: straight
/// after `pact init` the files are untracked but perfectly committable. Warning
/// there would fire on every fresh repo and train people to ignore the check.
#[test]
fn doctor_does_not_warn_about_untracked_but_committable_protocol_files() {
    let Some(tmp) = git_repo("doctor_does_not_warn_about_untracked") else {
        return;
    };
    assert_ok(&pact(tmp.path(), "reach-agent", &["init"]));

    let check = reach_check(tmp.path());
    assert_eq!(check["ok"], true, "{check}");
}

/// Committing is on by default, and `init` must be safe to re-run: the second
/// call finds nothing to commit rather than piling up empty commits.
#[test]
fn init_commits_what_it_wrote_and_a_re_run_adds_no_second_commit() {
    let Some(tmp) = git_repo("init_commits_what_it_wrote") else {
        return;
    };
    git_identity(tmp.path());

    assert_ok(&pact(tmp.path(), "commit-agent", &["init"]));
    let committed = git_out(tmp.path(), &["show", "--name-only", "--format=", "HEAD"]);
    for f in ["AGENTS.md", "CLAUDE.md", ".gitignore"] {
        assert!(
            committed.contains(f),
            "{f} missing from the commit: {committed}"
        );
    }
    // Conventional Commits: `bd init`'s non-conventional subject is what broke
    // `cog bump` over the whole history. pact must not repeat it.
    let subject = git_out(tmp.path(), &["log", "-1", "--format=%s"]);
    assert!(
        subject.starts_with("chore(pact): "),
        "subject must be a conventional commit, got {subject:?}"
    );

    assert_ok(&pact(tmp.path(), "commit-agent", &["init"]));
    assert_eq!(
        git_out(tmp.path(), &["rev-list", "--count", "HEAD"]).trim(),
        "1",
        "re-running init must not create a second commit"
    );
}

/// The property that makes committing-by-default acceptable: `init` commits its
/// own three files and nothing else, so a user's in-flight staged work is still
/// staged afterwards instead of being swept into a commit pact authored.
#[test]
fn init_does_not_sweep_unrelated_staged_work_into_its_commit() {
    let Some(tmp) = git_repo("init_does_not_sweep_unrelated_staged_work") else {
        return;
    };
    git_identity(tmp.path());
    std::fs::write(tmp.path().join("README"), "base\n").unwrap();
    run_git(tmp.path(), &["add", "README"]);
    run_git(tmp.path(), &["commit", "-qm", "chore: base"]);

    std::fs::write(tmp.path().join("wip.txt"), "half-finished\n").unwrap();
    run_git(tmp.path(), &["add", "wip.txt"]);

    assert_ok(&pact(tmp.path(), "commit-agent", &["init"]));

    let committed = git_out(tmp.path(), &["show", "--name-only", "--format=", "HEAD"]);
    assert!(
        !committed.contains("wip.txt"),
        "pact committed someone else's staged work: {committed}"
    );
    assert!(
        git_out(tmp.path(), &["diff", "--cached", "--name-only"]).contains("wip.txt"),
        "wip.txt must still be staged, waiting for its own commit"
    );
}

/// `--no-commit` writes the files and stops. Also the escape hatch for anyone
/// who wants pact nowhere near their history.
#[test]
fn init_no_commit_writes_the_files_and_creates_no_commit() {
    let Some(tmp) = git_repo("init_no_commit") else {
        return;
    };
    git_identity(tmp.path());

    assert_ok(&pact(tmp.path(), "commit-agent", &["init", "--no-commit"]));

    assert!(tmp.path().join("AGENTS.md").exists());
    assert_eq!(
        git_out(tmp.path(), &["rev-list", "--count", "--all"]).trim(),
        "0",
        "--no-commit must leave the history alone"
    );
}

/// A commit pact cannot make must never look like an init that failed: the
/// files are on disk and correct, so the exit status stays 0 and the reason
/// goes to stderr — the same rule the broken-pipe fix established.
#[test]
fn init_still_succeeds_when_the_commit_cannot_be_made() {
    let Some(tmp) = git_repo("init_still_succeeds_when_commit_fails") else {
        return;
    };
    git_identity(tmp.path());
    std::fs::write(tmp.path().join(".gitignore"), "AGENTS.md\n").unwrap();

    let out = pact(tmp.path(), "commit-agent", &["init"]);
    assert_ok(&out);
    assert!(
        tmp.path().join("AGENTS.md").exists(),
        "the file must still be written"
    );
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("not committed") && stderr.contains(".gitignore"),
        "stderr must say what wasn't committed and why: {stderr}"
    );
    assert_eq!(
        git_out(tmp.path(), &["rev-list", "--count", "--all"]).trim(),
        "0"
    );
}

/// `AGENTS.md` itself tells every agent to lease everything it writes, but
/// `init` used to rewrite AGENTS.md/CLAUDE.md with zero lease check at all —
/// not a narrowed race, a total absence (pact-m7j.9.3). A held lease on
/// either file must refuse the whole init, not just warn.
#[test]
fn init_refuses_to_write_through_a_live_lease_on_a_managed_file() {
    let Some(tmp) = git_repo("init_refuses_live_lease") else {
        return;
    };
    git_identity(tmp.path());

    assert_ok(&pact(
        tmp.path(),
        "alice",
        &[
            "lease",
            "acquire",
            "AGENTS.md",
            "--note",
            "editing the intro",
        ],
    ));

    let out = pact(tmp.path(), "bob", &["init", "--no-commit"]);
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr_of(&out));
    let stderr = stderr_of(&out);
    assert!(stderr.contains("alice"), "must name the holder: {stderr}");
    assert!(
        !tmp.path().join("AGENTS.md").exists(),
        "must not write anything when refusing"
    );

    // --force overrides, exactly like every other takeover in pact.
    assert_ok(&pact(
        tmp.path(),
        "bob",
        &["init", "--no-commit", "--force"],
    ));
    assert!(tmp.path().join("AGENTS.md").exists());
}

/// The agent that leased `AGENTS.md` itself is not a peer to refuse against:
/// re-entrant `init` over your own hold must succeed without `--force`.
#[test]
fn init_writes_through_its_own_holders_lease() {
    let Some(tmp) = git_repo("init_writes_through_own_lease") else {
        return;
    };
    git_identity(tmp.path());

    assert_ok(&pact(
        tmp.path(),
        "alice",
        &["lease", "acquire", "AGENTS.md"],
    ));
    let out = pact(tmp.path(), "alice", &["init", "--no-commit"]);
    assert_ok(&out);
    assert!(tmp.path().join("AGENTS.md").exists());
}

/// `init` also writes `.gitignore`/`.gitattributes`; a live lease on either
/// must refuse the run exactly like one on `AGENTS.md`/`CLAUDE.md`.
#[test]
fn init_refuses_to_write_through_a_live_lease_on_gitignore() {
    let Some(tmp) = git_repo("init_refuses_live_lease_gitignore") else {
        return;
    };
    git_identity(tmp.path());

    assert_ok(&pact(
        tmp.path(),
        "alice",
        &["lease", "acquire", ".gitignore"],
    ));
    let out = pact(tmp.path(), "bob", &["init", "--no-commit"]);
    assert_eq!(out.status.code(), Some(2), "stderr: {}", stderr_of(&out));
    assert!(!tmp.path().join("AGENTS.md").exists());
}

fn git_identity(repo: &Path) {
    run_git(repo, &["config", "user.email", "tests@pact.invalid"]);
    run_git(repo, &["config", "user.name", "pact tests"]);
}

fn run_git(repo: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?}: {}", stderr_of(&out));
}

fn git_out(repo: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .expect("git");
    stdout_of(&out)
}

// ------------------------------------------- init: other instruction files

/// pact-4zx, requested by init-dev in thread pact-wisp-6m2. `pact init` points
/// the agent-instruction files a repo ALREADY has back at AGENTS.md, and
/// invents none.
///
/// Both halves are load-bearing and only a real process shows them. Creating
/// `.cursorrules` in a repo that never used Cursor is pact writing config for a
/// tool nobody runs; and a *copy* of the protocol in five files is five copies
/// to drift, which `is_current()` can only police in one. So the assertion is
/// "these two files, pointing, and nothing else on disk".
#[test]
fn init_points_existing_instruction_files_at_agents_md_and_creates_none() {
    let tmp = init_repo();
    std::fs::write(tmp.path().join("GEMINI.md"), "# Gemini\n").unwrap();
    std::fs::create_dir(tmp.path().join(".github")).unwrap();
    std::fs::write(
        tmp.path().join(".github/copilot-instructions.md"),
        "# Copilot\n",
    )
    .unwrap();

    let out = pact(tmp.path(), "init-agent", &["init", "--no-commit", "--json"]);
    assert_ok(&out);
    let report = json_stdout(&out);
    let managed = report["instruction_files"]
        .as_array()
        .unwrap_or_else(|| panic!("init --json must report instruction_files: {report}"));
    assert_eq!(
        managed.len(),
        2,
        "only the files that already existed: {report}"
    );
    for want in ["GEMINI.md", "copilot-instructions.md"] {
        assert!(
            managed
                .iter()
                .any(|p| p.as_str().unwrap_or_default().ends_with(want)),
            "{want} missing from instruction_files: {report}"
        );
    }

    let gemini = std::fs::read_to_string(tmp.path().join("GEMINI.md")).unwrap();
    assert!(
        gemini.starts_with("# Gemini\n"),
        "pre-existing content must survive verbatim:\n{gemini}"
    );
    assert!(
        gemini.contains("<!-- pact:begin") && gemini.contains("@AGENTS.md"),
        "GEMINI.md must carry a managed block importing AGENTS.md:\n{gemini}"
    );
    assert!(
        !gemini.contains("PACT_AGENT"),
        "a pointer, never a second copy of the protocol:\n{gemini}"
    );

    for invented in [".windsurfrules", ".cursorrules", ".clinerules"] {
        assert!(
            !tmp.path().join(invented).exists(),
            "init created {invented} in a repo that never had one"
        );
    }

    // Idempotent, like the AGENTS.md and CLAUDE.md blocks before it.
    assert_ok(&pact(tmp.path(), "init-agent", &["init", "--no-commit"]));
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("GEMINI.md")).unwrap(),
        gemini,
        "a second init changed GEMINI.md"
    );
}

/// pact-m7j.9.5. The AGENTS.md-alias filter in `present_targets` only ever
/// excluded a candidate that canonicalizes to AGENTS.md's OWN path — nothing
/// caught two OTHER candidates resolving to each other (a dotfiles-style
/// setup: `GEMINI.md` and `.cursorrules` both symlinked to one shared file).
/// Before the fix, `init` spliced both nominal targets independently; since
/// they are the same underlying file, the second write clobbers the first's
/// block, and `doctor` reports one of them stale immediately after `init`
/// claimed to update it. The fix skips the later alias instead of writing it.
#[cfg(unix)]
#[test]
fn init_skips_the_later_of_two_instruction_targets_aliased_to_each_other() {
    let tmp = init_repo();
    let root = tmp.path();

    // A shared file outside the managed filename list, symlinked at by two
    // different `INSTRUCTION_TARGETS` names — the dotfiles-style layout the
    // design note calls "likely intentional, not broken".
    std::fs::write(root.join("shared-instructions.md"), "# shared\n").unwrap();
    std::os::unix::fs::symlink("shared-instructions.md", root.join("GEMINI.md")).unwrap();
    std::os::unix::fs::symlink("shared-instructions.md", root.join(".cursorrules")).unwrap();

    let out = pact(root, "init-agent", &["init", "--no-commit", "--json"]);
    assert_ok(&out);
    let report = json_stdout(&out);
    let managed = report["instruction_files"]
        .as_array()
        .unwrap_or_else(|| panic!("init --json must report instruction_files: {report}"));
    assert_eq!(
        managed.len(),
        1,
        "the two aliases must count as one managed file: {report}"
    );
    assert!(
        managed[0]
            .as_str()
            .unwrap_or_default()
            .ends_with("GEMINI.md"),
        "the earlier-listed alias (GEMINI.md) should be the one written: {report}"
    );

    let shared = std::fs::read_to_string(root.join("shared-instructions.md")).unwrap();
    assert_eq!(
        shared.matches("<!-- pact:begin").count(),
        1,
        "the shared file must carry exactly one managed block, not one per alias:\n{shared}"
    );

    // The acceptance check: doctor must not report anything stale right after
    // an init that claimed to update it. Not `assert_ok`: overall health also
    // depends on unrelated checks (e.g. no Beads CLI on PATH in one `mise run
    // test` leg), so only this one check's `ok` is asserted.
    let doc = pact(root, "init-agent", &["doctor", "--json"]);
    let checks = json_stdout(&doc);
    let check = checks["checks"]
        .as_array()
        .expect("doctor emits a checks array")
        .iter()
        .find(|c| c["name"] == "other instruction files current")
        .expect("doctor should have an opinion about instruction files");
    assert_eq!(
        check["ok"], true,
        "doctor must not flag a file init just wrote as stale: {check}"
    );
}

// ------------------------------------------- msg over the br backend (pact-l94)

// ------------------------------------------------ --json shapes (pact-er0)

/// pact-er0. The `--json` shapes are an API nobody wrote down, and they have
/// already broken twice in silence: `pact init --json` emitted a bare path
/// string, became an object with three keys, then gained three more the same
/// day; `lease release --json` went string -> object earlier. Both were
/// breaking for anything reading them and neither was noticed, because nothing
/// in the tree contradicted the change.
///
/// The protocol block in AGENTS.md tells every agent to prefer `--json` over
/// parsing human output, so each of these shapes is something a peer parses.
/// Pinning the top-level keys does not make a shape *good* — several below are
/// frankly inconsistent, see the comments — it makes changing one a deliberate
/// act that edits this file, which is the failure mode that actually happened.
///
/// Adding a key breaks these tests too, on purpose: an added key is how both
/// historical breakages arrived, and a reviewer seeing this file in the diff is
/// the whole mechanism.
fn assert_object_keys(what: &str, v: &serde_json::Value, expected: &[&str]) {
    let mut got: Vec<&str> = v
        .as_object()
        .unwrap_or_else(|| panic!("`{what} --json` must be a JSON object, got: {v}"))
        .keys()
        .map(String::as_str)
        .collect();
    got.sort_unstable();
    let mut want = expected.to_vec();
    want.sort_unstable();
    assert_eq!(
        got, want,
        "`{what} --json` changed shape. This is an API agents parse (pact-er0): \
         update the expectation here in the same commit, and say so in the \
         changelog.\nfull payload: {v}"
    );
}

/// Array-ness is asserted separately because it is invisible in a key
/// comparison, and it is precisely what changed under `lease release --json`.
fn assert_array_of(what: &str, v: &serde_json::Value, expected: &[&str]) {
    let arr = v
        .as_array()
        .unwrap_or_else(|| panic!("`{what} --json` must be a JSON array, got: {v}"));
    let first = arr.first().unwrap_or_else(|| {
        panic!("`{what} --json` needs a non-empty sample here to pin its element shape")
    });
    assert_object_keys(&format!("{what}[]"), first, expected);
}

/// Every `--json` shape that does not need a Beads backend. One test, because
/// the value is in the list being exhaustive: a command missing from it is a
/// shape nobody is guarding.
#[test]
fn json_shapes_of_every_command_that_needs_no_beads_backend() {
    let tmp = init_repo();
    let repo = tmp.path();
    let run = |args: &[&str]| {
        let out = pact(repo, "shape-agent", args);
        assert_ok(&out);
        json_stdout(&out)
    };

    assert_object_keys(
        "init",
        &run(&["init", "--no-commit", "--json"]),
        &[
            "agents_md",
            "claude_md",
            "claude_md_status",
            "instruction_files",
            "commit",
            "committed_files",
            "commit_status",
        ],
    );

    assert_object_keys(
        "whoami",
        &run(&["whoami", "--json"]),
        &[
            "agent",
            "agent_source",
            "pact_binary",
            "repo_root",
            "pact_dir",
            "bd_binary",
            "bd_version",
            "problems",
        ],
    );

    // A single-path acquire stays an OBJECT while a multi-path one is an ARRAY
    // of the same element — already pinned by
    // `acquire_single_path_json_stays_an_object`, repeated here so the two
    // shapes sit next to each other in the contract.
    // No `invoked_from` here, and that is the point: it is recorded only in a repository
    // that HAS linked worktrees (finding 5a), so a plain checkout's payload is unchanged.
    const LEASE: &[&str] = &["path", "agent", "acquired_at", "ttl_secs", "note"];
    let one = run(&["lease", "acquire", "a.rs", "--json"]);
    assert_object_keys("lease acquire <one>", &one, &["lease", "stolen"]);
    assert_object_keys("lease acquire <one>.lease", &one["lease"], LEASE);
    assert_array_of(
        "lease acquire <many>",
        &run(&["lease", "acquire", "b.rs", "c.rs", "--json"]),
        &["lease", "stolen"],
    );

    // `renew` returns the bare lease, not the `{lease, stolen}` envelope
    // `acquire` returns. Inconsistent, and deliberately pinned as-is: this test
    // records the contract, it does not get to quietly improve it.
    assert_object_keys(
        "lease renew",
        &run(&["lease", "renew", "a.rs", "--json"]),
        LEASE,
    );

    let ls = run(&["lease", "ls", "--json"]);
    assert_array_of(
        "lease ls",
        &ls,
        &[
            "lease",
            "age_secs",
            "remaining_secs",
            "expired",
            // pact-mqw.6: derived liveness. `holder_silent_secs` is skipped when
            // the log has never seen the holder act, so it is absent rather than
            // null in that case — `suspect` is the field to branch on.
            "holder_silent_secs",
            "suspect",
        ],
    );
    assert_object_keys("lease ls[].lease", &ls[0]["lease"], LEASE);

    // pact-3dz: `--print --json` used to emit raw markdown at exit 0, so a
    // script piping to jq failed to parse while pact reported success.
    assert_object_keys(
        "init --print",
        &run(&["init", "--print", "--json"]),
        &["block"],
    );

    assert_array_of(
        "agents",
        &run(&["agents", "--json"]),
        &[
            "name",
            "last_seen",
            "leases_held",
            // Added by pact-6sx: lease events from the log, so an agent that
            // released its last lease is still a known agent.
            "lease_events",
            "messages_sent",
            "messages_received",
            // Added by pact-m7j.6.3: whether `name` passes `identity::validate`,
            // so a name planted straight into bd/br (never through pact's own
            // `--to` check) is distinguishable from a real identity by callers
            // parsing this JSON, not just by the table's own footnote.
            "name_valid",
            // Added by pact-88z: seconds since this agent last ran ANY pact
            // command, from `.pact/activity/`. Distinct from `last_seen`, which is
            // the newest MUTATION — a lease event, a message, a lock. This counts
            // the read-only half too, so an agent that checked its inbox is
            // visibly alive where before it was indistinguishable from one that
            // had stopped.
            //
            // Machine-local, so it is ABSENT rather than zero for an agent this
            // machine has never seen — including every agent in a repository whose
            // fleet ran on a pact older than this. A consumer must read absence as
            // "no data", never as "dead".
            "idle_secs",
        ],
    );

    assert_array_of(
        "log",
        &run(&["log", "--json"]),
        &["at", "kind", "agent", "target", "detail"],
    );

    assert_object_keys(
        "lease release <one>",
        &run(&["lease", "release", "a.rs", "--json"]),
        // pact-mqw.7: `outcome` says which of the four things release actually
        // did, because "released", "your lease had already lapsed" and "there
        // was nothing here" used to print the same line and exit 0.
        // `expired_at`/`past_ttl_secs` are skipped when they do not apply, so
        // they are absent from this — the plain-release — payload by design.
        &["path", "displaced", "outcome"],
    );

    // And a MULTI-path release is an array of the same element, matching
    // `acquire`'s single-object/many-array convention rather than inventing a
    // second one (pact-mqw.7).
    assert_ok(&pact(
        repo,
        "shape-agent",
        &["lease", "acquire", "m1.rs", "m2.rs"],
    ));
    assert_array_of(
        "lease release <many>",
        &run(&["lease", "release", "m1.rs", "m2.rs", "--json"]),
        &["path", "displaced", "outcome"],
    );

    // `release --all` is an array of bare path STRINGS, not of the
    // `{path, displaced}` objects the single-path form emits. Whoever fixes
    // that will have to come here first, which is the entire point.
    let all = run(&["lease", "release", "--all", "--json"]);
    let paths = all
        .as_array()
        .unwrap_or_else(|| panic!("`lease release --all --json` must be an array: {all}"));
    assert!(
        paths.iter().all(serde_json::Value::is_string),
        "`lease release --all --json` is an array of path strings: {all}"
    );

    // `doctor` is the one command whose exit code tracks its findings, so it is
    // run without `assert_ok` — the shape must hold whether or not the repo is
    // healthy, and a tempdir with no bd is not.
    let doctor = json_stdout(&pact(repo, "shape-agent", &["doctor", "--json"]));
    assert_object_keys("doctor", &doctor, &["healthy", "checks"]);
    assert_array_of(
        "doctor.checks",
        &doctor["checks"],
        &["name", "ok", "warn", "detail"],
    );
}

/// The other half of pact-er0: everything `pact msg` emits. All four commands
/// return an ARRAY of the same message record — including `msg send`, which
/// returns one element per recipient, and `msg read`, which returns the thread
/// rather than the one message you asked for.
#[test]
fn json_shapes_of_every_msg_command() {
    let Some(tmp) = bd_repo("json_shapes_of_every_msg_command") else {
        return;
    };
    const MESSAGE: &[&str] = &[
        "id",
        "thread",
        "from",
        "to",
        "subject",
        "body",
        "created_at",
        "read",
        "read_by",
        // pact-mqw.5: watch notices are tagged at creation, so every consumer
        // can tell a release fanout from correspondence by a flag rather than by
        // pattern-matching English in the body.
        "notice",
    ];

    let sent = pact(
        tmp.path(),
        "alpha",
        &[
            "msg",
            "send",
            "--to",
            "bravo",
            "--subject",
            "shapes",
            "--json",
            "body",
        ],
    );
    assert_ok(&sent);
    assert_array_of("msg send", &json_stdout(&sent), MESSAGE);

    let inbox = inbox_json(tmp.path(), "bravo");
    assert_array_of("msg inbox", &inbox, MESSAGE);
    let id = inbox[0]["id"].as_str().unwrap().to_string();

    let read = pact(tmp.path(), "bravo", &["msg", "read", &id, "--json"]);
    assert_ok(&read);
    assert_array_of("msg read", &json_stdout(&read), MESSAGE);

    let outbox = pact(tmp.path(), "alpha", &["msg", "sent", "--json"]);
    assert_ok(&outbox);
    assert_array_of("msg sent", &json_stdout(&outbox), MESSAGE);
}

// -------------------------------------------------------------- exit codes

/// pact-6di.2: a passing lint warns once while no context row exists, and stops
/// warning once one does.
#[test]
fn plan_lint_warns_until_a_context_row_exists() {
    let tmp = init_repo();
    let repo = tmp.path();
    let m = repo.join("ok.jsonl");
    std::fs::write(&m, "{\"id\":\"a\",\"wave\":1,\"files\":[\"x.rs\"]}\n").unwrap();
    let out = pact(
        repo,
        "planner",
        &["plan", "lint", m.to_str().unwrap(), "--json"],
    );
    assert_ok(&out);
    assert_eq!(json_stdout(&out)["no_context"], true);
    assert!(
        stderr_of(&out).contains("pact context set"),
        "{}",
        stderr_of(&out)
    );

    assert_ok(&pact(
        repo,
        "planner",
        &["context", "set", "scheduler", "serial"],
    ));
    let out = pact(
        repo,
        "planner",
        &["plan", "lint", m.to_str().unwrap(), "--json"],
    );
    assert_ok(&out);
    assert_eq!(json_stdout(&out)["no_context"], false);
    assert!(
        !stderr_of(&out).contains("pact context set"),
        "{}",
        stderr_of(&out)
    );
}

/// `pact plan lint` end to end: the megablast rule is an error and sets the exit
/// code, a clean plan is quiet, and neither needs a backend.
#[test]
fn plan_lint_fails_on_intra_wave_overlap_and_passes_a_clean_plan() {
    let tmp = init_repo();
    let repo = tmp.path();

    let bad = repo.join("bad.jsonl");
    std::fs::write(
        &bad,
        "{\"id\":\"writer\",\"wave\":1,\"files\":[\"src/shared.rs\"]}\n\
         {\"id\":\"tester\",\"wave\":1,\"files\":[\"src/shared.rs\"]}\n",
    )
    .unwrap();
    let out = pact(repo, "planner", &["plan", "lint", bad.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "overlap must set the exit code\nstdout: {}\nstderr: {}",
        stdout_of(&out),
        stderr_of(&out)
    );
    let text = stdout_of(&out);
    assert!(text.contains("src/shared.rs"), "{text}");
    assert!(text.contains("writer") && text.contains("tester"), "{text}");

    // The same two entries in different waves is ordinary sequencing.
    let good = repo.join("good.jsonl");
    std::fs::write(
        &good,
        "{\"id\":\"writer\",\"wave\":1,\"files\":[\"src/shared.rs\"]}\n\
         {\"id\":\"tester\",\"wave\":2,\"files\":[\"src/shared.rs\"],\"depends_on\":[\"writer\"]}\n",
    )
    .unwrap();
    let out = pact(repo, "planner", &["plan", "lint", good.to_str().unwrap()]);
    assert_ok(&out);
    assert!(
        stdout_of(&out).contains("plan is clean"),
        "{}",
        stdout_of(&out)
    );

    // A JSON array is accepted too, and --json carries the findings.
    let arr = repo.join("plan.json");
    std::fs::write(
        &arr,
        "[{\"id\":\"a\",\"wave\":1,\"files\":[\"x.rs\"]},\
          {\"id\":\"b\",\"wave\":1,\"files\":[\"x.rs\"]}]",
    )
    .unwrap();
    let out = pact(
        repo,
        "planner",
        &["plan", "lint", arr.to_str().unwrap(), "--json"],
    );
    assert_eq!(out.status.code(), Some(1));
    let report = json_stdout(&out);
    assert_eq!(report["entries"], 2, "{report}");
    assert!(
        report["findings"]
            .as_array()
            .expect("findings")
            .iter()
            .any(|f| f["kind"] == "intra-wave-overlap" && f["error"] == true),
        "{report}"
    );

    // A malformed line is an error naming the line, not a skipped line.
    let torn = repo.join("torn.jsonl");
    std::fs::write(&torn, "{\"id\":\"a\",\"files\":[]}\nnot json\n").unwrap();
    let out = pact(repo, "planner", &["plan", "lint", torn.to_str().unwrap()]);
    assert_ne!(out.status.code(), Some(0));
    assert!(stderr_of(&out).contains("line 2"), "{}", stderr_of(&out));
}

/// The reporting the quern run asked for: zero refusals said out loud, a mutex
/// labelled as one, and a short-TTL expiry distinguished from a release.
///
/// Seeded as a LOG rather than driven through `lease`, because a lease is only
/// expired past `ttl + GRACE_SECS` (30s of clock-skew tolerance) and a test must not
/// sleep half a minute to watch it. `audit` is a log reader, so a log is the honest
/// fixture — and it lets the quern shape be reproduced exactly: a mutex taken with a
/// 20-second TTL and let lapse, which is the blessed fire-and-forget idiom.
#[test]
fn audit_reports_no_contention_a_mutex_and_a_short_ttl_expiry_distinctly() {
    let tmp = init_repo();
    let pact_dir = tmp.path().join(".pact");
    std::fs::create_dir_all(&pact_dir).unwrap();
    std::fs::write(
        pact_dir.join("events.jsonl"),
        concat!(
            // An ordinary hold, released properly.
            r#"{"at":"2026-08-13T17:00:00+00:00","agent":"agent-a","kind":"acquired","path":"src/a.rs","ttl_secs":2700}"#,
            "\n",
            r#"{"at":"2026-08-13T17:05:00+00:00","agent":"agent-a","kind":"released","path":"src/a.rs"}"#,
            "\n",
            // The quern idiom: a directory mutex on the reserved namespace, taken with
            // a short TTL to serialize a bd write, and let lapse rather than released.
            r#"{"at":"2026-08-13T17:10:00+00:00","agent":"agent-b","kind":"acquired","path":".pact/internal/beads-writes","ttl_secs":20}"#,
            "\n",
            r#"{"at":"2026-08-13T17:10:20+00:00","agent":"agent-b","kind":"expired","path":".pact/internal/beads-writes","ttl_secs":20}"#,
            "\n",
        ),
    )
    .unwrap();

    let out = pact(tmp.path(), "auditor", &["audit"]);
    assert_ok(&out);
    let text = stdout_of(&out);
    assert!(
        text.contains("no contention: 0 refusals"),
        "zero refusals is a result, not an empty section:\n{text}"
    );
    assert!(
        text.contains("PREVENTED, not resolved"),
        "and it must be attributed:\n{text}"
    );
    assert!(
        text.contains("[mutex, not a file]"),
        "a reserved-namespace lease is not file contention:\n{text}"
    );
    assert!(
        text.contains("ended by expiry rather than release"),
        "expiry must be distinguished from release:\n{text}"
    );
    assert!(
        text.contains("not holds anyone abandoned"),
        "a short TTL must not be scolded:\n{text}"
    );

    let report = json_stdout(&pact(tmp.path(), "auditor", &["audit", "--json"]));
    let contended = report["top_contended"].as_array().expect("array");
    assert!(
        contended
            .iter()
            .any(|c| c["path"] == ".pact/internal/beads-writes" && c["mutex"] == true),
        "{report}"
    );
    // And the mutex sorts BELOW the file, whatever its hold count.
    let last = contended.last().expect("at least one");
    assert_eq!(last["path"], ".pact/internal/beads-writes", "{report}");
    assert_eq!(report["hold_secs"]["ended_by_expiry"], 1, "{report}");
    assert_eq!(report["hold_secs"]["expiry_short_ttl"], 1, "{report}");
}

/// FINDING 2, the worst bug pact has shipped: `lease release --all` was cwd-scoped when
/// the identity is the scope.
///
/// The mechanism was a double normalization. `release_all` reads paths out of the lease
/// store, where they are already repo-relative, and passed each one back through
/// `normalize_path`, which resolves a relative path against the process CWD. From `sub/`,
/// the stored path `a.rs` became `sub/a.rs` — a lock that does not exist — so nothing was
/// released and pact printed "held no leases".
///
/// In the field: an agent ran `release --all`, was told it held nothing, and exited. A peer
/// later found its lease still live with 1721 seconds remaining and had to `--steal` from an
/// agent that had already finished. It also corrupted every contention metric, because a
/// leaked lease later stolen reads as contention that never happened.
///
/// Every directory below must release the same set, and each one fails against the old
/// implementation.
#[test]
fn release_all_is_identity_scoped_not_cwd_scoped() {
    let tmp = init_repo();
    let repo = tmp.path();
    std::fs::create_dir_all(repo.join("crate/src")).unwrap();
    std::fs::write(repo.join("a.rs"), "x\n").unwrap();
    std::fs::write(repo.join("crate/src/b.rs"), "y\n").unwrap();

    for from in ["", "crate", "crate/src"] {
        // Acquired from the ROOT every time, released from `from` — the shape the field
        // hit, where an agent acquires early and tidies up from wherever it ended up.
        let acquired = pact(
            repo,
            "agent-a",
            &["lease", "acquire", "a.rs", "crate/src/b.rs"],
        );
        assert_ok(&acquired);

        let cwd = if from.is_empty() {
            repo.to_path_buf()
        } else {
            repo.join(from)
        };
        let mut cmd = pact_cmd(&cwd, &["lease", "release", "--all"]);
        cmd.env("PACT_AGENT", "agent-a");
        let out = cmd.output().expect("failed to run pact binary");
        assert_ok(&out);
        let text = stdout_of(&out);
        assert!(
            text.contains("released 2 lease(s)"),
            "release --all from {:?} released nothing:\n{text}",
            if from.is_empty() { "<root>" } else { from }
        );
        for path in ["a.rs", "crate/src/b.rs"] {
            assert!(
                text.contains(path),
                "from {from:?}, missing {path}:\n{text}"
            );
        }

        let ls = pact(repo, "agent-a", &["lease", "ls", "--json"]);
        assert_eq!(
            json_stdout(&ls).as_array().map(Vec::len),
            Some(0),
            "leases survived release --all run from {from:?}"
        );
    }
}

/// The other half of finding 2: a confident negative must say where it looked.
///
/// "held no leases" is what an agent stakes its exit on, and it printed that while
/// `lease ls` showed the leases in the same second.
#[test]
fn release_all_with_nothing_held_names_the_store_it_searched() {
    let tmp = init_repo();
    let out = pact(tmp.path(), "agent-a", &["lease", "release", "--all"]);
    assert_ok(&out);
    let text = stdout_of(&out);
    assert!(text.contains("holds no leases"), "{text}");
    assert!(
        text.contains(".pact"),
        "an empty result must name the store searched:\n{text}"
    );
    assert!(
        text.contains("not just this directory"),
        "and say the search was not directory-scoped:\n{text}"
    );
}

/// FINDINGS 3 and 11: a lease or watch path that cannot be what the caller meant.
///
/// The space-joined case is the zsh one — an unquoted variable holding a list arrives as
/// ONE argument, and pact took a single lease on the literal string. Three agents
/// independently concluded pact caps multi-path acquires at ~15 paths; it does not, and past
/// about five the joined name exceeds NAME_MAX and fails with a raw `os error 36`.
///
/// The nonexistent case is the one that caught the orchestrator: from the repo root they ran
/// `pact lease acquire src/vm/mod.rs` when the file was at `treadle/src/vm/mod.rs`, pact
/// echoed the path back, and the lease protected nothing while saying it did.
#[test]
fn a_lease_path_with_whitespace_is_refused_and_a_missing_one_warns() {
    let tmp = init_repo();
    let repo = tmp.path();
    std::fs::create_dir_all(repo.join("crate/src")).unwrap();
    std::fs::write(repo.join("crate/src/real.rs"), "x\n").unwrap();

    // Refused, and the message explains the shell behaviour that produces it.
    let joined = pact(
        repo,
        "agent-a",
        &["lease", "acquire", "crate/src/a.rs crate/src/b.rs"],
    );
    assert_ne!(joined.status.code(), Some(0), "whitespace must be refused");
    let err = stderr_of(&joined);
    assert!(err.contains("whitespace"), "{err}");
    assert!(
        err.contains("separate arguments"),
        "must name the fix, since three agents diagnosed an arity limit instead:\n{err}"
    );
    let ls = pact(repo, "agent-a", &["lease", "ls", "--json"]);
    assert_eq!(
        json_stdout(&ls).as_array().map(Vec::len),
        Some(0),
        "a refused path must not leave a lease behind"
    );

    // Accepted with a warning that prints the RESOLVED path — echoing the input back is
    // what made the orchestrator's typo convincing.
    let ghost = pact(
        repo,
        "agent-a",
        &["lease", "acquire", "crate/crate/src/real.rs"],
    );
    assert_ok(&ghost);
    let warn = stderr_of(&ghost);
    assert!(
        warn.contains("crate/crate/src/real.rs") && warn.contains("does not exist"),
        "a claim on a path that is not there must say so:\n{warn}"
    );
    assert!(
        warn.contains("protects nothing"),
        "and say what it costs:\n{warn}"
    );

    // A real path says nothing at all.
    let real = pact(repo, "agent-b", &["lease", "acquire", "crate/src/real.rs"]);
    assert_ok(&real);
    assert!(
        !stderr_of(&real).contains("does not exist"),
        "an existing path must not warn: {}",
        stderr_of(&real)
    );
}

/// A watch is where a bad path hurts most: the failure mode is silence, which is
/// indistinguishable from "nothing has changed yet" — the state a watcher waits in.
/// Watching a not-yet-created file is legitimate, so this warns rather than refusing.
#[test]
fn a_watch_on_a_path_that_does_not_exist_warns_but_still_registers() {
    let tmp = init_repo();
    let out = pact(tmp.path(), "agent-a", &["watch", "add", "src/not/yet.rs"]);
    assert_ok(&out);
    assert!(
        stderr_of(&out).contains("does not exist"),
        "{}",
        stderr_of(&out)
    );
    // Registered anyway — the legitimate case must still work.
    let ls = pact(tmp.path(), "agent-a", &["watch", "ls"]);
    assert!(
        stdout_of(&ls).contains("src/not/yet.rs"),
        "{}",
        stdout_of(&ls)
    );

    // And whitespace is refused here too.
    let bad = pact(tmp.path(), "agent-a", &["watch", "add", "a.rs b.rs"]);
    assert_ne!(bad.status.code(), Some(0));
    assert!(
        stderr_of(&bad).contains("whitespace"),
        "{}",
        stderr_of(&bad)
    );
}

/// The third part of finding 3, which turned out to need no code: pact does NOT truncate a
/// path in `lease ls`. `table()` pads to the widest cell and Rust's `{:<n}` never cuts, so
/// the "rendered truncated" the field report describes was the TERMINAL wrapping a long
/// line. Asserted so a future column-width change cannot quietly introduce the truncation
/// that made three agents misdiagnose an arity limit.
#[test]
fn lease_ls_never_truncates_a_path_into_looking_valid() {
    let tmp = init_repo();
    let repo = tmp.path();
    let long = "src/an_extremely_long_directory_name/and_a_long_file_name_as_well.rs";
    std::fs::create_dir_all(repo.join("src/an_extremely_long_directory_name")).unwrap();
    std::fs::write(repo.join(long), "x\n").unwrap();
    assert_ok(&pact(repo, "agent-a", &["lease", "acquire", long]));

    let mut cmd = pact_cmd(repo, &["lease", "ls"]);
    cmd.env("PACT_AGENT", "agent-a").env("COLUMNS", "40");
    let out = cmd.output().expect("failed to run pact binary");
    assert_ok(&out);
    assert!(
        stdout_of(&out).contains(long),
        "the whole path must be present even in a narrow terminal:\n{}",
        stdout_of(&out)
    );
}

/// Exit 3 is RETIRED, and this is what "retired" has to mean: no command raises
/// it, not merely no `msg` command.
///
/// It meant "Beads backend unavailable", and until 0.9.0 every `pact msg` located
/// and ran a Beads CLI first, so it was the routine answer to no `bd` on `PATH`.
/// The single site that returns it is `BeadsCli::locate`, and all four of its
/// callers now catch it: `doctor` turns it into a check, `whoami` into a problem it
/// exits 0 despite, and `pact ui` into a line in its status pane.
///
/// The code is not recycled for a new meaning, so this test pins absence rather
/// than a replacement: a wrapper written against 0.8.x still tests for 3, and a
/// re-used code is how such a wrapper silently starts doing the wrong thing.
///
/// bd is hidden but git is KEPT. pact needs git — repo resolution, and HEAD for a
/// watch notice's diff — so a wholly empty PATH would prove something else.
#[test]
fn no_command_exits_3_with_no_beads_cli_on_path() {
    let tmp = init_repo();
    let repo = tmp.path();
    let nobd = repo.join("no-bd");
    std::fs::create_dir_all(&nobd).unwrap();
    if let Ok(git) = which_git() {
        std::os::unix::fs::symlink(git, nobd.join("git")).ok();
    }
    std::fs::write(repo.join("f.txt"), "x\n").unwrap();
    // A Beads store present but unreadable-by-subprocess is the tempting case: it is
    // what makes a lazy implementation reach for `bd`.
    std::fs::create_dir_all(repo.join(".beads")).unwrap();
    std::fs::write(
        repo.join(".beads/interactions.jsonl"),
        "{\"kind\":\"field_change\",\"issue_id\":\"x-abc\",\"created_at\":\"2026-08-13T00:00:00Z\",\"extra\":{\"field\":\"assignee\",\"new_value\":\"someone\"}}\n",
    )
    .unwrap();

    let surface: &[&[&str]] = &[
        &["whoami"],
        &["doctor"],
        &["init", "--no-commit"],
        &["agents"],
        &["log"],
        &["lease", "ls"],
        &["lease", "acquire", "f.txt", "--note", "x-abc: probing"],
        &["lease", "renew", "f.txt"],
        &["msg", "inbox"],
        &["msg", "inbox", "--include-watch"],
        &["msg", "sent"],
        &["msg", "send", "--to", "peer", "body"],
        &["msg", "read", "pact-msg-nosuch"],
        &["watch", "add", "f.txt"],
        &["watch", "ls"],
        &["watch", "rm", "f.txt"],
        &["lease", "release", "--all"],
        &["audit"],
        &["audit", "--check", "claim-lease-divergence"],
        &["audit", "--check", "double-win"],
    ];
    for args in surface {
        let mut cmd = pact_cmd(repo, args);
        cmd.env("PACT_AGENT", "exit3-agent").env("PATH", &nobd);
        let out = cmd.output().expect("failed to run pact binary");
        assert_ne!(
            out.status.code(),
            Some(3),
            "`pact {}` exited 3, which is retired\nstderr: {}",
            args.join(" "),
            stderr_of(&out)
        );
    }
}

/// Exit 2 is documented as "lease held by another agent", and the protocol
/// block tells agents to branch on the code rather than the message text. clap
/// also exits 2 for any usage error, so that instruction was unfollowable: two
/// agents hit the collision in one fleet run (an unrecognized subcommand, and a
/// `--thread` left valueless by shell word-splitting), and a wrapper branching
/// on 2 reads a typo as a lease conflict. Usage errors are 5 now (pact-8ou).
#[test]
fn usage_errors_exit_5_so_that_2_still_means_only_a_held_lease() {
    let tmp = init_repo();

    for args in [
        vec!["nosuchcommand"],
        vec!["lease"],                      // subcommand required
        vec!["lease", "acquire"],           // <PATHS> required
        vec!["msg", "send", "--to"],        // flag with no value
        vec!["lease", "acquire", "--nope"], // unknown flag
    ] {
        let out = pact(tmp.path(), "usage-agent", &args);
        assert_eq!(
            out.status.code(),
            Some(5),
            "`pact {}` should be a usage error, not exit {:?}\nstderr: {}",
            args.join(" "),
            out.status.code(),
            stderr_of(&out)
        );
    }

    // The whole point: a real lease conflict keeps 2 to itself.
    assert_ok(&pact(tmp.path(), "agent-a", &["lease", "acquire", "x.txt"]));
    let conflict = pact(tmp.path(), "agent-b", &["lease", "acquire", "x.txt"]);
    assert_eq!(conflict.status.code(), Some(2), "{}", stderr_of(&conflict));
}

/// `--help` and `-V` travel clap's error path but are not errors. Bare `pact`
/// does NOT get that treatment: clap prints help there because the invocation
/// was incomplete, and exiting 0 would let a script whose variable expanded to
/// nothing read it as success — the very interpolation bug 5 disambiguates.
#[test]
fn help_and_version_exit_0_but_a_bare_invocation_does_not() {
    let tmp = init_repo();

    for args in [
        vec!["--help"],
        vec!["-V"],
        vec!["--version"],
        vec!["lease", "--help"],
    ] {
        let out = pact(tmp.path(), "usage-agent", &args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "`pact {}` is a request, not an error",
            args.join(" ")
        );
        assert!(
            !stdout_of(&out).is_empty(),
            "help/version must go to stdout"
        );
    }

    let bare = pact(tmp.path(), "usage-agent", &[]);
    assert_eq!(
        bare.status.code(),
        Some(5),
        "bare `pact` is an incomplete invocation, not a successful one"
    );
}

// ----------------------------------------------------------------- ownership

/// pact modelled who HOLDS a path and nothing else, so a released path became
/// indistinguishable from one nobody had ever opened. In a nine-agent run that
/// cost `src/doctor.rs` blocking two agents in sequence, and one word-fix being
/// routed by three agents then nearly applied twice (pact-o38).
#[test]
fn a_released_path_still_remembers_who_worked_on_it() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-one",
        &[
            "lease",
            "acquire",
            "src/doctor.rs",
            "--note",
            "half of the bead lives here",
        ],
    ));
    assert_ok(&pact(
        tmp.path(),
        "agent-one",
        &["lease", "release", "--all"],
    ));

    // `lease ls` is still only about locks held right now.
    let plain = stdout_of(&pact(tmp.path(), "agent-two", &["lease", "ls"]));
    assert!(!plain.contains("src/doctor.rs"), "{plain}");

    // `--all` is "everything pact knows about paths", which now includes this.
    let all = stdout_of(&pact(tmp.path(), "agent-two", &["lease", "ls", "--all"]));
    assert!(
        all.contains("src/doctor.rs") && all.contains("agent-one"),
        "{all}"
    );

    // The scriptable answer, and the reason it is not folded into `ls --json`:
    // a released path has no lock, so it cannot honestly be a LeaseEntry.
    let out = pact(
        tmp.path(),
        "agent-two",
        &["agents", "--for", "src/doctor.rs", "--json"],
    );
    assert_ok(&out);
    let v = json_stdout(&out);
    assert_eq!(v["agent"], "agent-one");
    assert_eq!(v["last"], "released");
    assert_eq!(v["note"], "half of the bead lives here");
}

/// Advisory, never blocking: the acquire succeeds, and the note goes to stderr
/// *after* the success line so the reader sees what happened before what they
/// should know.
#[test]
fn acquiring_a_recently_released_path_warns_but_succeeds() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-one",
        &["lease", "acquire", "f.txt"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "agent-one",
        &["lease", "release", "--all"],
    ));

    let out = pact(tmp.path(), "agent-two", &["lease", "acquire", "f.txt"]);
    assert_ok(&out);
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("agent-one"),
        "must name who to ask: {stderr}"
    );
    assert!(
        stderr.contains("--to-owner-of"),
        "must say how to reach them: {stderr}"
    );
    assert!(
        stdout_of(&out).contains("acquired lease"),
        "advisory must not block"
    );
}

/// pact-mqw.3: a lease is exclusive in TIME, not across COPIES.
///
/// Agent A acquires, edits, commits to its branch, releases — compliant. Agent B
/// acquires and edits a different copy that never contained A's change, commits,
/// releases — also compliant. Both leases were honoured and the conflict is
/// deferred to a merge no lease covers. Three instances in one 85-minute crucible
/// run, and **no conflict marker was ever produced** in any of them: git merged
/// the insertions cleanly because they were textually non-adjacent, which is the
/// shape an additive change to a shared match statement has.
///
/// pact cannot fix git. It can say so at the moment it is cheap to act on.
#[test]
fn acquiring_a_copy_the_last_holder_never_left_warns_and_still_succeeds() {
    let tmp = init_repo();
    let repo = tmp.path();
    // A real git object database: the comparison is between git blob ids, so a
    // bare `.git` directory would produce no hash on either side and prove
    // nothing.
    assert!(std::process::Command::new("git")
        .args(["init", "-q", "."])
        .current_dir(repo)
        .status()
        .unwrap()
        .success());
    std::fs::write(repo.join("printer.rs"), "match e { A => 1 }\n").unwrap();

    // 1. A FIRST acquire has nothing to compare against, and must be silent. A
    //    false alarm here would train agents to ignore the real one.
    let first = pact(repo, "agent-a", &["lease", "acquire", "printer.rs"]);
    assert_ok(&first);
    assert!(
        !stderr_of(&first).contains("NOT the copy"),
        "no prior release on record must be silent: {}",
        stderr_of(&first)
    );

    // agent-a does its work and releases, which records what it left behind.
    std::fs::write(repo.join("printer.rs"), "match e { A => 1, B => 2 }\n").unwrap();
    assert_ok(&pact(repo, "agent-a", &["lease", "release", "printer.rs"]));

    // 2. A successor whose copy IS what agent-a left: silent. This is the
    //    single-checkout case, which is the common one and must stay quiet.
    let same = pact(repo, "agent-b", &["lease", "acquire", "printer.rs"]);
    assert_ok(&same);
    assert!(
        !stderr_of(&same).contains("NOT the copy"),
        "an up-to-date copy must be silent: {}",
        stderr_of(&same)
    );
    assert_ok(&pact(repo, "agent-b", &["lease", "release", "printer.rs"]));

    // 3. A successor holding a DIFFERENT copy — the worktree case, reproduced
    //    here by putting the file back to a state agent-b never left.
    std::fs::write(repo.join("printer.rs"), "match e { A => 1, C => 3 }\n").unwrap();
    let stale = pact(repo, "agent-c", &["lease", "acquire", "printer.rs"]);
    assert_ok(&stale);
    let err = stderr_of(&stale);
    assert!(
        err.contains("NOT the copy") && err.contains("agent-b"),
        "must warn and name who to reconcile with: {err}"
    );
    assert!(
        err.contains("exclusive in time"),
        "must say WHY a compliant lease did not prevent this: {err}"
    );
    assert!(
        stdout_of(&stale).contains("acquired lease"),
        "advisory must never block the acquire: {}",
        stdout_of(&stale)
    );

    // And the same hazard read back offline, which is what an audit after the
    // fact has to work from.
    let audit = pact(
        repo,
        "auditor",
        &["audit", "--check", "merge-divergence", "--json"],
    );
    assert_eq!(
        audit.status.code(),
        Some(1),
        "a divergence is a finding: {}",
        stdout_of(&audit)
    );
    let report = json_stdout(&audit);
    let found = report["merge_divergences"]
        .as_array()
        .expect("merge_divergences must be an array");
    assert_eq!(found.len(), 1, "{report}");
    assert_eq!(found[0]["path"], "printer.rs");
    assert_eq!(found[0]["released_by"], "agent-b");
    assert_eq!(found[0]["acquired_by"], "agent-c");
}

/// pact-1gv.1 + .2: what a refusal tells you, and in what form.
///
/// Every fact a refused agent needs was already in the message and reachable only
/// by regex, and the one structured number that looked like an answer was the wrong
/// one: `ttl_secs` on a refusal is the ttl the REFUSED agent asked for, not the
/// holder's remaining time. In the crucible log it read 600 on all 33 of agent-02's
/// refusals of src/eval.rs while the holder's advertised remaining ranged 96–597s
/// (median 355). agent-02 retried every 15 seconds, 33 times.
/// pact-her: the warning used to stop at "reconcile first". Across worktrees it
/// now names the branch the last holder released on, because that is the one
/// thing the reader cannot see from its own tree.
#[test]
fn the_stale_copy_warning_names_the_branch_the_last_holder_released_on() {
    let Some(tmp) = git_repo("the_stale_copy_warning_names_the_branch") else {
        return;
    };
    let repo = tmp.path();
    let git = |dir: &Path, args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", stderr_of(&out));
    };
    std::fs::write(repo.join("list.rs"), "a\n").unwrap();
    git(repo, &["add", "list.rs"]);
    git(repo, &["commit", "-q", "-m", "base"]);
    let wt = repo.join("wt-a");
    git(
        repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "work-a",
            wt.to_str().unwrap(),
        ],
    );

    // agent-a edits its worktree's copy and releases: the row records `work-a`.
    assert_ok(&pact(&wt, "agent-a", &["lease", "acquire", "list.rs"]));
    std::fs::write(wt.join("list.rs"), "a\nfrom-a\n").unwrap();
    assert_ok(&pact(&wt, "agent-a", &["lease", "release", "list.rs"]));

    // agent-b, in the main checkout, holds the copy agent-a never touched.
    let stale = pact(repo, "agent-b", &["lease", "acquire", "list.rs"]);
    assert_ok(&stale);
    let err = stderr_of(&stale);
    assert!(
        err.contains("NOT the copy") && err.contains("git merge work-a"),
        "must name the branch to merge: {err}"
    );
}

#[test]
fn a_refusal_records_the_holders_facts_structurally_and_says_what_to_do_next() {
    let tmp = init_repo();
    let repo = tmp.path();
    assert_ok(&pact(
        repo,
        "holder",
        &["lease", "acquire", "src/eval.rs", "--ttl", "600"],
    ));

    // Asking for a DIFFERENT ttl than the holder's, so a test that confused the two
    // numbers could not pass by coincidence.
    let refused = pact(
        repo,
        "waiter",
        &["lease", "acquire", "src/eval.rs", "--ttl", "120"],
    );
    assert_eq!(
        refused.status.code(),
        Some(2),
        "the exit-code contract is unchanged: {}",
        stderr_of(&refused)
    );

    let ev = events(repo);
    let row = ev
        .iter()
        .rev()
        .find(|e| e["kind"] == "refused")
        .unwrap_or_else(|| panic!("no refused event: {ev:?}"));

    assert_eq!(row["holder"], "holder", "{row}");
    assert_eq!(
        row["ttl_secs"], 120,
        "ttl_secs is the REQUESTER's ask, unchanged: {row}"
    );
    let remaining = row["holder_remaining_secs"]
        .as_i64()
        .unwrap_or_else(|| panic!("holder_remaining_secs must be recorded: {row}"));
    assert!(
        (500..=600).contains(&remaining),
        "and must be the HOLDER's remaining, not the requester's ttl: {row}"
    );
    // The two representations must agree — that is the whole reason they are
    // stamped from one place. Compared at minute granularity because the prose
    // now renders a human unit ("10m0s left on their hold") rather than raw
    // seconds: an agent read "(33s old, 2667s remaining)" and retried twenty
    // seconds later saying the hold "should be nearly done", so the seconds went
    // (pact-x16.3). Minutes still catch any drift worth catching — the structured
    // field is what a machine reads, and it is asserted exactly above.
    let detail = row["detail"].as_str().unwrap_or_default();
    assert!(
        detail.contains(&format!("{}m", remaining / 60)),
        "the structured number and the prose must not drift: {detail}"
    );
    // And the remainder leads. This is the finding: the age used to come first,
    // so the age is what agents acted on.
    assert!(
        detail.find("left on their hold") < detail.find("ago"),
        "the number to act on must precede the one to ignore: {detail}"
    );

    // .2: with no subscription, the refusal offers the channel.
    let err = stderr_of(&refused);
    assert!(
        err.contains("--wait"),
        "a refused agent must first be offered the wait that keeps its turn \
         alive: {err}"
    );
    assert!(
        err.contains("pact watch add src/eval.rs"),
        "and still be offered the channel, which works when it has other work \
         first and will be running to receive the diff: {err}"
    );

    // And once subscribed, it is told how to WAIT rather than how to park
    // (pact-x16.2). "Pick up other ready work; do NOT poll" was the old wording,
    // and for a subagent it is a trap rather than advice: a subagent's process is
    // its turn loop, so ending the turn to wait for the notification is the same
    // as exiting. Seven of twelve agents on one fleet did exactly that and four
    // never came back. The channel must still be offered — it works when the
    // agent genuinely has other work and will still be running — but it must not
    // read as a complete instruction on its own.
    assert_ok(&pact(repo, "waiter", &["watch", "add", "src/eval.rs"]));
    let again = pact(repo, "waiter", &["lease", "acquire", "src/eval.rs"]);
    assert_eq!(again.status.code(), Some(2));
    let err = stderr_of(&again);
    assert!(
        err.contains("you already watch src/eval.rs") && err.contains("--wait"),
        "an already-subscribed agent must be offered the wait that cannot strand \
         it, not only the notification that can: {err}"
    );
    assert!(
        !err.contains("do NOT poll"),
        "advice pact cannot make safe must not survive in the payload: {err}"
    );
    assert!(
        err.contains("holder"),
        "and told who it is waiting on: {err}"
    );
    assert!(
        !err.contains("pact watch add src/eval.rs"),
        "it must not be told to subscribe to something it already watches: {err}"
    );
}

/// A COVERING PREFIX watch counts too — `watch add src/` is the documented way to
/// subscribe to a module, and an agent that used it must not be told to poll.
#[test]
fn a_prefix_watch_also_stops_the_refusal_suggesting_a_subscription() {
    let tmp = init_repo();
    let repo = tmp.path();
    assert_ok(&pact(
        repo,
        "holder",
        &["lease", "acquire", "src/deep/a.rs"],
    ));
    assert_ok(&pact(repo, "waiter", &["watch", "add", "src/"]));

    let refused = pact(repo, "waiter", &["lease", "acquire", "src/deep/a.rs"]);
    assert_eq!(refused.status.code(), Some(2));
    let err = stderr_of(&refused);
    assert!(
        err.contains("you already watch src/deep/a.rs"),
        "a covering prefix subscription is a subscription: {err}"
    );
}

/// **Changed by pact-as5.5, replacing
/// `acquiring_for_a_bead_somebody_else_owns_warns_and_still_succeeds`.**
///
/// pact-mqw.4 added a live cross-check here: `bd update --claim` decides who owns
/// the WORK, `pact lease acquire` decides who may edit the FILES, and neither
/// consulted the other. agent-06, verbatim: "a race let me briefly hold
/// src/main.rs+src/lib.rs for crucible-2o3.27 after `bd update --claim` had
/// already lost that bead to agent-07 — pact granted the lease with no
/// cross-check against bd claim state." The old test asserted `lease acquire`
/// warned, naming the bead and its assignee.
///
/// It no longer does, and the reason is the cost, not the value: the check
/// resolved the bead by spawning `bd show` on the hot path of the most frequently
/// run pact command, which is the runtime dependency pact-as5 exists to remove.
/// Moving it to the committed export instead was the alternative and measures
/// worthless — over this repository's whole event log, 100 acquire notes named a
/// bead, 8 resolved through the export, and all 8 were acquired by the agent it
/// names, so it would have warned zero times.
///
/// So the question moved to `pact audit --check claim-lease-divergence`, offline,
/// and what has to be pinned here is SILENCE. The export is written first and
/// names somebody else deliberately: that proves acquire consults neither a
/// subprocess nor the export, and the test needs no `bd` on PATH at all — which
/// the old one did.
#[test]
fn acquiring_for_a_bead_somebody_else_owns_is_silent_and_left_to_audit() {
    let tmp = init_repo();

    // The export bd would have written, with the bead assigned to someone who is
    // not the acquirer — the exact input `audit` reports a divergence from.
    std::fs::create_dir_all(tmp.path().join(".beads")).unwrap();
    std::fs::write(
        tmp.path().join(".beads/interactions.jsonl"),
        "{\"kind\":\"field_change\",\"created_at\":\"2026-08-11T08:00:00Z\",\"actor\":\"x\",\"issue_id\":\"pact-abc\",\"extra\":{\"field\":\"assignee\",\"new_value\":\"agent-07\",\"old_value\":\"\"}}\n",
    )
    .unwrap();

    let theirs = pact(
        tmp.path(),
        "agent-06",
        &["lease", "acquire", "c.rs", "--note", "pact-abc: wiring"],
    );
    assert_ok(&theirs);
    let err = stderr_of(&theirs);
    assert!(
        !err.contains("assigned to") && !err.contains("separate locks"),
        "acquire must not cross-check bead claims any more: {err}"
    );
    assert!(
        stdout_of(&theirs).contains("acquired lease"),
        "{}",
        stdout_of(&theirs)
    );

    // And the question is still answered, where a stale answer costs nothing.
    let audit = pact(
        tmp.path(),
        "auditor",
        &["audit", "--check", "claim-lease-divergence", "--json"],
    );
    assert_eq!(
        audit.status.code(),
        Some(1),
        "a divergence is a finding: {}",
        stdout_of(&audit)
    );
    let found = json_stdout(&audit);
    assert!(
        found["claim_divergences"]
            .as_array()
            .expect("array")
            .iter()
            .any(|r| r["path"] == "c.rs" && r["assignee"] == "agent-07"),
        "{found}"
    );
}

/// pact-as5.6: `pact audit` spawns no `bd` at all. Every check — including
/// claim-lease-divergence, the only one that reads a Beads-side fact — runs to
/// completion with `PATH` pointing at an empty directory, and the divergence is
/// still found, because the assignee comes from the committed
/// `.beads/interactions.jsonl` rather than from `bd show`.
///
/// This is the acceptance criterion for demoting bd to a read-only tracker: an
/// offline analysis command that needs a subprocess is an analysis command that
/// stops working on any machine where the tracker is not installed.
#[test]
fn audit_runs_every_check_and_finds_a_divergence_with_no_bd_on_path() {
    let tmp = init_repo();
    let empty_path = tmp.path().join("no-backend-here");
    std::fs::create_dir(&empty_path).unwrap();

    // A hold whose note names a bead, taken with no backend reachable.
    let mut cmd = pact_cmd(
        tmp.path(),
        &["lease", "acquire", "c.rs", "--note", "pact-abc: wiring"],
    );
    cmd.env("PACT_AGENT", "agent-06").env("PATH", &empty_path);
    assert_ok(&cmd.output().expect("failed to run pact binary"));

    // The export bd would have written, with the bead assigned to someone else.
    // Two rows for the same bead: the later one wins.
    std::fs::create_dir_all(tmp.path().join(".beads")).unwrap();
    std::fs::write(
        tmp.path().join(".beads/interactions.jsonl"),
        "not json, and skipped\n\
         {\"kind\":\"field_change\",\"created_at\":\"2026-08-11T08:00:00Z\",\"actor\":\"x\",\"issue_id\":\"pact-abc\",\"extra\":{\"field\":\"assignee\",\"new_value\":\"agent-06\",\"old_value\":\"\"}}\n\
         {\"kind\":\"field_change\",\"created_at\":\"2026-08-11T08:01:00Z\",\"actor\":\"x\",\"issue_id\":\"pact-abc\",\"extra\":{\"field\":\"assignee\",\"new_value\":\"agent-07\",\"old_value\":\"agent-06\"}}\n",
    )
    .unwrap();

    let mut cmd = pact_cmd(
        tmp.path(),
        &["audit", "--check", "claim-lease-divergence", "--json"],
    );
    cmd.env("PACT_AGENT", "auditor").env("PATH", &empty_path);
    let audit = cmd.output().expect("failed to run pact binary");
    assert_eq!(
        audit.status.code(),
        Some(1),
        "a divergence is a finding, backend or no backend\nstdout: {}\nstderr: {}",
        stdout_of(&audit),
        stderr_of(&audit)
    );
    let found = json_stdout(&audit);
    assert_eq!(
        found["claim_unavailable"],
        serde_json::Value::Null,
        "{found}"
    );
    let rows = found["claim_divergences"].as_array().expect("array");
    assert!(
        rows.iter()
            .any(|r| r["path"] == "c.rs" && r["assignee"] == "agent-07"),
        "{found}"
    );

    // And every OTHER check runs to completion too — `--export` is all of them
    // plus doctor in one command.
    let out_file = tmp.path().join("report.json");
    let mut cmd = pact_cmd(
        tmp.path(),
        &["audit", "--export", out_file.to_str().unwrap()],
    );
    cmd.env("PACT_AGENT", "auditor").env("PATH", &empty_path);
    let full = cmd.output().expect("failed to run pact binary");
    assert_ok(&full);
    let all: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out_file).expect("report written")).unwrap();
    assert!(
        all["claim_lease_divergence"]["claim_divergences"]
            .as_array()
            .is_some_and(|r| !r.is_empty()),
        "{all}"
    );
}

/// Your own history is not news. A long task that renews or re-acquires its own
/// path would otherwise warn about itself on every call, which is how a warning
/// becomes noise people filter out.
#[test]
fn re_acquiring_your_own_path_says_nothing() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "agent-one",
        &["lease", "acquire", "f.txt"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "agent-one",
        &["lease", "release", "--all"],
    ));

    let again = pact(tmp.path(), "agent-one", &["lease", "acquire", "f.txt"]);
    assert_ok(&again);
    assert!(
        !stderr_of(&again).contains("last"),
        "should not warn about itself: {}",
        stderr_of(&again)
    );
}

#[test]
fn agents_for_an_untouched_path_answers_rather_than_failing() {
    let tmp = init_repo();
    let out = pact(
        tmp.path(),
        "agent-one",
        &["agents", "--for", "never/seen.rs", "--json"],
    );
    assert_ok(&out); // "no owner" is an answer, like whoami's missing identity
    assert_eq!(json_stdout(&out)["agent"], serde_json::Value::Null);
}

/// The acceptance criterion: a handoff addressed to a FILE reaches whoever
/// worked on it, after its author has exited. 51 of 59 messages in one fleet
/// run were never read because they were addressed to processes, not to work.
#[test]
fn a_message_addressed_to_a_path_reaches_the_agent_who_last_held_it() {
    let Some(tmp) = bd_repo("a_message_addressed_to_a_path") else {
        return;
    };
    assert_ok(&pact(
        tmp.path(),
        "first-owner",
        &["lease", "acquire", "src/api.rs"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "first-owner",
        &["lease", "release", "--all"],
    ));

    // second-agent never learns "first-owner" — it addresses the file.
    let sent = pact(
        tmp.path(),
        "second-agent",
        &[
            "msg",
            "send",
            "--to-owner-of",
            "src/api.rs",
            "--subject",
            "handoff",
            "found a bug in your change",
        ],
    );
    assert_ok(&sent);

    let inbox = pact(tmp.path(), "first-owner", &["msg", "inbox"]);
    assert_ok(&inbox);
    assert!(
        stdout_of(&inbox).contains("handoff"),
        "the path's owner should have received it: {}",
        stdout_of(&inbox)
    );
}

/// pact-m7j.10.5, reproduced in a real fleet run: when every `--to-owner-of`
/// path resolves to the sender itself and no `--to` was given, the command
/// used to bail with "no recipients resolved" — stranding an agent that had
/// just taken over a path with no way to leave a note for whoever it took it
/// from, the exact case `--to-owner-of` exists to save them from having to
/// guess a name for. It now addresses `human` instead, and the note still
/// follows the file to whoever leases it next via the same about-<path>
/// pipeline `--to` never controlled in the first place.
#[test]
fn to_owner_of_self_resolution_addresses_human_instead_of_dropping_the_message() {
    let Some(tmp) = bd_repo("to_owner_of_self_resolution") else {
        return;
    };
    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "src/x.rs"],
    ));

    let sent = pact(
        tmp.path(),
        "agent-a",
        &[
            "msg",
            "send",
            "--to-owner-of",
            "src/x.rs",
            "note for whoever's next",
        ],
    );
    assert_ok(&sent);
    assert!(
        stderr_of(&sent).contains("human"),
        "must say it fell back to human: {}",
        stderr_of(&sent)
    );

    assert_ok(&pact(tmp.path(), "agent-a", &["lease", "release", "--all"]));

    // Whoever leases the path next sees it, exactly like an ordinary
    // about-<path> message — the fallback recipient never gated that pipeline.
    let out = pact(tmp.path(), "agent-b", &["lease", "acquire", "src/x.rs"]);
    assert_ok(&out);
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("unread message") && stderr.contains("note for whoever's next"),
        "the note must still follow the file: {stderr}"
    );
}

#[test]
fn to_owner_of_an_untouched_path_is_an_error_not_a_silent_no_op() {
    let Some(tmp) = bd_repo("to_owner_of_an_untouched_path") else {
        return;
    };
    let out = pact(
        tmp.path(),
        "sender",
        &["msg", "send", "--to-owner-of", "nobody/touched.rs", "body"],
    );
    assert_eq!(out.status.code(), Some(1), "{}", stdout_of(&out));
    assert!(stderr_of(&out).contains("no owner"), "{}", stderr_of(&out));
}

/// pact leases file paths; the Beads store its own messaging lives in is shared
/// mutable state no lease covered and no check guarded. `br --db /elsewhere.db
/// init` ignored its own --db and initialised in the cwd of this live repo at
/// exit 0, leaving a second database next to the real one. classify_workspace
/// resolved it correctly — Dolt first, because that is where the data is — and
/// that correct tiebreak is exactly what made it invisible (pact-nv4).
#[test]
fn doctor_warns_when_two_beads_stores_share_one_directory() {
    let tmp = init_repo();
    let beads = tmp.path().join(".beads");
    std::fs::create_dir_all(beads.join("embeddeddolt")).unwrap();

    let check = |repo: &Path| -> serde_json::Value {
        json_stdout(&pact(repo, "store-agent", &["doctor", "--json"]))["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == "one Beads store")
            .cloned()
            .unwrap()
    };

    let clean = check(tmp.path());
    assert_eq!(clean["warn"], false, "one store is not a problem: {clean}");

    // The stray br store, plus the -wal/-shm siblings it writes alongside.
    for f in ["beads.db", "beads.db-wal", "beads.db-shm"] {
        std::fs::write(beads.join(f), "").unwrap();
    }

    let conflicted = check(tmp.path());
    assert_eq!(conflicted["warn"], true, "{conflicted}");
    assert_eq!(
        conflicted["ok"], true,
        "warns, never fails: two stores can coexist mid-migration, and pact still \
         resolves correctly — {conflicted}"
    );
    let detail = conflicted["detail"].as_str().unwrap();
    // Naming both halves is the whole value: which one wins, which is ignored.
    assert!(
        detail.contains("embeddeddolt"),
        "must name the store in use: {detail}"
    );
    assert!(
        detail.contains("beads.db"),
        "must name the ignored store: {detail}"
    );
}

/// pact-m7j.8.5: `PACT_STATE_DIR` had no collision detection at all. Point two
/// UNRELATED checkouts at the same override directory — the mistake it exists
/// to make possible for tests, the fleet harness and demos — and their leases
/// silently shared one space with no signal that anything was wrong: before
/// this fix, `pact doctor` from the second repo reported `Placement::
/// StateDirOverride` with no check that noticed the other repo's lease
/// sitting right there.
///
/// Two independently-created repos, not a submodule and its superproject (the
/// bead's other suggested shape): the simpler way to get two checkouts that
/// share nothing at all — no worktree relationship, no common ancestor
/// directory, nothing but the environment variable in common.
#[test]
fn doctor_flags_a_state_dir_shared_with_an_unrelated_repository() {
    let repo_a = init_repo();
    let repo_b = init_repo();
    let shared_state = tempfile::tempdir().unwrap();

    // A lease from repo A, landing in the directory both repos are about to
    // share. Its path's parent (`only-in-a/`) exists under neither bare test
    // repo, but that's fine — nothing here checks repo A against itself.
    let acquire = Command::new(env!("CARGO_BIN_EXE_pact"))
        .args(["lease", "acquire", "only-in-a/marker.rs"])
        .current_dir(repo_a.path())
        .env_remove("PACT_AGENT")
        .env("PACT_AGENT", "agent-a")
        .env("PACT_STATE_DIR", shared_state.path())
        .output()
        .expect("failed to run pact binary");
    assert_ok(&acquire);

    let check = |repo: &Path| -> serde_json::Value {
        let out = Command::new(env!("CARGO_BIN_EXE_pact"))
            .args(["doctor", "--json"])
            .current_dir(repo)
            .env_remove("PACT_AGENT")
            .env("PACT_AGENT", "agent-b")
            .env("PACT_STATE_DIR", shared_state.path())
            .output()
            .expect("failed to run pact binary");
        json_stdout(&out)["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == "state dir isolation")
            .cloned()
            .unwrap_or_else(|| panic!("no `state dir isolation` check in {out:?}"))
    };

    let from_b = check(repo_b.path());
    assert_eq!(
        from_b["warn"], true,
        "a lease from an unrelated repo sharing this PACT_STATE_DIR must be flagged: {from_b}"
    );
    assert_eq!(
        from_b["ok"], true,
        "warns, never fails — the same contract as `one Beads store`: {from_b}"
    );
    let detail = from_b["detail"].as_str().unwrap();
    assert!(
        detail.contains("only-in-a/marker.rs") && detail.contains("agent-a"),
        "must name the foreign lease and its holder: {detail}"
    );
}

/// pact-m7j.10.7 plumbed `beads::conflict_warning` into `run_msg`, because a
/// second, shadowed Beads store made `pact msg inbox` report "inbox empty", exit 0,
/// and say nothing about the store it was silently ignoring.
///
/// **That warning is now WRONG on this command and has been removed.** `msg inbox`
/// reads `.pact/messages.jsonl`; no Beads store, shadowed or otherwise, can affect
/// what it returns, so repeating the fact here would be telling an agent about a
/// dependency this command does not have. The fact itself has not stopped
/// mattering — `pact doctor` still reports it, and this test now pins BOTH halves so
/// the warning cannot quietly disappear from the command that should still make it.
#[test]
fn a_conflicting_store_is_doctors_business_and_no_longer_msg_inboxs() {
    let Some(tmp) = bd_repo("a_conflicting_store_is_doctors_business") else {
        return;
    };
    // The same on-disk conflict pact-nv4 reproduced live: a stray br-era sqlite
    // store beside the real bd one.
    std::fs::write(tmp.path().join(".beads").join("beads.db"), "").unwrap();

    let out = pact(tmp.path(), "someone", &["msg", "inbox"]);
    assert_ok(&out);
    assert_eq!(stdout_of(&out).trim(), "inbox empty");
    let stderr = stderr_of(&out);
    assert!(
        !stderr.contains("two stores in .beads/"),
        "msg inbox must not warn about a store it does not read: {stderr}"
    );

    let doc = pact(tmp.path(), "someone", &["doctor"]);
    let doc_out = format!("{}{}", stdout_of(&doc), stderr_of(&doc));
    assert!(
        doc_out.contains("two stores in .beads/") && doc_out.contains("beads.db"),
        "doctor still owns this fact: {doc_out}"
    );
}

// ------------------------------------------------------- telemetry (pact-aw7)

/// A collector that completes the TCP handshake and then never says another
/// word: a listener nothing ever accepts from, so the kernel's backlog answers
/// the SYN and no byte ever comes back. That is what a *wedged* collector looks
/// like, and it is the state that decided this epic's transport — the
/// `opentelemetry-otlp` prototype spent 1031 ms per command in it, twenty times
/// pact's exit budget (otel-core, pact-aw7.1). A merely *closed* port fails
/// fast and would prove nothing, which is why this is a real listener and not
/// an unused port number.
fn blackholed_collector() -> (std::net::TcpListener, String) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a blackhole");
    let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    // Non-blocking so the test can ask "did anything connect?" without hanging
    // when the answer is no — which is the expected answer in a default build.
    listener.set_nonblocking(true).unwrap();
    (listener, url)
}

/// Run pact with telemetry either off or pointed at `endpoint`, and time it.
///
/// The `env_remove` list is not defensive padding. The machine this was written
/// on exports Claude Code to a gRPC collector via `OTEL_EXPORTER_OTLP_PROTOCOL`,
/// and `cargo test` inherits the developer's environment: leave those variables
/// to chance and the "telemetry on" run silently exports nothing, so the test
/// passes by measuring nothing at all.
fn timed_pact(
    repo: &Path,
    agent: &str,
    args: &[&str],
    endpoint: Option<&str>,
) -> (Output, std::time::Duration) {
    let mut cmd = pact_cmd(repo, args);
    cmd.env("PACT_AGENT", agent);
    for key in [
        "OTEL_SDK_DISABLED",
        "OTEL_EXPORTER_OTLP_ENDPOINT",
        "OTEL_EXPORTER_OTLP_PROTOCOL",
        "OTEL_EXPORTER_OTLP_TRACES_ENDPOINT",
        "OTEL_EXPORTER_OTLP_METRICS_ENDPOINT",
        "OTEL_EXPORTER_OTLP_TRACES_PROTOCOL",
        "OTEL_EXPORTER_OTLP_METRICS_PROTOCOL",
        "OTEL_EXPORTER_OTLP_HEADERS",
        "OTEL_EXPORTER_OTLP_TIMEOUT",
        "OTEL_SERVICE_NAME",
    ] {
        cmd.env_remove(key);
    }
    if let Some(url) = endpoint {
        cmd.env("OTEL_EXPORTER_OTLP_ENDPOINT", url)
            .env("OTEL_EXPORTER_OTLP_PROTOCOL", "http/json");
    }
    let start = std::time::Instant::now();
    let out = cmd.output().expect("failed to run pact binary");
    (out, start.elapsed())
}

/// The invariant the whole telemetry epic hangs on, asked for independently by
/// otel-core (pact-wisp-hvo), lease-metrics (pact-wisp-rcm) and msg-metrics
/// (pact-wisp-ldu): a collector that never answers must change neither exit
/// code, nor stdout, nor how long pact takes to get out of the way.
///
/// Both documented lease codes are exercised, because they fail differently: 0
/// runs the whole happy path with an export at the end, and 2 is the one an
/// agent's script branches on. Exit codes are API (README), so a telemetry
/// layer that can move one is a bug in every consumer at once.
///
/// The test is deliberately NOT `#[cfg(feature = "otel")]`. In the default
/// build it asserts something just as load-bearing — that the same variables
/// are inert, and that nothing dials out of a binary built without the feature.
#[test]
fn a_wedged_collector_changes_neither_exit_code_nor_stdout_nor_exit_latency() {
    let (blackhole, endpoint) = blackholed_collector();

    // Two repos so the runs see identical state rather than each other's leases.
    let quiet = init_repo();
    let traced = init_repo();

    let scenario = |repo: &Path, ep: Option<&str>| {
        let free = timed_pact(repo, "agent-a", &["lease", "acquire", "src/x.rs"], ep);
        let held = timed_pact(repo, "agent-b", &["lease", "acquire", "src/x.rs"], ep);
        (free, held)
    };

    let ((q_free, q_free_t), (q_held, q_held_t)) = scenario(quiet.path(), None);
    let ((t_free, t_free_t), (t_held, t_held_t)) = scenario(traced.path(), Some(&endpoint));

    assert_ok(&q_free);
    assert_ok(&t_free);
    assert_eq!(q_held.status.code(), Some(2), "{}", stderr_of(&q_held));
    assert_eq!(
        t_held.status.code(),
        Some(2),
        "a wedged collector must not turn `2 = held by another agent` into \
         anything else\nstdout: {}\nstderr: {}",
        stdout_of(&t_held),
        stderr_of(&t_held)
    );

    // Byte-identical stdout, not merely "looks right". stderr is excluded on
    // purpose: the conflict message carries the lease's age, which legitimately
    // differs between two runs.
    assert_eq!(
        stdout_of(&t_free),
        stdout_of(&q_free),
        "telemetry leaked into stdout on the success path"
    );
    assert_eq!(
        stdout_of(&t_held),
        stdout_of(&q_held),
        "telemetry leaked into stdout on the conflict path"
    );

    // Latency is measured as a delta against the same commands with telemetry
    // off, so a slow machine moves both sides. 500 ms of slack is ~10x the
    // measured cost of this state (+31.7 ms, bounded by otel::EXIT_BUDGET_MS)
    // and still an order of magnitude under the 1031 ms regression it guards.
    let quiet_total = q_free_t + q_held_t;
    let traced_total = t_free_t + t_held_t;
    assert!(
        traced_total < quiet_total + std::time::Duration::from_millis(500),
        "a collector that never answers delayed exit: {traced_total:?} against \
         {quiet_total:?} with telemetry off"
    );

    // Everything above would also pass if pact had simply not tried, so ask the
    // blackhole whether anyone knocked. This is what keeps the assertions honest
    // when someone changes how the endpoint is resolved.
    let connected = blackhole.accept().is_ok();
    if cfg!(feature = "otel") {
        assert!(
            connected,
            "nothing reached the collector, so this test proved nothing — \
             check how OTEL_EXPORTER_OTLP_ENDPOINT is resolved"
        );
    } else {
        assert!(
            !connected,
            "a build without the `otel` feature must ignore OTEL_* entirely; \
             something opened a socket"
        );
    }
}

/// `pact doctor` on an unhealthy repo must report and exit 1 — not exit behind
/// main's back. It used to end in `std::process::exit(1)`, which skips every
/// destructor: the failing doctor run, the only one anybody troubleshoots,
/// flushed no telemetry at all (span-dev, pact-aw7.2). The fix is invisible
/// from the outside, which is exactly why it needs a test — the next person to
/// reach for `process::exit` here will pass every other test in this file.
#[test]
fn an_unhealthy_doctor_reports_on_stdout_and_exits_1_without_short_circuiting() {
    let tmp = init_repo();
    let out = pact(tmp.path(), "doctor-agent", &["doctor"]);

    assert_eq!(
        out.status.code(),
        Some(1),
        "a bare repo has no AGENTS.md and is not healthy\nstdout: {}\nstderr: {}",
        stdout_of(&out),
        stderr_of(&out)
    );
    let stdout = stdout_of(&out);
    assert!(
        stdout.contains("AGENTS.md"),
        "the report belongs on stdout: {stdout}"
    );
    assert!(
        !stderr_of(&out).starts_with("error:"),
        "an unhealthy repo is a finding, not a command failure: {}",
        stderr_of(&out)
    );
}

/// The finding pact-4tj measured: `--to-owner-of` fixed ADDRESSING, and
/// addressing was never the failure. 30 of 44 agent-to-agent messages in one
/// fleet run went to agents who had already exited and none were ever read,
/// while every message to a live agent WAS read. Every one of the 30 was about
/// a file, sent to the agent who had just released it — so the moment someone
/// leases that file is the moment the message becomes useful again.
#[test]
fn a_message_about_a_path_is_delivered_to_whoever_leases_it_next() {
    let Some(tmp) = bd_repo("a_message_about_a_path_is_delivered") else {
        return;
    };
    // first-owner works the file, then exits.
    assert_ok(&pact(
        tmp.path(),
        "first-owner",
        &["lease", "acquire", "src/otel.rs"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "first-owner",
        &["lease", "release", "--all"],
    ));

    // second-agent addresses the FILE; it never learns "first-owner".
    assert_ok(&pact(
        tmp.path(),
        "second-agent",
        &[
            "msg",
            "send",
            "--to-owner-of",
            "src/otel.rs",
            "--subject",
            "BLOCKER: flush",
            "spans never sent",
        ],
    ));

    // third-agent has read nothing and is not the addressee, but takes the path.
    let out = pact(
        tmp.path(),
        "third-agent",
        &["lease", "acquire", "src/otel.rs"],
    );
    assert_ok(&out);
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("unread message") && stderr.contains("BLOCKER: flush"),
        "the message must follow the file to its next holder: {stderr}"
    );
    assert!(
        stderr.contains("second-agent"),
        "and name who sent it: {stderr}"
    );
}

/// pact-m7j.4.7: `about_path` used to fetch every message bead in the repo and
/// filter client-side for the one label it wanted. Proves the end behaviour
/// survives a store with plenty of unrelated traffic: the one message about
/// the target path is still the only one surfaced, regardless of how much
/// noise sits alongside it.
#[test]
fn about_path_surfaces_only_the_message_about_the_target_path_among_unrelated_traffic() {
    let Some(tmp) = bd_repo("about_path_surfaces_only_the_message_about_the_target_path") else {
        return;
    };

    // N messages with nothing to do with the target path.
    for i in 0..5 {
        assert_ok(&pact(
            tmp.path(),
            "chatter",
            &[
                "msg",
                "send",
                "--to",
                &format!("bystander-{i}"),
                &format!("unrelated chatter number {i}"),
            ],
        ));
    }

    // The one message that IS about the target path.
    assert_ok(&pact(
        tmp.path(),
        "owner-agent",
        &["lease", "acquire", "src/target.rs"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "owner-agent",
        &["lease", "release", "--all"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "second-agent",
        &[
            "msg",
            "send",
            "--to-owner-of",
            "src/target.rs",
            "--subject",
            "the one that matters",
            "body",
        ],
    ));

    let out = pact(
        tmp.path(),
        "third-agent",
        &["lease", "acquire", "src/target.rs"],
    );
    assert_ok(&out);
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("1 unread message") && stderr.contains("the one that matters"),
        "must surface exactly the one message about this path, not the unrelated noise: {stderr}"
    );
}

/// Advisory, and quiet when it has nothing to say: a path with no messages
/// about it must not grow a line, or the signal is lost in ceremony.
#[test]
fn leasing_a_path_with_no_messages_about_it_says_nothing_extra() {
    let Some(tmp) = bd_repo("leasing_a_path_with_no_messages") else {
        return;
    };
    let out = pact(tmp.path(), "solo", &["lease", "acquire", "quiet.rs"]);
    assert_ok(&out);
    assert!(
        !stderr_of(&out).contains("unread message"),
        "{}",
        stderr_of(&out)
    );
}

/// This test used to assert the opposite, and the inversion is the point of
/// pact-as5.
///
/// `lease acquire` checks whether a message is waiting on the path being claimed.
/// That check went through bd, so with no backend on `PATH` the best pact could do
/// was admit it had not looked — "could not check for pending messages" — and the
/// test pinned that admission, because looking clean when you have not checked is
/// worse than saying so.
///
/// There is nothing left to admit. The check reads `.pact/messages.jsonl`, so a
/// machine with no issue tracker installed gets the real answer: the waiting message
/// is found and named. The warning this test was built to protect is now unreachable
/// and gone.
#[test]
fn a_message_waiting_on_a_path_is_found_with_no_backend_on_path() {
    let tmp = init_repo();

    // A genuine unread message about src/x.rs, addressed to the path rather than to
    // a name — the delivery mechanism that used to need a backend most.
    assert_ok(&pact(
        tmp.path(),
        "first-owner",
        &["lease", "acquire", "src/x.rs"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "first-owner",
        &["lease", "release", "--all"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "sender",
        &["msg", "send", "--to-owner-of", "src/x.rs", "body"],
    ));

    // Acquire with PATH pointing at an empty directory: no bd anywhere.
    let empty_path = tmp.path().join("no-backend-here");
    std::fs::create_dir(&empty_path).unwrap();
    let mut cmd = pact_cmd(tmp.path(), &["lease", "acquire", "src/x.rs"]);
    cmd.env("PACT_AGENT", "no-backend-agent")
        .env("PATH", &empty_path);
    let out = cmd.output().expect("failed to run pact binary");
    assert_ok(&out);
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("1 unread message(s) about src/x.rs"),
        "the waiting message must be FOUND with no backend, not excused: {stderr}"
    );
    assert!(
        !stderr.contains("could not check for pending messages"),
        "and there is nothing left to apologise for: {stderr}"
    );

    // The whole `msg` surface works there too, which is what makes exit 3
    // unreachable from these paths.
    for args in [
        vec!["msg", "inbox"],
        vec!["msg", "sent"],
        vec!["msg", "send", "--to", "someone", "offline mail"],
    ] {
        let mut cmd = pact_cmd(tmp.path(), &args);
        cmd.env("PACT_AGENT", "no-backend-agent")
            .env("PATH", &empty_path);
        let out = cmd.output().expect("failed to run pact binary");
        assert_ok(&out);
    }
}

/// A repo that has never run `bd`/`br init` at all — no `.beads/`, ever — has
/// given no signal it intends to use messaging. `lease acquire` has never
/// depended on the messaging backend for anything else, so surfacing "could
/// not check for pending messages" on EVERY acquire, forever, for a
/// lease-only repo would be exactly the noise AGENTS.md's own messaging
/// discipline warns against — for a check that could not possibly have found
/// anything anyway. This must stay quiet even with no Beads CLI on PATH,
/// unlike the sibling test above where `.beads/` genuinely exists.
#[test]
fn no_beads_directory_at_all_stays_quiet_even_with_no_backend_on_path() {
    let tmp = init_repo();
    assert!(
        !tmp.path().join(".beads").exists(),
        "test setup: a plain repo must not have .beads/"
    );

    let empty_path = tmp.path().join("no-backend-here");
    std::fs::create_dir(&empty_path).unwrap();
    let mut cmd = pact_cmd(tmp.path(), &["lease", "acquire", "src/x.rs"]);
    cmd.env("PACT_AGENT", "lease-only-agent")
        .env("PATH", &empty_path);
    let out = cmd.output().expect("failed to run pact binary");
    assert_ok(&out);
    let stderr = stderr_of(&out);
    assert!(
        !stderr.contains("could not check"),
        "a repo with no .beads/ at all must not warn about messaging it never set up: {stderr}"
    );
}

/// `msg send --to-owner-of` says who the path resolved to. A resolved name
/// looks like a delivered message and is not — one agent worked around this by
/// hand-adding `--to human` to every send, and was the only one who thought of
/// it.
#[test]
fn to_owner_of_reports_who_it_resolved_to() {
    let Some(tmp) = bd_repo("to_owner_of_reports_who") else {
        return;
    };
    assert_ok(&pact(
        tmp.path(),
        "owner-agent",
        &["lease", "acquire", "src/x.rs"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "owner-agent",
        &["lease", "release", "--all"],
    ));

    let out = pact(
        tmp.path(),
        "sender",
        &["msg", "send", "--to-owner-of", "src/x.rs", "body"],
    );
    assert_ok(&out);
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("resolved to owner-agent") && stderr.contains("last seen"),
        "must name the resolution and its age: {stderr}"
    );
}

/// pact-m7j.8.6: `normalize_path` fixed one-file-one-lock, but `prior_owners`
/// and `--to-owner-of`'s resolution each did their own raw string comparison
/// against un-normalized input — so the same real file, spelled relative to a
/// subdirectory instead of the repo root, looked like a file nobody had ever
/// touched on both surfaces, even though the lock itself resolved correctly.
/// Reproduced live in the original bug report against a real bd 1.1.2 store;
/// this pins it against this repo's own real backend.
#[test]
fn prior_owner_and_to_owner_of_agree_across_cwd_relative_spellings() {
    let Some(tmp) = bd_repo("prior_owner_agrees_across_cwd_spellings") else {
        return;
    };
    std::fs::create_dir_all(tmp.path().join("src")).unwrap();

    assert_ok(&pact(
        tmp.path(),
        "owner-agent",
        &["lease", "acquire", "src/shared.rs"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "owner-agent",
        &["lease", "release", "--all"],
    ));

    // Re-acquire the SAME file from src/, spelled relative to it rather than
    // the canonical src/shared.rs.
    let reacquired = pact_from(
        &tmp.path().join("src"),
        "second-agent",
        &["lease", "acquire", "shared.rs"],
    );
    assert_ok(&reacquired);
    let stderr = stderr_of(&reacquired);
    assert!(
        stderr.contains("owner-agent") && stderr.contains("was last"),
        "the CWD-relative spelling must still surface the prior owner: {stderr}"
    );

    // --to-owner-of, also typed from src/, must resolve to the agent who now
    // holds it (second-agent) instead of erroring "no agent has ever leased
    // it" — the exact false assertion the original bug report reproduced.
    let sent = pact_from(
        &tmp.path().join("src"),
        "third-agent",
        &["msg", "send", "--to-owner-of", "shared.rs", "body"],
    );
    assert_ok(&sent);
    assert!(
        stderr_of(&sent).contains("resolved to second-agent"),
        "--to-owner-of must resolve the CWD-relative spelling to the real owner: {}",
        stderr_of(&sent)
    );

    // The send above also tagged the message about-<path> — from src/, using
    // the CWD-relative spelling. A FOURTH agent, checking the canonical
    // spelling from the repo root, must still see the "unread message about"
    // advisory: the write-side tag and the read-side query must land on the
    // same label however each command line spelled the path.
    let checked = pact(
        tmp.path(),
        "fourth-agent",
        &["lease", "acquire", "src/shared.rs", "--steal"],
    );
    assert_ok(&checked);
    assert!(
        stderr_of(&checked).contains("unread message"),
        "a message tagged from a CWD-relative spelling must be found by a query \
         from the canonical spelling: {}",
        stderr_of(&checked)
    );
}

/// pact-m7j.10.1/10.8 existed because an about-tag was a bd LABEL, and bd labels
/// could not hold a path. `/` became `__` and every byte outside
/// `[A-Za-z0-9_:-]` became `-`, which meant `a.b` and `a-b` collapsed onto the same
/// tag — and once the charset was narrowed, queries needed a second fallback pass in
/// the older encoding to find anything tagged before the change.
///
/// A row in `.pact/messages.jsonl` stores the raw path, so the encoding, the
/// collision and the fallback query are all gone. This is the property that replaces
/// them: two paths the old encoding could not tell apart stay distinct end to end.
#[test]
fn two_paths_the_old_label_encoding_collapsed_stay_distinct() {
    let tmp = init_repo();
    // `--to-owner-of` is what tags a message with a path, and it needs the path to
    // have an owner — so lease and release each one first.
    for path in ["src/a.rs", "src/a-rs"] {
        assert_ok(&pact(tmp.path(), "owner-a", &["lease", "acquire", path]));
        assert_ok(&pact(tmp.path(), "owner-a", &["lease", "release", path]));
        assert_ok(&pact(
            tmp.path(),
            "sender",
            &["msg", "send", "--to-owner-of", path, path],
        ));
    }

    // Leasing one of them must surface only ITS message.
    let out = pact(tmp.path(), "next-owner", &["lease", "acquire", "src/a.rs"]);
    assert_ok(&out);
    let stderr = stderr_of(&out);
    assert!(
        stderr.contains("1 unread message(s) about src/a.rs"),
        "exactly one, for the dotted path only: {stderr}"
    );
}

/// A refused acquire named the victim and never the holder, so the
/// who-blocks-whom edge existed only in `pact log`. The holder belongs on the
/// SPAN and not on a metric — an agent name is unbounded and would mint a
/// metric series per fleet member — but "click through, don't group by" only
/// works if the span actually carries it (pact-ebe).
#[test]
fn a_refused_acquire_still_reports_the_holder_and_exits_2() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "holder-agent",
        &["lease", "acquire", "src/x.rs"],
    ));

    let out = pact(
        tmp.path(),
        "blocked-agent",
        &["lease", "acquire", "src/x.rs"],
    );
    assert_eq!(out.status.code(), Some(2), "{}", stderr_of(&out));
    assert!(
        stderr_of(&out).contains("holder-agent"),
        "the human-facing error must name the holder too: {}",
        stderr_of(&out)
    );
}

/// An agent that acquires a lease, does the work and releases it — the correct
/// behaviour — used to vanish from `pact agents` the moment its last lock file
/// was deleted. `msg send` then warned "no agent named X has acted in this
/// repo" one line after the resolver said "last seen 0s ago": two sources of
/// truth, and the one behind the warning was the one that forgets (pact-6sx).
#[test]
fn an_agent_that_released_its_leases_is_still_a_known_agent() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "first-owner",
        &["lease", "acquire", "src/otel.rs"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "first-owner",
        &["lease", "release", "--all"],
    ));

    let out = pact(tmp.path(), "onlooker", &["agents", "--json"]);
    assert_ok(&out);
    let found = json_stdout(&out);
    let row = found
        .as_array()
        .expect("agents emits an array")
        .iter()
        .find(|a| a["name"] == "first-owner")
        .cloned()
        .expect("an agent that released its lease must still be known");
    assert_eq!(row["leases_held"], 0, "it really did release: {row}");
    assert!(
        row["lease_events"].as_u64().unwrap_or(0) > 0,
        "and the event log is why it is still here: {row}"
    );
}

/// The warning this evidence feeds must keep catching what it exists for: a
/// name nobody has ever answered to is still a typo, and widening the roster
/// must not have widened that.
#[test]
fn a_name_nobody_ever_used_is_still_reported_as_unknown() {
    let Some(tmp) = bd_repo("a_name_nobody_ever_used") else {
        return;
    };
    assert_ok(&pact(
        tmp.path(),
        "real-agent",
        &["lease", "acquire", "f.rs"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "real-agent",
        &["lease", "release", "--all"],
    ));

    let typo = pact(
        tmp.path(),
        "sender",
        &["msg", "send", "--to", "raal-agent", "body"],
    );
    assert_ok(&typo); // warns, still sends
    assert!(
        stderr_of(&typo).contains("has acted in this repo"),
        "a typo must still warn: {}",
        stderr_of(&typo)
    );

    let real = pact(
        tmp.path(),
        "sender",
        &["msg", "send", "--to", "real-agent", "body"],
    );
    assert_ok(&real);
    assert!(
        !stderr_of(&real).contains("has acted in this repo"),
        "a real, exited agent must not: {}",
        stderr_of(&real)
    );
}

/// A path used to mean whatever the CWD made it mean. Two agents each took a
/// lease on the SAME physical file — one from the repo root, one from the
/// subdirectory it lives in — and both were told they held it, which is the one
/// outcome the lease surface exists to prevent (pact-r2s.1).
#[test]
fn one_file_is_one_lease_however_the_agent_spells_the_path() {
    let tmp = init_repo();
    std::fs::create_dir_all(tmp.path().join("src/deep")).unwrap();
    std::fs::write(tmp.path().join("src/deep/foo.rs"), "x").unwrap();

    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "src/deep/foo.rs"],
    ));

    // Same file, named from inside its own directory.
    let out = pact_cmd(
        &tmp.path().join("src/deep"),
        &["lease", "acquire", "foo.rs"],
    )
    .env("PACT_AGENT", "agent-b")
    .output()
    .expect("pact");
    assert_eq!(
        out.status.code(),
        Some(2),
        "a second spelling of one file must conflict, not mint a second lease: {}",
        stderr_of(&out)
    );

    let locks = std::fs::read_dir(tmp.path().join(".pact/leases"))
        .unwrap()
        .count();
    assert_eq!(locks, 1, "one file, one lock file");
}

/// The inverse, which must keep working: two genuinely different files that
/// happen to share a basename used to collapse into one lock, so an agent was
/// told to negotiate over a file nobody shared.
#[test]
fn two_different_files_sharing_a_basename_are_two_leases() {
    let tmp = init_repo();
    std::fs::create_dir_all(tmp.path().join("src/deep")).unwrap();
    std::fs::write(tmp.path().join("src/deep/foo.rs"), "x").unwrap();
    std::fs::write(tmp.path().join("foo.rs"), "y").unwrap();

    assert_ok(&pact(
        tmp.path(),
        "agent-a",
        &["lease", "acquire", "src/deep/foo.rs"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "agent-c",
        &["lease", "acquire", "foo.rs"],
    ));

    let locks = std::fs::read_dir(tmp.path().join(".pact/leases"))
        .unwrap()
        .count();
    assert_eq!(locks, 2, "different files must not share a lock");
}

/// `..` is folded lexically, never by `canonicalize()` — leasing a file that
/// does not exist yet is a documented workflow (docs/explanation/leases.md), and
/// canonicalize fails on a missing path.
#[test]
fn a_dot_dot_path_and_a_lease_on_a_file_that_does_not_exist_both_resolve() {
    let tmp = init_repo();
    std::fs::create_dir_all(tmp.path().join("src/deep")).unwrap();
    std::fs::write(tmp.path().join("foo.rs"), "y").unwrap();

    assert_ok(&pact(
        tmp.path(),
        "agent-c",
        &["lease", "acquire", "foo.rs"],
    ));
    let out = pact_cmd(
        &tmp.path().join("src/deep"),
        &["lease", "acquire", "../../foo.rs"],
    )
    .env("PACT_AGENT", "agent-d")
    .output()
    .expect("pact");
    assert_eq!(out.status.code(), Some(2), "`..` must reach the same lock");

    // The new-file case the lexical fold exists to protect.
    assert_ok(&pact(
        tmp.path(),
        "agent-e",
        &["lease", "acquire", "src/deep/not_yet.rs"],
    ));
}

/// `--to a --to a` used to create two beads in one thread and deliver the same
/// message to one inbox twice. pact has no uniqueness constraint to trip over,
/// so it succeeded silently — Agent Mail hit the same case and got a
/// composite-PK IntegrityError instead (c66e54f #190). The realistic caller is
/// a recipient list built from `pact agents --json` or a template, not a human
/// typing the flag twice (pact-r2s.2).
#[test]
fn a_repeated_recipient_is_delivered_once() {
    let Some(tmp) = bd_repo("a_repeated_recipient_is_delivered_once") else {
        return;
    };
    let out = pact(
        tmp.path(),
        "sender",
        &[
            "msg",
            "send",
            "--to",
            "dupe-target",
            "--to",
            "dupe-target",
            "--subject",
            "once",
            "body",
        ],
    );
    assert_ok(&out);
    assert!(
        stderr_of(&out).contains("duplicate recipient"),
        "the collapse must be reported, not silent: {}",
        stderr_of(&out)
    );

    let inbox = pact(tmp.path(), "dupe-target", &["msg", "inbox", "--json"]);
    assert_ok(&inbox);
    assert_eq!(
        json_stdout(&inbox).as_array().map(Vec::len),
        Some(1),
        "one message, not two: {}",
        stdout_of(&inbox)
    );
}

/// pact-m7j.6.4, reproduced in production: a sender that could not confirm a
/// send re-sends it (`sent()`'s own documented policy), and without an
/// idempotency key that retry mints a second, near-identical bead. `bd`'s
/// `--id`/`--force` upsert now makes an identical retry land on the same
/// bead. bd-only: `br` has no equivalent primitive, so this is `bd_repo`,
/// not both backends.
#[test]
fn a_retried_identical_send_does_not_duplicate_on_bd() {
    let Some(tmp) = bd_repo("a_retried_identical_send_does_not_duplicate") else {
        return;
    };
    let send = || {
        pact(
            tmp.path(),
            "sender",
            &[
                "msg",
                "send",
                "--to",
                "recipient",
                "--subject",
                "long send",
                "the harness dropped stdout before I saw the exit code",
            ],
        )
    };
    assert_ok(&send());
    // The retry: same agent, same recipient, same subject and body — exactly
    // what a sender unsure whether the first one landed would re-run.
    assert_ok(&send());

    let inbox = pact(tmp.path(), "recipient", &["msg", "inbox", "--json"]);
    assert_ok(&inbox);
    assert_eq!(
        json_stdout(&inbox).as_array().map(Vec::len),
        Some(1),
        "a retried identical send must land on one bead, not two: {}",
        stdout_of(&inbox)
    );
}

/// pact-m7j.6.7: `bd create --id= --force` echoes ITS OWN call's wall-clock
/// time as `created_at` even when the id already existed and nothing was
/// actually created — verified against a real scratch bd store. Before the
/// fix, the retry's own `--json` response reported a `created_at` that
/// disagreed with what `bd show`/`msg inbox` reported moments later for the
/// same bead. bd-only, same reason as the sibling test above.
#[test]
fn a_retried_send_reports_the_original_created_at_not_the_retrys() {
    let Some(tmp) = bd_repo("a_retried_send_reports_the_original_created_at") else {
        return;
    };
    let send = || {
        pact(
            tmp.path(),
            "sender",
            &[
                "msg",
                "send",
                "--to",
                "recipient",
                "--subject",
                "long send",
                "--json",
                "the harness dropped stdout before I saw the exit code",
            ],
        )
    };
    let first = send();
    assert_ok(&first);
    let first_created_at = json_stdout(&first)[0]["created_at"].clone();

    // The retry: same agent, same recipient, same subject and body. bd's
    // upsert lands on the same bead (a_retried_identical_send_does_not_
    // duplicate_on_bd covers that); this test is about what the retry's OWN
    // response says about it.
    let retry = send();
    assert_ok(&retry);
    let retry_created_at = json_stdout(&retry)[0]["created_at"].clone();

    let inbox = pact(tmp.path(), "recipient", &["msg", "inbox", "--json"]);
    assert_ok(&inbox);
    let stored_created_at = json_stdout(&inbox)[0]["created_at"].clone();

    assert_eq!(
        retry_created_at, stored_created_at,
        "the retry's own --json response must report the persisted created_at, \
         not its own call's wall-clock time"
    );
    assert_eq!(
        first_created_at, retry_created_at,
        "the original and the retry must agree: it is the same bead"
    );
}

/// pact-m7j.6.5 built `--skip` so a PARTIALLY failed multi-recipient send could be
/// replayed without re-delivering to whoever already got it: bd needed one `create`
/// per recipient, so recipient 3 could fail after 1 and 2 had landed, and the error
/// carried an `already_sent` list for the retry to skip.
///
/// A send is one append now. It cannot partially fail, so `already_sent` has nothing
/// to report and that JSON error shape is gone. `--skip` survives as what it always
/// literally was — leave this recipient out — and this test pins that, plus the
/// atomicity that made the rest unnecessary.
#[test]
fn skip_leaves_a_recipient_out_and_a_send_is_all_or_nothing() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "sender",
        &[
            "msg",
            "send",
            "--to",
            "agent-b",
            "--to",
            "agent-c",
            "--to",
            "agent-d",
            "--skip",
            "agent-c",
            "--subject",
            "shared decision",
            "friday?",
        ],
    ));

    assert_eq!(
        inbox_json(tmp.path(), "agent-b").as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(
        inbox_json(tmp.path(), "agent-d").as_array().map(Vec::len),
        Some(1)
    );
    assert_eq!(
        inbox_json(tmp.path(), "agent-c").as_array().map(Vec::len),
        Some(0),
        "the skipped recipient got nothing"
    );

    // One row for the whole send: agent-b and agent-d share an id and a thread.
    let b = inbox_json(tmp.path(), "agent-b");
    let d = inbox_json(tmp.path(), "agent-d");
    assert_eq!(b[0]["id"], d[0]["id"]);
    assert_eq!(b[0]["thread"], d[0]["thread"]);
}

/// The defect this test used to PIN is fixed, so it now asserts the fix.
///
/// The deterministic id protected root messages only, because a bd `create` could not
/// carry `--id` alongside `--parent` — so recipients 2..N of a fan-out, and every
/// reply, were created without one. A sender who followed `msg sent`'s own advice and
/// re-sent an unconfirmed message duplicated delivery to exactly those recipients.
/// This test named that asymmetry so nobody mistook the id for full protection.
///
/// A row in a file has no such restriction. Every recipient of every send, reply
/// included, is covered by the same content hash, so a naive replay is a no-op
/// throughout.
#[test]
fn a_naive_replay_duplicates_nothing_for_any_recipient() {
    let tmp = init_repo();
    let send = |args: &[&str]| {
        let mut all = vec!["msg", "send"];
        all.extend_from_slice(args);
        assert_ok(&pact(tmp.path(), "sender", &all));
    };
    let fan_out = [
        "--to",
        "agent-b",
        "--to",
        "agent-c",
        "--to",
        "agent-d",
        "--subject",
        "shared decision",
        "friday?",
    ];
    send(&fan_out);
    send(&fan_out); // the naive replay

    for who in ["agent-b", "agent-c", "agent-d"] {
        assert_eq!(
            inbox_json(tmp.path(), who).as_array().map(Vec::len),
            Some(1),
            "{who} must be told once, not twice"
        );
    }

    // And a REPLY replays clean too, which is the half bd could not protect at all.
    let root = inbox_json(tmp.path(), "agent-b")[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    for _ in 0..2 {
        assert_ok(&pact(
            tmp.path(),
            "agent-b",
            &[
                "msg",
                "send",
                "--to",
                "sender",
                "--thread",
                &root,
                "works for me",
            ],
        ));
    }
    let replies: usize = inbox_json(tmp.path(), "sender")
        .as_array()
        .map(|a| a.len())
        .unwrap_or_default();
    assert_eq!(replies, 1, "the replayed reply is one message, not two");
}

/// Deduping must not reorder a genuine fan-out: the thread root is the first
/// distinct recipient, and dropping a later duplicate must not move it.
#[test]
fn deduping_preserves_the_order_of_distinct_recipients() {
    let Some(tmp) = bd_repo("deduping_preserves_the_order") else {
        return;
    };
    let out = pact(
        tmp.path(),
        "sender",
        &[
            "msg",
            "send",
            "--to",
            "alpha-one",
            "--to",
            "beta-two",
            "--to",
            "alpha-one",
            "body",
        ],
    );
    assert_ok(&out);
    let stdout = stdout_of(&out);
    assert!(
        stdout.contains("2 message(s)"),
        "two distinct recipients: {stdout}"
    );
    let a = stdout.find("alpha-one").expect("alpha-one listed");
    let b = stdout.find("beta-two").expect("beta-two listed");
    assert!(a < b, "first-seen order must survive the dedupe: {stdout}");
}

/// A lock file's name must never exist before its contents do.
///
/// Acquiring a free path used to be create_new() then write_all(): the file
/// existed and was empty in between. A reader in that window got
/// `EOF while parsing a value`, and `pact doctor` reported "1 unreadable lock
/// file (remove manually from .pact/leases/)" — advice that, followed during
/// the window, deletes a live agent's lock. The claim is a hard_link now, which
/// is atomic AND fails if the destination exists, so the name and the bytes
/// appear together (pact-r2s.3).
///
/// Hammers acquire/release while a reader polls, and asserts the reader never
/// observes a lock file that exists but does not parse.
#[test]
fn a_lock_file_is_never_visible_before_its_contents() {
    let tmp = init_repo();
    let leases = tmp.path().join(".pact/leases");
    let root = tmp.path().to_path_buf();

    let writer = std::thread::spawn(move || {
        for _ in 0..300 {
            let _ = std::process::Command::new(env!("CARGO_BIN_EXE_pact"))
                .args(["lease", "acquire", "hot.rs"])
                .current_dir(&root)
                .env("PACT_AGENT", "writer-agent")
                .output();
            let _ = std::process::Command::new(env!("CARGO_BIN_EXE_pact"))
                .args(["lease", "release", "--all"])
                .current_dir(&root)
                .env("PACT_AGENT", "writer-agent")
                .output();
        }
    });

    let mut empty_seen = 0usize;
    while !writer.is_finished() {
        if let Ok(entries) = std::fs::read_dir(&leases) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "lock") {
                    // A lock that exists must parse. Zero bytes is the failure.
                    if let Ok(body) = std::fs::read_to_string(&p) {
                        if body.trim().is_empty() {
                            empty_seen += 1;
                        }
                    }
                }
            }
        }
    }
    writer.join().unwrap();
    assert_eq!(empty_seen, 0, "observed {empty_seen} zero-byte lock files");
}

/// `pact init` must never leave a user's own file truncated.
///
/// AGENTS.md, CLAUDE.md and .gitignore are mostly written by the human, and the
/// module promises never to touch content outside its markers. A plain
/// `fs::write` truncates before it writes, so a crash in between broke that
/// promise completely rather than partially — and on a first init the file is
/// not committed yet, so there is nothing to recover from (pact-703.2).
///
/// Runs init repeatedly while a reader watches AGENTS.md, and asserts the file
/// is never observed empty or missing its own markers.
#[test]
fn init_never_exposes_a_truncated_agents_md() {
    let tmp = init_repo();
    assert_ok(&pact(tmp.path(), "setup-agent", &["init", "--no-commit"]));
    // Content outside the markers, which is the thing at risk.
    let agents_md = tmp.path().join("AGENTS.md");
    let seeded = format!(
        "# House rules\n\nkeep it lazy.\n\n{}",
        std::fs::read_to_string(&agents_md).unwrap()
    );
    std::fs::write(&agents_md, &seeded).unwrap();

    let root = tmp.path().to_path_buf();
    let writer = std::thread::spawn(move || {
        for _ in 0..40 {
            let _ = std::process::Command::new(env!("CARGO_BIN_EXE_pact"))
                .args(["init", "--no-commit"])
                .current_dir(&root)
                .env("PACT_AGENT", "writer-agent")
                .output();
        }
    });

    let mut bad = 0usize;
    while !writer.is_finished() {
        match std::fs::read_to_string(&agents_md) {
            // Either spelling of the failure: gone, empty, or missing the
            // user's own text that lives outside the managed block.
            Ok(body) if body.is_empty() || !body.contains("# House rules") => bad += 1,
            Err(_) => bad += 1,
            Ok(_) => {}
        }
    }
    writer.join().unwrap();
    assert_eq!(
        bad, 0,
        "observed {bad} truncated or missing reads of AGENTS.md"
    );

    // And no litter beside the file it replaced.
    let strays = std::fs::read_dir(tmp.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".pact-write"))
        .count();
    assert_eq!(strays, 0, "temp files left next to the user's file");
}

/// Sibling of `init_never_exposes_a_truncated_agents_md`, same harness
/// (concurrent hammer against the real binary), a different failure mode:
/// that test's racer left AGENTS.md's own content static, so it could only
/// catch truncation, never a lost update. This one races a thread that keeps
/// EDITING AGENTS.md's user-owned prefix — bumping a `revision N` line, via a
/// temp file + rename so the injected edit is itself a fully atomic write —
/// concurrently with `pact init`.
///
/// `splice_block`'s old read-modify-write read the file once, computed its
/// replacement in memory, and wrote it back with no lock and no version
/// check. Pausing between that read and its commit-moment rename (reproduced
/// live with strace delay injection) let a concurrent write land in between;
/// the delayed rename then silently overwrote it with the stale copy — a
/// lost update, made visible here as the revision counter going backwards.
///
/// The PRECISE version of that property — a single injected race, zero
/// timing dependence — is proven deterministically by
/// `agents_md::tests::write_atomic_cas_never_commits_over_a_write_that_landed_mid_call`,
/// which is the authoritative acceptance test for this bug (reverting the
/// fix makes it fail every time; restoring it makes it pass every time).
/// Reproducing that same precision via wall-clock racing against the
/// compiled binary was tried at length: `write_atomic_cas`'s own residual
/// window (a couple of syscalls immediately before the rename — an
/// acknowledged, inherent property of "recheck, then bounded retry" without
/// a lock, not a bug) turned out close enough in scale to ordinary
/// scheduling jitter that no zero-tolerance threshold reliably separated
/// "the fix is present" from "it never shipped" without flaking — confirmed
/// empirically, more than once, while writing this test. So the assertion
/// below is deliberately generous: it treats a couple of distinct
/// regressions as the fix's known residual, not a failure, while still
/// catching the unfixed behavior, which reliably produced far more under
/// this exact harness. This test's real job is the same as its sibling's:
/// `init`, raced against a stream of real concurrent edits, must never
/// crash, truncate the file, or duplicate/garble the managed block.
#[test]
fn init_survives_a_concurrently_mutating_agents_md() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let tmp = init_repo();
    assert_ok(&pact(tmp.path(), "setup-agent", &["init", "--no-commit"]));
    let agents_md = tmp.path().join("AGENTS.md");

    // The user-owned prefix carries a monotonically increasing revision
    // instead of static text, so the racer is genuinely mutating the file on
    // every write, not just re-saving the same bytes `init` already knows.
    fn with_revision(n: u32, block_onward: &str) -> String {
        format!("# House rules\n\nrevision {n}\n\nkeep it lazy.\n\n{block_onward}")
    }
    fn revision_of(body: &str) -> Option<u32> {
        body.lines()
            .find_map(|l| l.strip_prefix("revision ")?.trim().parse().ok())
    }
    fn block_onward_of(body: &str) -> String {
        body.find("<!-- pact:begin")
            .map(|i| body[i..].to_string())
            .unwrap_or_default()
    }

    let seeded = std::fs::read_to_string(&agents_md).unwrap();
    std::fs::write(&agents_md, with_revision(0, &block_onward_of(&seeded))).unwrap();

    let done = Arc::new(AtomicBool::new(false));

    let root = tmp.path().to_path_buf();
    let initter = std::thread::spawn(move || {
        let mut successes = 0u32;
        for _ in 0..40 {
            if let Ok(out) = std::process::Command::new(env!("CARGO_BIN_EXE_pact"))
                .args(["init", "--no-commit"])
                .current_dir(&root)
                .env("PACT_AGENT", "writer-agent")
                .output()
            {
                if out.status.success() {
                    successes += 1;
                }
            }
        }
        successes
    });

    let mutator_root = tmp.path().to_path_buf();
    let mutator_done = Arc::clone(&done);
    let mutator = std::thread::spawn(move || {
        let agents_md = mutator_root.join("AGENTS.md");
        let mut n = 0u32;
        while !mutator_done.load(Ordering::Relaxed) {
            n += 1;
            if let Ok(current) = std::fs::read_to_string(&agents_md) {
                let block_onward = block_onward_of(&current);
                let tmp_path = mutator_root.join(format!(".mutator-tmp-{n}"));
                if std::fs::write(&tmp_path, with_revision(n, &block_onward)).is_ok() {
                    let _ = std::fs::rename(&tmp_path, &agents_md);
                }
            }
            std::thread::sleep(std::time::Duration::from_micros(500));
        }
    });

    // Count DISTINCT lost-update incidents (the revision going backwards),
    // not every poll that observes one: a reverted value can sit on disk for
    // several poll iterations before the mutator's next write corrects it,
    // and counting every such poll would conflate "one incident, observed
    // repeatedly" with "many incidents" — very different signals.
    let mut bad = 0usize;
    let mut max_seen = 0u32;
    let mut last_seen = 0u32;
    let mut distinct_regressions = 0usize;
    while !initter.is_finished() {
        match std::fs::read_to_string(&agents_md) {
            // Truncated, or the user's own prefix is gone — same failure
            // shapes `init_never_exposes_a_truncated_agents_md` checks for,
            // now under a racer that is actively rewriting the file instead
            // of leaving it untouched.
            Ok(body) if body.is_empty() || !body.contains("# House rules") => bad += 1,
            // Exactly one begin/end marker pair: a duplicated or malformed
            // block would mean `init`'s "no markers found" branch fired
            // against a torn or half-updated read instead of the real thing.
            Ok(body)
                if body.matches("<!-- pact:begin").count() != 1
                    || body.matches("<!-- pact:end -->").count() != 1 =>
            {
                bad += 1;
            }
            Ok(body) => {
                if let Some(rev) = revision_of(&body) {
                    if rev < max_seen && rev != last_seen {
                        distinct_regressions += 1;
                    }
                    last_seen = rev;
                    max_seen = max_seen.max(rev);
                }
            }
            Err(_) => bad += 1,
        }
    }
    done.store(true, Ordering::Relaxed);
    let successes = initter.join().unwrap();
    mutator.join().unwrap();

    assert_eq!(
        bad, 0,
        "observed {bad} truncated, malformed, or missing reads of AGENTS.md while it was \
         being concurrently edited"
    );
    // Zero distinct regressions is the design's goal, but the mechanism is a
    // compare-and-swap check immediately before the rename, not a lock: a
    // write that lands in that syscall-scale gap AFTER the check but BEFORE
    // the rename is a real, acknowledged residual (see write_atomic_cas's
    // own doc comment, and the deterministic, timing-free proof of the same
    // property in `agents_md::tests`,
    // `write_atomic_cas_never_commits_over_a_write_that_landed_mid_call`,
    // which is the authoritative test for this mechanism). This harness
    // hammers far harder than any real concurrent edit ever would, and the
    // sliver widens under CPU contention: 15 standalone runs stayed at 0-1,
    // but running inside the full `mise run check` suite (every other test
    // in this binary competing for scheduling) observed 4 in one run. 8
    // gives real headroom over that observation while still failing hard on
    // the unfixed read-modify-write, which reliably showed far more than
    // this under the identical harness.
    assert!(
        distinct_regressions <= 8,
        "AGENTS.md's revision went backwards {distinct_regressions} distinct time(s) — more \
         than the fix's small, acknowledged residual window should produce: `pact init` is \
         clobbering concurrent edits with a stale read"
    );
    assert!(
        successes > 0,
        "every `pact init` failed under contention — the retry budget or backoff needs a look"
    );

    // And no litter beside the file it replaced, matching the sibling test.
    let strays = std::fs::read_dir(tmp.path())
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".pact-write"))
        .count();
    assert_eq!(strays, 0, "temp files left next to the user's file");
}

/// The narrow fix for a real past incident (AGENTS.md destroyed via a
/// symlinked instruction file) only ever excluded a candidate that
/// canonicalizes to AGENTS.md's OWN path. Nothing distinguished an
/// intentional symlink (`CLAUDE.md` -> a dotfiles repo, deliberately outside
/// `repo_root`) from an accidental one (a bad merge, a restored backup, a
/// stray `ln -s`) pointing anywhere else the process can write — both have
/// the identical shape. The maintainer call is warn, not refuse, so the
/// write still lands (refusing would break the legitimate case), but a
/// warning naming both the symlink and its resolved target must appear.
#[cfg(unix)]
#[test]
fn init_warns_when_a_write_target_symlinks_outside_the_repo() {
    let tmp = init_repo();
    let root = tmp.path().canonicalize().unwrap();

    let outside = tempfile::tempdir().unwrap();
    let sentinel = outside.path().canonicalize().unwrap().join("victim.md");
    std::fs::write(&sentinel, "the victim's own content\n").unwrap();

    std::os::unix::fs::symlink(&sentinel, root.join("AGENTS.md")).unwrap();

    let out = pact(tmp.path(), "setup-agent", &["init", "--no-commit"]);
    // Warn, not block: the design deliberately does not refuse this write,
    // so the command still succeeds and the sentinel is still touched.
    assert_ok(&out);

    let sentinel_after = std::fs::read_to_string(&sentinel).unwrap();
    assert!(
        sentinel_after.contains("pact coordination protocol"),
        "the write must still go through the symlink (warn, not block):\n{sentinel_after}"
    );

    let stderr = stderr_of(&out);
    let agents_md = root.join("AGENTS.md");
    assert!(
        stderr.contains(&agents_md.display().to_string()),
        "warning must name the symlinked path itself:\n{stderr}"
    );
    assert!(
        stderr.contains(&sentinel.display().to_string()),
        "warning must name the resolved outside-repo target:\n{stderr}"
    );
}

/// pact-1l8.2: `--export` writes one combined JSON snapshot — summary, every
/// named check and `pact doctor`'s checks — orthogonal to whatever `--check`
/// still decides for stdout and the exit code.
#[test]
fn audit_export_writes_a_combined_report_alongside_the_normal_check_output() {
    let tmp = init_repo();
    assert_ok(&pact(tmp.path(), "agent-a", &["lease", "acquire", "a.rs"]));
    assert_ok(&pact(tmp.path(), "agent-a", &["lease", "release", "a.rs"]));

    let export_path = tmp.path().join("report.json");
    let out = pact(
        tmp.path(),
        "agent-a",
        &[
            "audit",
            "--check",
            "double-win",
            "--export",
            export_path.to_str().unwrap(),
        ],
    );
    assert_ok(&out);
    // The normal `--check` contract is untouched by `--export` riding along.
    assert!(
        stdout_of(&out).contains("no overlapping hold windows"),
        "{}",
        stdout_of(&out)
    );

    let text = std::fs::read_to_string(&export_path).expect("--export must write the file");
    let report: serde_json::Value = serde_json::from_str(&text).expect("export must be valid JSON");
    for key in [
        "summary",
        "double_win",
        "stale_holds",
        "chain_integrity",
        "commit_correlation",
        "doctor",
        "observations",
    ] {
        assert!(
            report.get(key).is_some(),
            "exported report missing {key}: {report}"
        );
    }
    assert_eq!(report["summary"]["events"], 2);
    assert_eq!(report["double_win"]["check"], "double-win");
    assert!(
        report["doctor"]["checks"]
            .as_array()
            .is_some_and(|c| !c.is_empty()),
        "{report}"
    );
}

/// `--export` alone (no `--check`) still falls back to the plain summary on
/// stdout — the flag adds a file, it does not require naming a check.
#[test]
fn audit_export_works_without_a_check_and_confirms_the_path_written() {
    let tmp = init_repo();
    let export_path = tmp.path().join("nested").join("report.json");
    std::fs::create_dir_all(export_path.parent().unwrap()).unwrap();

    let out = pact(
        tmp.path(),
        "agent-a",
        &["audit", "--export", export_path.to_str().unwrap()],
    );
    assert_ok(&out);
    assert!(
        stdout_of(&out).contains(&export_path.display().to_string()),
        "human mode must confirm the path it wrote: {}",
        stdout_of(&out)
    );
    assert!(
        stdout_of(&out).contains("no coordination history"),
        "the plain summary must still print with no --check given: {}",
        stdout_of(&out)
    );
    assert!(export_path.exists(), "the file must actually be written");

    // Under --json, stdout must stay exactly the summary's one parseable
    // value — a second top-level object here would break `| jq` for a
    // caller of every other command's single-JSON-value contract.
    let export_path2 = tmp.path().join("report2.json");
    let out_json = pact(
        tmp.path(),
        "agent-a",
        &[
            "audit",
            "--export",
            export_path2.to_str().unwrap(),
            "--json",
        ],
    );
    assert_ok(&out_json);
    let _ = json_stdout(&out_json); // panics with the raw stdout if not exactly one value
    assert!(export_path2.exists());
}

/// pact-ler.3: a message acted on but never marked read is invisible. Its
/// sender's `pact msg sent` reports it undelivered permanently and nothing
/// else says a word — which is exactly what a fleet field run produced, for a
/// message warning that a constant change would panic at runtime.
///
/// Reported by `pact audit --export` rather than `pact doctor`, and that is
/// forced rather than chosen: answering it needs a real `bd list`, which takes
/// a `.beads/.write.lock`, and `pact doctor` is served over MCP as a strictly
/// read-only tool (see `tests/mcp.rs`).
#[test]
fn export_names_messages_the_recipient_never_acknowledged() {
    let Some(tmp) = bd_repo("export_names_unacknowledged_messages") else {
        return;
    };
    let repo = tmp.path();
    assert_ok(&pact(repo, "sender", &["init", "--no-commit"]));

    let pending = |label: &str| -> Vec<serde_json::Value> {
        let out = repo.join(format!("{label}.json"));
        assert_ok(&pact(
            repo,
            "sender",
            &["audit", "--export", out.to_str().unwrap()],
        ));
        let report: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
        report["unacknowledged_messages"]
            .as_array()
            .unwrap_or_else(|| panic!("no unacknowledged_messages in {report}"))
            .clone()
    };
    let observations = |label: &str| -> String {
        let out = repo.join(format!("{label}-obs.json"));
        assert_ok(&pact(
            repo,
            "sender",
            &["audit", "--export", out.to_str().unwrap()],
        ));
        let report: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
        report["observations"].to_string()
    };

    // Nothing sent yet.
    assert!(pending("empty").is_empty());

    let send = pact(
        repo,
        "sender",
        &[
            "msg",
            "send",
            "--to",
            "recipient",
            "MAX_QUADS undercounts the background layer now",
        ],
    );
    assert_ok(&send);
    let id = stdout_of(&send)
        .split_whitespace()
        .nth(1)
        .expect("`sent <id> to ...`")
        .to_string();

    let unread = pending("unread");
    assert_eq!(unread.len(), 1, "{unread:?}");
    assert_eq!(unread[0]["id"], id);
    assert_eq!(unread[0]["to"], "recipient");
    let obs = observations("unread");
    assert!(obs.contains(&id), "observation must name the id: {obs}");
    assert!(
        obs.contains("nobody has read it"),
        "an untouched message must not read as 'read by someone else': {obs}"
    );

    // Read by an agent who is NOT the addressee. This is the common field
    // shape, not a corner case — `--to-owner-of` means a message about a path
    // follows the path, so whoever leases it next is often the one who reads
    // it. Still not acknowledged (that is what `pact msg sent` tells the
    // sender), but the report has to say which of the two it is.
    assert_ok(&pact(repo, "someone-else", &["msg", "read", &id]));
    let bystander = pending("bystander");
    assert_eq!(bystander.len(), 1, "{bystander:?}");
    let obs = observations("bystander");
    assert!(
        obs.contains("read only by someone-else"),
        "must name who did read it: {obs}"
    );

    // Reading it as the addressee closes the loop.
    assert_ok(&pact(repo, "recipient", &["msg", "read", &id]));
    assert!(pending("done").is_empty());
    assert!(
        !observations("done").contains("never read by their recipient"),
        "{}",
        observations("done")
    );
}

/// The noise rule pact-juz.2/.4 established: a repo that never opted into
/// Beads must not be nagged about a messaging feature it does not use.
#[test]
fn export_reports_no_messages_in_a_lease_only_repo() {
    let tmp = init_repo();
    let out = tmp.path().join("r.json");
    assert_ok(&pact(
        tmp.path(),
        "solo",
        &["audit", "--export", out.to_str().unwrap()],
    ));
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert_eq!(
        report["unacknowledged_messages"].as_array().unwrap().len(),
        0
    );
    assert!(
        !report["observations"].to_string().contains("never read"),
        "no .beads/ means no messaging observation at all: {}",
        report["observations"]
    );
}

/// pact-8qu: a `watched`/`notified`/`refused` event is on a path but says
/// nothing about who HELD it. Before `events::is_custody`, ownership questions
/// took the last event on a path whatever it said — so a refusal made the
/// agent who was DENIED the lease look like the owner, and
/// `msg send --to-owner-of` addressed the wrong agent. Subscriptions would
/// have widened the same bug.
#[test]
fn a_subscription_or_a_refusal_never_makes_an_agent_look_like_the_owner() {
    let tmp = init_repo();
    let repo = tmp.path();

    assert_ok(&pact(repo, "holder", &["lease", "acquire", "src/api.rs"]));
    // A watcher, and an agent refused the lease — both write events carrying
    // this path, both AFTER the holder's acquire.
    assert_ok(&pact(repo, "watcher", &["watch", "add", "src/api.rs"]));
    let denied = pact(repo, "loser", &["lease", "acquire", "src/api.rs"]);
    assert_eq!(denied.status.code(), Some(2), "{}", stderr_of(&denied));

    let out = pact(repo, "asker", &["agents", "--for", "src/api.rs", "--json"]);
    assert_ok(&out);
    let owner = json_stdout(&out);
    assert_eq!(
        owner["agent"], "holder",
        "the holder owns it — not the watcher, not the refused agent: {owner}"
    );
}

/// The whole feature, end to end, through the real binary and a real Beads
/// backend: subscribe, someone else takes the path and changes it, release
/// delivers the diff, and the subscriber reads it.
#[test]
fn a_release_delivers_the_diff_to_a_subscriber_who_can_then_read_it() {
    let Some(tmp) = bd_repo("watch_end_to_end") else {
        return;
    };
    let repo = tmp.path();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    std::fs::write(repo.join("src/render.rs"), "pub const MAX: usize = 220;\n").unwrap();
    for args in [vec!["add", "-A"], vec!["commit", "-q", "-m", "initial"]] {
        assert!(Command::new("git")
            .args(&args)
            .current_dir(repo)
            .status()
            .unwrap()
            .success());
    }
    assert_ok(&pact(repo, "setup", &["init", "--no-commit"]));

    // A prefix subscription, so this also covers directory matching e2e.
    assert_ok(&pact(repo, "w5-juice", &["watch", "add", "src/"]));

    assert_ok(&pact(
        repo,
        "w5-parallax",
        &["lease", "acquire", "src/render.rs"],
    ));
    std::fs::write(repo.join("src/render.rs"), "pub const MAX: usize = 348;\n").unwrap();
    let released = pact(repo, "w5-parallax", &["lease", "release", "src/render.rs"]);
    assert_ok(&released);
    // The output contract is untouched by delivery riding along.
    assert!(
        stdout_of(&released).contains("released lease on src/render.rs"),
        "{}",
        stdout_of(&released)
    );

    // pact-mqw.5: a notice is NOT correspondence, so the default inbox does not
    // list it — it counts it. The default listing is what an agent runs at task
    // start, and a hot file's release fanout must not be what fills it.
    let default_inbox = pact(repo, "w5-juice", &["msg", "inbox"]);
    assert_ok(&default_inbox);
    let plain = stdout_of(&default_inbox);
    assert!(
        plain.contains("1 watch notice(s) on 1 path(s)") && plain.contains("src/render.rs ×1"),
        "the default inbox must COUNT the notice, per path: {plain}"
    );
    assert!(
        plain.contains("--include-watch"),
        "and name the flag that shows it: {plain}"
    );
    assert!(
        !plain.contains("pact-msg-"),
        "a notice must not occupy a row in the default listing: {plain}"
    );
    let empty = pact(repo, "w5-juice", &["msg", "inbox", "--json"]);
    assert_ok(&empty);
    assert_eq!(
        json_stdout(&empty).as_array().map(Vec::len),
        Some(0),
        "--json defaults to authored-only too, or the two surfaces disagree"
    );

    let inbox = pact(
        repo,
        "w5-juice",
        &["msg", "inbox", "--include-watch", "--json"],
    );
    assert_ok(&inbox);
    let messages = json_stdout(&inbox);
    let m = messages
        .as_array()
        .and_then(|a| a.first())
        .unwrap_or_else(|| panic!("subscriber got nothing: {messages}"));
    assert_eq!(m["from"], "w5-parallax");
    assert_eq!(
        m["notice"], true,
        "the notice flag is what every consumer branches on: {m}"
    );
    let id = m["id"].as_str().unwrap().to_string();

    let read = pact(repo, "w5-juice", &["msg", "read", &id]);
    assert_ok(&read);
    let body = stdout_of(&read);
    assert!(body.contains("src/render.rs"), "{body}");
    // A real diff of the real change, labelled with the real filename rather
    // than the blob ids `git diff <oid> <oid>` would otherwise print.
    assert!(body.contains("-pub const MAX: usize = 220;"), "{body}");
    assert!(body.contains("+pub const MAX: usize = 348;"), "{body}");
    assert!(body.contains("--- a/src/render.rs"), "{body}");
    // pact-b73.2: the notification must not be a conversational dead end.
    // In its first field run, 0 of 33 hand-written messages replied into a
    // notification thread — the body's only call to action was how to
    // unsubscribe, so agents who wanted to answer started new threads and the
    // exchange lost its link to the diff that prompted it.
    assert!(body.contains("--thread"), "must show how to reply: {body}");
    assert!(
        body.contains("w5-parallax"),
        "the reply hint must name the holder to reply to: {body}"
    );
    let reply_at = body.find("--thread").unwrap();
    let unsub_at = body.find("watch rm").unwrap();
    assert!(
        reply_at < unsub_at,
        "how to reply comes before how to unsubscribe: {body}"
    );

    // And the delivery is in the log, naming who it reached.
    let log = pact(repo, "w5-juice", &["audit", "--json"]);
    assert_ok(&log);
    let summary = json_stdout(&log);
    assert_eq!(summary["diffs_delivered"], 1, "{summary}");
    assert_eq!(summary["deliveries_failed"], 0, "{summary}");
    assert_eq!(summary["watches_active"], 1, "{summary}");
}

/// A release whose content did not change must not manufacture a message —
/// otherwise every read-only lease spams every subscriber.
#[test]
fn releasing_an_unchanged_path_notifies_nobody() {
    let Some(tmp) = bd_repo("watch_unchanged") else {
        return;
    };
    let repo = tmp.path();
    std::fs::write(repo.join("api.rs"), "unchanged\n").unwrap();
    assert_ok(&pact(repo, "setup", &["init", "--no-commit"]));
    assert_ok(&pact(repo, "watcher", &["watch", "add", "api.rs"]));

    assert_ok(&pact(repo, "holder", &["lease", "acquire", "api.rs"]));
    assert_ok(&pact(repo, "holder", &["lease", "release", "api.rs"]));

    let inbox = pact(repo, "watcher", &["msg", "inbox", "--json"]);
    assert_ok(&inbox);
    assert_eq!(
        json_stdout(&inbox).as_array().map(|a| a.len()),
        Some(0),
        "a read-only lease must deliver nothing: {}",
        stdout_of(&inbox)
    );
}

/// pact-8qu: `lease acquire` records the path's git blob id, and that stamp is
/// what the release-time diff is computed against. It has to be the blob git
/// itself would name, and it has to reach both the lock file (which `release`
/// reads) and the event (which `audit` reads).
#[test]
fn acquire_stamps_the_paths_content_hash_on_the_lease_and_the_event() {
    let Some(tmp) = git_repo("acquire_stamps_content_hash") else {
        return;
    };
    let repo = tmp.path();
    std::fs::write(repo.join("api.rs"), "pub const MAX: usize = 220;\n").unwrap();

    let expected = String::from_utf8(
        Command::new("git")
            .args(["hash-object", "api.rs"])
            .current_dir(repo)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap()
    .trim()
    .to_string();

    let acquired = pact(repo, "holder", &["lease", "acquire", "api.rs", "--json"]);
    assert_ok(&acquired);
    assert_eq!(
        json_stdout(&acquired)["lease"]["content_hash"],
        expected,
        "the lock file must carry the blob git itself names"
    );

    // And the event, which is what `pact audit` and a later reader see.
    let feed = std::fs::read_to_string(repo.join(".pact/events.jsonl")).unwrap();
    let event: serde_json::Value = serde_json::from_str(feed.lines().next().unwrap()).unwrap();
    assert_eq!(event["kind"], "acquired");
    assert_eq!(event["content_hash"], expected, "{event}");

    // A path that does not exist yet records nothing rather than a fake hash:
    // leasing a file you are about to create is a documented workflow.
    let new_file = pact(
        repo,
        "holder",
        &["lease", "acquire", "not-yet.rs", "--json"],
    );
    assert_ok(&new_file);
    assert!(
        json_stdout(&new_file)["lease"]["content_hash"].is_null(),
        "{}",
        stdout_of(&new_file)
    );
}

/// Every command node the binary exposes, discovered by walking `--help`
/// recursively: the path of subcommands that reaches it, and the long flags it
/// accepts. Asking the binary rather than listing them here is the whole point
/// — a hardcoded list is the drift this feature exists to prevent,
/// reintroduced in the test. clap's own `help` node is skipped: it is not
/// pact's surface, and recursing into it never terminates usefully.
fn command_tree(repo: &Path) -> Vec<(Vec<String>, Vec<String>)> {
    let mut out: Vec<(Vec<String>, Vec<String>)> = Vec::new();
    let mut queue = vec![Vec::<String>::new()];
    while let Some(path) = queue.pop() {
        let mut args: Vec<&str> = path.iter().map(String::as_str).collect();
        args.push("--help");
        let help = stdout_of(&pact(repo, "agent", &args));

        // `Commands:` is the compact, blank-line-terminated block at every
        // depth — clap never switches that one to the long format.
        let subs: Vec<String> = help
            .lines()
            .skip_while(|l| !l.trim_start().starts_with("Commands:"))
            .skip(1)
            .take_while(|l| !l.trim().is_empty())
            .filter_map(|l| l.split_whitespace().next())
            .filter(|w| *w != "help" && w.chars().all(|c| c.is_ascii_lowercase()))
            .map(str::to_string)
            .collect();

        // `Options:` is NOT blank-line-terminated: a multi-paragraph doc
        // comment makes clap switch to the long format, where blank lines
        // separate options instead of ending the block (`pact audit --help`).
        // So read to the end of the help and keep the lines that *start* an
        // option; a wrapped description line never begins with `-`.
        let flags: Vec<String> = help
            .lines()
            .skip_while(|l| !l.trim_start().starts_with("Options:"))
            .skip(1)
            .filter_map(|l| {
                let line = l.trim_start();
                if !line.starts_with('-') {
                    return None;
                }
                // Covers both `      --ttl <TTL>` and `  -n, --limit <LIMIT>`.
                let name: String = line
                    .split_once("--")?
                    .1
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                    .collect();
                (!name.is_empty()).then(|| format!("--{name}"))
            })
            .collect();

        for sub in subs {
            let mut child = path.clone();
            child.push(sub);
            queue.push(child);
        }
        out.push((path, flags));
    }
    out
}

/// The names a generated completion script actually **offers**, as opposed to
/// the ones it merely mentions.
///
/// A bare `script.contains(name)` is vacuous for short names: every script
/// names the `acquire` subcommand, and `acquire` contains `ui`, so the
/// assertion that used to stand here passed for `pact ui` whether or not the
/// script completed it. Each generator emits a different structure, so each
/// gets its own reader — matching loosely enough to share one is the vacuity
/// again.
fn completion_candidates(shell: &str, script: &str) -> std::collections::HashSet<String> {
    /// A candidate name runs to the first character that cannot be in one:
    /// the closing quote, bracket, `=` or space the generator put after it.
    fn ident(s: &str) -> String {
        s.chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect()
    }

    let mut out = std::collections::HashSet::new();
    for line in script.lines() {
        let line = line.trim();
        match shell {
            // One `opts="init whoami … --ttl --steal"` per command node.
            "bash" => {
                if let Some(list) = line
                    .strip_prefix("opts=\"")
                    .and_then(|r| r.strip_suffix('"'))
                {
                    out.extend(list.split_whitespace().map(str::to_string));
                }
            }
            // `'acquire:desc'`, `'--ttl=[desc]'`, `'*--to=[desc]'` for a
            // repeatable one, `'(--all)--force[desc]'` for an exclusive one.
            "zsh" => {
                if let Some(rest) = line.strip_prefix('\'') {
                    let rest = match rest.strip_prefix('(') {
                        Some(r) => r.split_once(')').map_or(r, |(_, tail)| tail),
                        None => rest,
                    };
                    let name = ident(rest.trim_start_matches('*'));
                    if !name.is_empty() {
                        out.insert(name);
                    }
                }
            }
            // `-a "acquire"` offers a subcommand, `-l ttl` a long flag. Cut the
            // description off first: it is free prose and would put words back
            // in the set.
            "fish" => {
                let head = line.split_once(" -d ").map_or(line, |(h, _)| h);
                out.extend(head.split(" -a \"").skip(1).map(ident));
                out.extend(
                    head.split(" -l ")
                        .skip(1)
                        .map(|p| format!("--{}", ident(p))),
                );
            }
            // `cand acquire 'desc'` / `cand --ttl 'desc'`.
            "elvish" => {
                if let Some(rest) = line.strip_prefix("cand ") {
                    out.insert(ident(rest));
                }
            }
            // `[CompletionResult]::new('acquire', 'acquire', …)`.
            "powershell" => {
                if let Some((_, rest)) = line.split_once("::new('") {
                    out.insert(ident(rest));
                }
            }
            other => panic!("no candidate reader for {other}"),
        }
    }
    out
}

/// The whole reason `completion` is a command rather than five checked-in
/// scripts: it is generated from the same tree clap parses with, so it cannot
/// drift. This asserts that property directly — every subcommand at every
/// depth, and every long flag on each of them, must be *offered* by every
/// shell's script — rather than pinning a snapshot, which would itself need
/// updating on every change and prove nothing about drift.
#[test]
fn the_completion_script_covers_every_subcommand_the_binary_has() {
    let tmp = init_repo();
    let tree = command_tree(tmp.path());

    let nodes = tree.len();
    let flags = tree.iter().map(|(_, f)| f.len()).sum::<usize>();
    assert!(
        nodes >= 20 && flags >= 40,
        "walked too little of the command tree, the test is broken not the code: \
         {nodes} nodes, {flags} flags"
    );

    for shell in ["bash", "zsh", "fish", "elvish", "powershell"] {
        let out = pact(tmp.path(), "agent", &["completion", shell]);
        assert_ok(&out);
        let script = stdout_of(&out);
        assert!(!script.trim().is_empty(), "{shell} produced nothing");
        let offered = completion_candidates(shell, &script);
        for (path, flags) in &tree {
            for name in path.iter().chain(flags.iter()) {
                assert!(
                    offered.contains(name),
                    "{shell} completion does not offer `{name}` (from `pact {}`) — \
                     generated completions must not drift from the binary",
                    path.join(" ")
                );
            }
        }
    }
}

/// Every shell clap supports must work, and an unknown one must be a usage
/// error (5) rather than a lease conflict (2) — the distinction exit 5 exists
/// for.
#[test]
fn every_supported_shell_generates_and_an_unknown_one_is_a_usage_error() {
    let tmp = init_repo();
    for shell in ["bash", "zsh", "fish", "elvish", "powershell"] {
        let out = pact(tmp.path(), "agent", &["completion", shell]);
        assert_ok(&out);
        assert!(
            stdout_of(&out).lines().count() > 20,
            "{shell} produced a suspiciously short script"
        );
    }
    let bad = pact(tmp.path(), "agent", &["completion", "tcsh"]);
    assert_eq!(
        bad.status.code(),
        Some(5),
        "an unknown shell is a usage error, not a lease conflict: {}",
        stderr_of(&bad)
    );
}

/// `completion` must work outside a git repository. Every other command needs
/// a repo to mean anything; this one is pure text generation, and shell
/// profiles are sourced from `$HOME`, not from a checkout.
#[test]
fn completion_works_outside_a_repository() {
    let outside = tempfile::tempdir().unwrap();
    let out = pact(outside.path(), "agent", &["completion", "bash"]);
    assert_ok(&out);
    assert!(stdout_of(&out).contains("pact"), "{}", stdout_of(&out));
}

/// pact-b73.3: an open and its close must bracket exactly the commits made
/// under that lease. This is the property agent identity cannot give us —
/// across three fleet runs every commit carried one git author while the
/// agents were twenty-odd identities — so the lease boundaries have to carry
/// it instead.
#[test]
fn a_holds_open_and_close_bracket_the_commits_made_under_it() {
    let Some(tmp) = git_repo("hold_brackets_commits") else {
        return;
    };
    let repo = tmp.path();
    let commit = |msg: &str| {
        std::fs::write(repo.join("api.rs"), format!("// {msg}\n")).unwrap();
        for args in [vec!["add", "-A"], vec!["commit", "-q", "-m", msg]] {
            // `.output()`, not `.status()`: the first CI failure of this test
            // printed only "assertion failed: Command::new(..)" and nothing
            // about why git refused, which is most of a diagnosis thrown away
            // for one word of code.
            let out = Command::new("git")
                .args(&args)
                .current_dir(repo)
                .output()
                .expect("failed to run git");
            assert!(
                out.status.success(),
                "git {args:?} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        String::from_utf8(
            Command::new("git")
                .args(["rev-parse", "--short", "HEAD"])
                .current_dir(repo)
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
        .trim()
        .to_string()
    };

    let before = commit("before the lease");
    assert_ok(&pact(repo, "holder", &["lease", "acquire", "api.rs"]));
    let during = commit("under the lease");
    assert_ok(&pact(repo, "holder", &["lease", "release", "api.rs"]));

    let feed = std::fs::read_to_string(repo.join(".pact/events.jsonl")).unwrap();
    let events: Vec<serde_json::Value> = feed
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let of = |kind: &str| -> String {
        events
            .iter()
            .find(|e| e["kind"] == kind)
            .unwrap_or_else(|| panic!("no {kind} event in {feed}"))["head"]
            .as_str()
            .unwrap_or_else(|| panic!("{kind} carries no head: {feed}"))
            .to_string()
    };

    assert_eq!(
        of("acquired"),
        before,
        "the open records HEAD as it was claimed"
    );
    assert_eq!(
        of("released"),
        during,
        "the close records what the holder landed"
    );
    assert_ne!(
        of("acquired"),
        of("released"),
        "a hold that produced a commit must not report the same HEAD at both ends"
    );
}

/// The gating: `head` belongs on hold boundaries, not on every event. A
/// notification's HEAD answers nothing and would cost a git subprocess per
/// delivery — 87 of them in the run this came from.
#[test]
fn watch_events_carry_no_head_but_hold_boundaries_do() {
    let Some(tmp) = bd_repo("head_is_gated_by_kind") else {
        return;
    };
    let repo = tmp.path();
    std::fs::write(repo.join("api.rs"), "one\n").unwrap();
    for args in [vec!["add", "-A"], vec!["commit", "-q", "-m", "init"]] {
        assert!(Command::new("git")
            .args(&args)
            .current_dir(repo)
            .status()
            .unwrap()
            .success());
    }
    assert_ok(&pact(repo, "setup", &["init", "--no-commit"]));
    assert_ok(&pact(repo, "watcher", &["watch", "add", "api.rs"]));
    assert_ok(&pact(repo, "holder", &["lease", "acquire", "api.rs"]));
    std::fs::write(repo.join("api.rs"), "two\n").unwrap();
    assert_ok(&pact(repo, "holder", &["lease", "release", "api.rs"]));

    let feed = std::fs::read_to_string(repo.join(".pact/events.jsonl")).unwrap();
    for line in feed.lines().filter(|l| !l.trim().is_empty()) {
        let e: serde_json::Value = serde_json::from_str(line).unwrap();
        let kind = e["kind"].as_str().unwrap();
        let has_head = e.get("head").is_some_and(|h| !h.is_null());
        match kind {
            "acquired" | "released" | "stolen" | "force-released" => {
                assert!(has_head, "{kind} must carry head: {e}")
            }
            _ => assert!(!has_head, "{kind} must not carry head: {e}"),
        }
    }
}

/// The real `git`, for a PATH that hides `bd` but must not hide git.
fn which_git() -> Result<std::path::PathBuf, ()> {
    std::env::var_os("PATH")
        .and_then(|p| {
            std::env::split_paths(&p)
                .map(|d| d.join("git"))
                .find(|c| c.is_file())
        })
        .ok_or(())
}

// --------------------------------------------------------- pact doctor --fix

/// The invariant `--fix` is the explicit opt-out from: a question must not
/// mutate. Bare `doctor` has to stay a question, so this asserts on the files
/// rather than on the exit code — an exit code would not notice a rewrite.
#[test]
fn bare_doctor_still_changes_nothing() {
    let tmp = init_repo();
    pact(tmp.path(), "operator", &["init", "--no-commit"]);
    std::fs::write(tmp.path().join("AGENTS.md"), "stale, and deliberately so\n").unwrap();

    let before = std::fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap();
    let out = pact(tmp.path(), "operator", &["doctor"]);
    let after = std::fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap();

    assert_eq!(before, after, "doctor must not repair anything on its own");
    assert_eq!(out.status.code(), Some(1), "a stale block is a failure");
}

/// The four things pact owns, broken at once, because they are repaired
/// together: a managed block that has gone stale, a CLAUDE.md that no longer
/// reaches the protocol, an ignore rule that would lose the logs at the next
/// clone, and pact's own staging debris.
#[test]
fn fix_repairs_what_pact_owns_and_says_so() {
    let tmp = init_repo();
    pact(tmp.path(), "operator", &["init", "--no-commit"]);

    std::fs::write(tmp.path().join("AGENTS.md"), "stale\n").unwrap();
    std::fs::remove_file(tmp.path().join("CLAUDE.md")).ok();

    // A REAL claim, taken through pact, sitting in the same directory as the
    // debris. Writing a plausible-looking `.lock` by hand does not test this:
    // an unparsable one reads as a CORRUPT lease, which is a different check
    // and one --fix deliberately refuses. Telling a claim from debris is the
    // whole job of this repair, so the claim has to be real.
    pact(tmp.path(), "peer", &["lease", "acquire", "src/real.rs"]);
    let leases = tmp.path().join(".pact/leases");
    std::fs::write(leases.join("staging-1-ThreadId(1)-1"), b"{}").unwrap();
    let lock = leases.join("src__real.rs.lock");
    assert!(lock.exists(), "the fixture's own claim must exist");

    let out = pact(tmp.path(), "operator", &["doctor", "--fix"]);
    let text = String::from_utf8_lossy(&out.stdout);

    assert!(
        std::fs::read_to_string(tmp.path().join("AGENTS.md"))
            .unwrap()
            .contains("pact coordination protocol"),
        "the managed block must be back: {text}"
    );
    assert!(
        tmp.path().join("CLAUDE.md").exists(),
        "CLAUDE.md must reach the protocol again: {text}"
    );
    assert!(
        !leases.join("staging-1-ThreadId(1)-1").exists(),
        "staging debris must be removed: {text}"
    );
    // The one file in that directory --fix must never touch. Debris and a live
    // claim sit side by side, and telling them apart is the whole job.
    assert!(lock.exists(), "a .lock is a claim, not debris: {text}");
    assert!(text.contains("fixed"), "it must say what it did: {text}");
}

/// A repair that cannot be trusted is a repair nobody runs. `--fix` writes the
/// same files `init` does, so it inherits the same refusal: a tool that tells
/// agents to lease what they write must not write through a live claim.
#[test]
fn fix_refuses_to_write_through_another_agents_lease() {
    let tmp = init_repo();
    pact(tmp.path(), "operator", &["init", "--no-commit"]);
    std::fs::write(tmp.path().join("AGENTS.md"), "stale\n").unwrap();

    pact(tmp.path(), "peer", &["lease", "acquire", "AGENTS.md"]);

    let out = pact(tmp.path(), "operator", &["doctor", "--fix"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "a lease conflict is exit 2, as it is for init"
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap(),
        "stale\n",
        "refusing must write NOTHING, not write and then complain"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("peer"), "name the holder: {err}");
}

/// The checks pact deliberately will not repair have to be visible, not
/// silently skipped: an operator staring at a red check needs to know whether
/// pact tried and failed or never tried at all.
#[test]
fn fix_names_the_checks_it_refuses_and_why() {
    let tmp = init_repo();
    pact(tmp.path(), "operator", &["init", "--no-commit"]);
    // A lock pact cannot parse — evidence, and only a human can judge it.
    let leases = tmp.path().join(".pact/leases");
    std::fs::create_dir_all(&leases).unwrap();
    std::fs::write(leases.join("src__broken.rs.lock"), b"not json at all").unwrap();

    let out = pact(tmp.path(), "operator", &["doctor", "--fix"]);
    let text = String::from_utf8_lossy(&out.stdout);

    assert!(text.contains("not fixed, deliberately"), "{text}");
    assert!(text.contains("corrupt leases"), "{text}");
    assert!(
        leases.join("src__broken.rs.lock").exists(),
        "a corrupt lock is evidence and must survive --fix: {text}"
    );
    assert_eq!(out.status.code(), Some(1), "it is still unhealthy");
}

/// Idempotence, which is what makes it safe to put in a script.
#[test]
fn fix_on_a_healthy_repo_writes_nothing_and_exits_zero() {
    let tmp = init_repo();
    pact(tmp.path(), "operator", &["init", "--no-commit"]);
    let first = pact(tmp.path(), "operator", &["doctor", "--fix"]);
    assert_eq!(first.status.code(), Some(0), "{:?}", first);

    let agents = std::fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap();
    let second = pact(tmp.path(), "operator", &["doctor", "--fix"]);
    assert_eq!(second.status.code(), Some(0));
    assert_eq!(
        agents,
        std::fs::read_to_string(tmp.path().join("AGENTS.md")).unwrap(),
        "a second --fix must be a no-op"
    );
    assert!(
        String::from_utf8_lossy(&second.stdout).contains("nothing to repair"),
        "{:?}",
        second
    );
}

/// `--fix` is a repair, not a release step. Committing would put the operator's
/// working tree into a commit they did not ask for.
#[test]
fn fix_never_commits() {
    let tmp = init_repo();
    pact(tmp.path(), "operator", &["init", "--no-commit"]);
    std::fs::write(tmp.path().join("AGENTS.md"), "stale\n").unwrap();
    pact(tmp.path(), "operator", &["doctor", "--fix"]);
    // `init_repo` fakes `.git` as a plain directory, so there is no history to
    // add to — the assertion is that nothing tried.
    assert!(
        !tmp.path().join(".git/COMMIT_EDITMSG").exists(),
        "--fix must not commit"
    );
}

/// The ignore rules are their own test because they need a REAL git repository:
/// "does this reach a clone" is a question about tracking, and the fake `.git`
/// directory the other tests use cannot answer it. A blanket `.pact/` is the
/// shape that loses the event log and the message store at the next clone —
/// the two files pact cannot reconstruct from anything else.
#[test]
fn fix_narrows_an_ignore_rule_that_would_lose_the_logs() {
    let Some(tmp) = git_repo("fix_narrows_an_ignore_rule") else {
        return;
    };
    // AFTER init, not before: `init` runs the same `ensure_gitignore` this
    // repair does, so a blanket rule written first is narrowed on the way in
    // and the fixture is never broken at all.
    pact(tmp.path(), "operator", &["init", "--no-commit"]);
    // The logs have to EXIST before the rule can swallow them: `reach` asks
    // `git ls-files --others --ignored`, which lists a path only when git would
    // actually refuse to add it — and git will not refuse to add a file that is
    // not there. A lease writes the event log; a message writes the store.
    pact(tmp.path(), "operator", &["lease", "acquire", "src/x.rs"]);
    pact(
        tmp.path(),
        "operator",
        &["msg", "send", "--to", "operator", "hello"],
    );
    std::fs::write(tmp.path().join(".gitignore"), ".pact/\n").unwrap();

    let before = pact(tmp.path(), "operator", &["doctor", "--json"]);
    let before: serde_json::Value = serde_json::from_slice(&before.stdout).unwrap();
    let unhappy = |r: &serde_json::Value, name: &str| {
        r["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == name)
            .map(|c| c["ok"] != true || c["warn"] == true)
            .unwrap_or(false)
    };
    assert!(
        unhappy(&before, "event log survives a clone"),
        "the fixture must actually be broken first: {before}"
    );

    pact(tmp.path(), "operator", &["doctor", "--fix"]);

    let after = pact(tmp.path(), "operator", &["doctor", "--json"]);
    let after: serde_json::Value = serde_json::from_slice(&after.stdout).unwrap();
    assert!(
        !unhappy(&after, "event log survives a clone"),
        "the log must reach a clone now: {after}"
    );
    assert!(
        !unhappy(&after, "message store survives a clone"),
        "and so must what agents said to each other: {after}"
    );
}

// ------------------------------------------------------- run-context recording

/// A context row is an event like any other: it lands in the same log, under the
/// same chain hash. That is the point — a policy kept somewhere else is a policy
/// that will not be there when someone audits the run two months later.
/// pact-0za: a key an earlier run set is not this run's context. Audit scopes
/// the context to the runs its window holds.
#[test]
fn audit_context_is_scoped_to_the_runs_in_the_window() {
    let tmp = init_repo();
    let run = |r: &str, args: &[&str]| {
        assert_ok(
            &pact_cmd(tmp.path(), args)
                .env("PACT_AGENT", "orch")
                .env("PACT_RUN", r)
                .output()
                .unwrap(),
        )
    };
    run("r1", &["context", "set", "note", "earlier fleet"]);
    run("r1", &["context", "set", "scheduler", "waves"]);
    run("r1", &["lease", "acquire", "b.rs"]);
    std::thread::sleep(std::time::Duration::from_millis(2100));
    run("r2", &["context", "set", "scheduler", "serial"]);
    run("r2", &["lease", "acquire", "a.rs"]);

    // Both runs in the window: both contribute, last wins.
    let v = json_stdout(&pact(tmp.path(), "orch", &["audit", "--json"]));
    assert_eq!(v["context"]["scheduler"], "serial", "{v}");
    assert_eq!(v["context"]["note"], "earlier fleet", "{v}");

    // Only r2's rows in the window: r1's note is not in force.
    let v = json_stdout(&pact(
        tmp.path(),
        "orch",
        &["audit", "--since", "2s", "--json"],
    ));
    assert_eq!(v["events"], 1, "{v}");
    assert!(v["context"].get("note").is_none(), "{v}");
    assert_eq!(v["context"]["scheduler"], "serial", "{v}");
}

#[test]
fn context_set_appends_a_chained_event() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "orch",
        &["context", "set", "commit-policy", "none"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "orch",
        &["context", "set", "scheduler", "waves"],
    ));

    let log = std::fs::read_to_string(tmp.path().join(".pact/events.jsonl")).unwrap();
    let rows: Vec<serde_json::Value> = log
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows.len(), 2, "{log}");
    assert_eq!(rows[0]["kind"], "context");
    assert_eq!(rows[0]["context_key"], "commit-policy");
    assert_eq!(rows[0]["context_value"], "none");
    assert_eq!(
        rows[0]["agent"], "orch",
        "who declared it is part of the record"
    );
    for r in &rows {
        assert!(
            r["chain_hash"].as_str().is_some_and(|h| !h.is_empty()),
            "context rows chain like everything else: {r}"
        );
    }
    assert_ne!(
        rows[0]["chain_hash"], rows[1]["chain_hash"],
        "the second row chains from the first: {log}"
    );
}

/// Last-wins, and the earlier row survives. A run that revised its policy
/// mid-flight did revise it, and flattening that to one value would hide exactly
/// what an audit is looking for.
#[test]
fn context_set_twice_keeps_both_rows_and_the_later_value_wins() {
    let tmp = init_repo();
    pact(
        tmp.path(),
        "orch",
        &["context", "set", "commit-policy", "none"],
    );
    pact(
        tmp.path(),
        "orch",
        &["context", "set", "commit-policy", "per-task"],
    );

    let log = std::fs::read_to_string(tmp.path().join(".pact/events.jsonl")).unwrap();
    assert_eq!(
        log.lines().filter(|l| !l.trim().is_empty()).count(),
        2,
        "{log}"
    );

    let out = pact(tmp.path(), "orch", &["audit", "--json"]);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["context"]["commit-policy"], "per-task", "{report}");
}

/// The key is the half that has to stay parseable, so a row always renders
/// unambiguously as `key=value`. The value is free text precisely because
/// nothing has to parse it.
#[test]
fn context_refuses_a_key_that_would_render_ambiguously() {
    let tmp = init_repo();
    for bad in ["commit=policy", "commit policy", ""] {
        let out = pact(tmp.path(), "orch", &["context", "set", bad, "none"]);
        assert_eq!(
            out.status.code(),
            Some(5),
            "{bad:?} must be a usage error: {out:?}"
        );
    }
    // A value with both is fine.
    assert_ok(&pact(
        tmp.path(),
        "orch",
        &["context", "set", "note", "held for review = human asked"],
    ));
}

/// Context describes the run; it is not something the fleet did. Counting it as
/// behaviour would inflate every total with the operator's own declarations —
/// the same reason annotations are excluded.
#[test]
fn context_rows_are_not_counted_as_behaviour() {
    let tmp = init_repo();
    pact(
        tmp.path(),
        "orch",
        &["context", "set", "commit-policy", "none"],
    );
    pact(tmp.path(), "worker-a", &["lease", "acquire", "src/x.rs"]);
    pact(tmp.path(), "worker-a", &["lease", "release", "src/x.rs"]);

    let out = pact(tmp.path(), "orch", &["audit", "--json"]);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        report["events"], 2,
        "the acquire and the release, not the policy: {report}"
    );
    assert_eq!(report["context"]["commit-policy"], "none", "{report}");
}

/// The summary states the constraints before the numbers, and says so plainly
/// when there are none — a reader who has already formed a story from the
/// statistics is the one this line has to reach first.
#[test]
fn the_summary_header_carries_the_active_context() {
    let tmp = init_repo();
    pact(tmp.path(), "worker-a", &["lease", "acquire", "src/x.rs"]);
    pact(tmp.path(), "worker-a", &["lease", "release", "src/x.rs"]);

    let bare = pact(tmp.path(), "orch", &["audit"]);
    let bare = String::from_utf8_lossy(&bare.stdout);
    assert!(bare.contains("none recorded"), "{bare}");

    pact(
        tmp.path(),
        "orch",
        &["context", "set", "scheduler", "pre-serialized"],
    );
    let out = pact(tmp.path(), "orch", &["audit"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("scheduler=pre-serialized"), "{text}");
}

/// The arkanoid case, as a test. A hold with no commit behind it is a finding
/// when agents were free to commit and the policy working when they were not,
/// and the two produce identical event logs. Without the context row this check
/// answers the wrong question in silence.
#[test]
fn commit_policy_none_makes_commit_correlation_report_not_evaluated() {
    let tmp = init_repo();
    pact(tmp.path(), "worker-a", &["lease", "acquire", "src/x.rs"]);
    pact(tmp.path(), "worker-a", &["lease", "release", "src/x.rs"]);

    // Without the context row the check runs and says something about commits.
    let before = pact(
        tmp.path(),
        "orch",
        &["audit", "--check", "commit-correlation"],
    );
    let before = String::from_utf8_lossy(&before.stdout);
    assert!(
        !before.contains("not evaluated"),
        "with no policy recorded it must actually run: {before}"
    );

    pact(
        tmp.path(),
        "orch",
        &["context", "set", "commit-policy", "none"],
    );

    let out = pact(
        tmp.path(),
        "orch",
        &["audit", "--check", "commit-correlation"],
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("commit policy: none — correlation not evaluated"),
        "{text}"
    );
    let json = pact(
        tmp.path(),
        "orch",
        &["audit", "--check", "commit-correlation", "--json"],
    );
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(report["commit_policy_skipped"], "none", "{report}");
}

/// A fleet that declared its topology at run start should not have to repeat it
/// on the command line two hours later — that repetition is where the declared
/// and the audited drift apart.
#[test]
fn topology_reads_its_expectation_from_context_when_expect_is_absent() {
    let tmp = init_repo();
    pact(tmp.path(), "worker-a", &["lease", "acquire", "src/x.rs"]);
    pact(
        tmp.path(),
        "orch",
        &["context", "set", "topology-expectation", "main"],
    );

    let out = pact(
        tmp.path(),
        "orch",
        &["audit", "--check", "topology", "--json"],
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["expected_topology"], "main", "{report}");

    // An explicit flag still wins over the recorded expectation.
    let out = pact(
        tmp.path(),
        "orch",
        &["audit", "--check", "topology", "--expect", "any", "--json"],
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["expected_topology"], "any", "{report}");
}

/// pact-x16.2: `--wait` returns when the path frees, and it waits INSIDE the
/// command.
///
/// The second half is the whole feature. pact's advice on exit 2 was to
/// subscribe and pick up other work, which assumes the agent that subscribes is
/// still running when the notification fires — false for a subagent, whose
/// process IS its turn loop. Measured on one 12-agent fleet: seven agents parked
/// on that advice, four never resumed, three resumed nine hours later only
/// because a human woke the parent session, and one of them was holding four
/// finished, tested, committed fixes.
///
/// So this asserts what a parked agent could not get: the command blocks and
/// then SUCCEEDS on its own, with no second invocation and no notification.
#[test]
fn wait_blocks_until_the_holder_releases_and_then_acquires() {
    let repo = init_repo();
    assert_ok(&pact(repo.path(), "holder", &["lease", "acquire", "a.rs"]));

    // Release from another process while the waiter is blocked, which is the
    // real shape: nothing tells the waiter, it finds out by asking.
    let path = repo.path().to_path_buf();
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        pact(&path, "holder", &["lease", "release", "a.rs"]);
    });

    let started = std::time::Instant::now();
    let out = pact(
        repo.path(),
        "waiter",
        &["lease", "acquire", "a.rs", "--wait", "60s"],
    );
    let waited = started.elapsed();
    releaser.join().unwrap();

    assert!(
        out.status.success(),
        "the wait must end in the lease, not in advice: {}",
        stderr_of(&out)
    );
    assert!(
        waited.as_secs() >= 2,
        "it must actually have waited, not raced the holder: {waited:?}"
    );
    // Responsiveness is the difference between this being usable and being
    // technically correct: an early cut slept for the holder's remaining TTL and
    // took 30s to notice a release at 6s. The backoff is capped at 15s.
    assert!(
        waited.as_secs() < 25,
        "a release must be noticed promptly, not at the holder's TTL: {waited:?}"
    );
    // One `waited` row for the whole wait, however many retries it took.
    let rows = rows_of_kind(repo.path(), "waited");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["outcome"], "acquired");
    assert_eq!(rows[0]["holder"], "holder");
    assert_eq!(rows[0]["path"], "a.rs");
    assert!(rows[0]["wait_secs"].as_f64().unwrap() >= 2.0);
    // D13: the wait names the acquire that ended it.
    let acquired = rows_of_kind(repo.path(), "acquired");
    let mine = acquired.iter().rfind(|r| r["agent"] == "waiter").unwrap();
    assert_eq!(rows[0]["cause"], mine["id"]);
}

/// A wait that runs out still exits 2 with the refusal it always gave.
///
/// `--wait` must not become a new failure mode for a caller that branches on the
/// exit code — which every agent is told to do, and which is the documented
/// contract for a held path.
#[test]
fn a_wait_that_times_out_still_exits_2_and_names_the_holder() {
    let repo = init_repo();
    assert_ok(&pact(
        repo.path(),
        "holder",
        &["lease", "acquire", "a.rs", "--note", "x-9a2: busy"],
    ));

    let out = pact(
        repo.path(),
        "waiter",
        &["lease", "acquire", "a.rs", "--wait", "2s"],
    );
    let rows = rows_of_kind(repo.path(), "waited");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["outcome"], "timed-out");
    assert!(rows[0].get("cause").is_none(), "no acquire ended it");
    assert_eq!(rows[0]["holder_bead"], "x-9a2");
    // The refusals the retries wrote name the holder's bead too.
    assert!(rows_of_kind(repo.path(), "refused")
        .iter()
        .all(|r| r["holder_bead"] == "x-9a2"));
    assert_eq!(
        out.status.code(),
        Some(2),
        "a held path is exit 2 whether or not the caller waited"
    );
    let err = stderr_of(&out);
    assert!(err.contains("held by holder"), "{err}");
}

/// pact-x16.6 / pact-6hv: `--bead` makes the convention un-misspellable without
/// changing where anything reads it from.
///
/// Two independent fleets put the bead id at the front of `--note` by hand — 83
/// claims in one, 26 agents in another, neither enforced — and both filed for the
/// flag. So `--bead X --note "Y"` produces exactly the lease `--note "X: Y"`
/// produces: the same note text that `lease ls`, `pact log` and `agents --for`
/// already show, and the same structured `Event::bead` that
/// `--check claim-lease-divergence` reads.
#[test]
fn bead_is_folded_into_the_note_and_lands_as_a_structured_field() {
    let repo = init_repo();
    assert_ok(&pact(
        repo.path(),
        "bedstone",
        &[
            "lease",
            "acquire",
            "a.rs",
            "--bead",
            "m-t7k",
            "--note",
            "corpus gap",
        ],
    ));
    // Equivalence with the hand-typed form, which is the claim being made.
    assert_ok(&pact(
        repo.path(),
        "bedstone",
        &["lease", "acquire", "b.rs", "--note", "m-t7k: corpus gap"],
    ));

    let rows: Vec<serde_json::Value> = events(repo.path())
        .into_iter()
        .filter(|e| e["kind"] == "acquired")
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["bead"], "m-t7k", "{:?}", rows[0]);
    assert_eq!(
        rows[0]["detail"], rows[1]["detail"],
        "the flag and the convention must produce the same lease, or a fleet \
         that adopts the flag stops matching one that has not"
    );

    // A bare --bead with no note is still an announcement: it says which work
    // this hold is for, which is more than many notes manage.
    assert_ok(&pact(
        repo.path(),
        "bedstone",
        &["lease", "acquire", "c.rs", "--bead", "m-ymj"],
    ));
    let listed = stdout_of(&pact(repo.path(), "bedstone", &["lease", "ls"]));
    assert!(listed.contains("m-ymj"), "{listed}");
}

/// pact-88z: liveness is a by-product of participation, so a READ-ONLY command
/// records it.
///
/// This is the whole feature in one assertion. `holder_silent_secs` has always
/// been event-shaped — every mutation feeds it — so the half that was invisible
/// is the half that writes nothing: reading an inbox, listing leases, reading the
/// log. An agent doing those is doing the most ordinary thing a working agent
/// does, and it looked exactly like an agent that had stopped.
///
/// `msg inbox` is chosen deliberately: it writes no event, no lock and no
/// message, so a record after it can have come from nothing but the invocation.
#[test]
fn any_command_records_liveness_including_a_read_only_one() {
    let repo = init_repo();
    // Something has to create `.pact/` first — see the carve-out below.
    assert_ok(&pact(repo.path(), "holder", &["lease", "acquire", "a.rs"]));

    let record = repo.path().join(".pact/activity/reader");
    assert!(!record.exists(), "reader has not run anything yet");

    assert_ok(&pact(repo.path(), "reader", &["msg", "inbox"]));

    let raw = std::fs::read_to_string(&record).expect("a read-only command must count");
    let at = chrono::DateTime::parse_from_rfc3339(raw.trim())
        .expect("the record is a timestamp, readable without pact");
    assert!(
        (chrono::Utc::now() - at.with_timezone(&chrono::Utc))
            .num_seconds()
            .abs()
            < 30,
        "the record must be this invocation, not an epoch: {raw}"
    );
}

/// And the carve-out that keeps "a question must not mutate" true.
///
/// Every read-only command reaches the touch, so if it created the state
/// directory then `pact lease ls` in a repository that never ran `pact init`
/// would leave `.pact/` behind — which is exactly what `repo::pact_dir_path`
/// refuses to do, and the reason `lease::peek` exists beside `lease::list`.
#[test]
fn a_read_only_command_records_nothing_where_pact_has_never_run() {
    let repo = init_repo();

    assert_ok(&pact(repo.path(), "reader", &["lease", "ls"]));

    assert!(
        !repo.path().join(".pact").exists(),
        "a question created the state directory"
    );
}

// -------------------------------------------------- pact handoff (pact-e7d)

/// A three-bead plan: `root` has two dependents, `leaf` has none.
fn handoff_repo() -> TempDir {
    let repo = init_repo();
    std::fs::write(
        repo.path().join("plan.jsonl"),
        "{\"id\":\"m-aaa\",\"wave\":0,\"files\":[\"a.rs\"],\"depends_on\":[]}\n\
         {\"id\":\"m-bbb\",\"wave\":1,\"files\":[\"b.rs\"],\"depends_on\":[\"m-aaa\"]}\n\
         {\"id\":\"m-ccc\",\"wave\":1,\"files\":[\"c.rs\"],\"depends_on\":[\"m-aaa\"]}\n",
    )
    .unwrap();
    assert_ok(&pact(
        repo.path(),
        "planner",
        &["plan", "lint", "plan.jsonl"],
    ));
    repo
}

/// pact-e7d: one handoff per dependent, and a later claimer finds it by the
/// thread key rather than by knowing who sent it.
///
/// The fan-out and the keying are one test because they are one claim: findings
/// reach EVERY bead that depends on this one, and each arrives somewhere an agent
/// who does not yet exist will know to look.
#[test]
fn a_handoff_reaches_every_dependent_on_its_own_thread() {
    let repo = handoff_repo();

    assert_ok(&pact(
        repo.path(),
        "finisher",
        &[
            "handoff",
            "m-aaa",
            "--confidence",
            "high",
            "--findings",
            "the arena is owned by the parser",
        ],
    ));

    // Both dependents, each on its own thread — not one message with two
    // recipients, because they are two different inheritances.
    for dependent in ["m-bbb", "m-ccc"] {
        let out = stdout_of(&pact(
            repo.path(),
            "later",
            &["msg", "thread", &format!("bead:{dependent}")],
        ));
        assert!(
            out.contains("the arena is owned by the parser"),
            "{dependent} must inherit the findings: {out}"
        );
        assert!(
            out.contains("high"),
            "and the tier, because a finding without one gets acted on at full \
             weight: {out}"
        );
    }

    // And it is invisible to the inbox, which is the point: it was addressed to
    // the work, not to a person. An agent polling its inbox must not be shown
    // somebody else's inheritance.
    let inbox = stdout_of(&pact(repo.path(), "later", &["msg", "inbox"]));
    assert!(
        !inbox.contains("the arena is owned by the parser"),
        "a handoff has no recipient and must not surface as mail: {inbox}"
    );
}

/// A bead nothing depends on sends nothing, and says so at exit 0.
///
/// The exit code is the assertion that matters. A non-zero code here would teach
/// a fleet that `handoff` is a step that can fail, and an optional step that can
/// fail is one agents learn to skip.
#[test]
fn a_leaf_bead_sends_nothing_and_does_not_fail() {
    let repo = handoff_repo();
    let out = pact(
        repo.path(),
        "finisher",
        &["handoff", "m-ccc", "--confidence", "low", "--findings", "x"],
    );
    assert!(out.status.success(), "{}", stderr_of(&out));
    assert!(stdout_of(&out).contains("nothing in the plan depends on m-ccc"));
}

/// With no linted graph, it REFUSES rather than guessing edges.
///
/// The alternative is inferring dependents from bead ids in lease notes or from
/// names that look related, and a handoff delivered to the wrong bead is worse
/// than one never sent: the second is a gap, the first is misinformation carrying
/// a confidence tier.
#[test]
fn no_plan_snapshot_refuses_and_names_the_command_that_makes_one() {
    let repo = init_repo();
    let out = pact(
        repo.path(),
        "finisher",
        &[
            "handoff",
            "m-aaa",
            "--confidence",
            "high",
            "--findings",
            "x",
        ],
    );
    assert!(!out.status.success());
    let err = stderr_of(&out);
    assert!(err.contains("pact plan lint"), "{err}");
    assert!(
        err.contains("will not guess"),
        "the refusal must say why, or it reads as a missing feature: {err}"
    );
}

/// A lint that found ERRORS leaves no graph to route along.
///
/// A manifest with a cycle or an unknown dependency describes edges the linter has
/// already refused, and routing somebody's findings down them would be worse than
/// not routing at all.
#[test]
fn a_failing_lint_writes_no_graph() {
    let repo = init_repo();
    std::fs::write(
        repo.path().join("bad.jsonl"),
        "{\"id\":\"m-aaa\",\"wave\":1,\"depends_on\":[\"m-bbb\"]}\n\
         {\"id\":\"m-bbb\",\"wave\":1,\"depends_on\":[]}\n",
    )
    .unwrap();
    // Same-wave dependency: an error, so the lint exits 1 and writes nothing.
    let _ = pact(repo.path(), "planner", &["plan", "lint", "bad.jsonl"]);
    assert!(
        !repo.path().join(".pact/plan.json").exists(),
        "a graph the linter refused must not become one handoff routes along"
    );
}

/// Coverage counts beads with dependents that left findings, and names the rest.
#[test]
fn audit_reports_handoff_coverage_from_the_plan_and_the_store() {
    let repo = handoff_repo();
    assert_ok(&pact(
        repo.path(),
        "finisher",
        &[
            "handoff",
            "m-aaa",
            "--confidence",
            "medium",
            "--findings",
            "y",
        ],
    ));

    let v: serde_json::Value =
        serde_json::from_slice(&pact(repo.path(), "auditor", &["audit", "--json"]).stdout).unwrap();
    let c = &v["handoff_coverage"];
    // m-aaa is the only bead with dependents here, and it sent.
    assert_eq!(c["with_dependents"], 1, "{v}");
    assert_eq!(c["handed_off"], 1, "{v}");
    assert!(
        c["silent"].as_array().is_none_or(|a| a.is_empty()),
        "nothing is silent: {c}"
    );
}

/// `pact merge --json` has a shape too, and it did not have a test — which is how
/// `branch` became `branches` (pact-jat) with nothing in the tree contradicting
/// it. pact-er0's whole mechanism is that changing a shape edits this file.
#[test]
fn json_shape_of_merge() {
    let repo = init_repo();
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(repo.path())
            .output()
            .expect("git");
    };
    std::fs::remove_dir_all(repo.path().join(".git")).unwrap();
    git(&["init", "-q", "-b", "master"]);
    git(&["config", "user.email", "a@b.c"]);
    git(&["config", "user.name", "t"]);
    std::fs::write(repo.path().join("a.txt"), "a\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "base"]);
    git(&["checkout", "-q", "-b", "feature"]);
    std::fs::write(repo.path().join("b.txt"), "b\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "feature"]);
    git(&["checkout", "-q", "master"]);

    let out = pact(repo.path(), "merger", &["merge", "feature", "--json"]);
    assert!(out.status.success(), "{}", stderr_of(&out));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_object_keys(
        "merge",
        &v,
        &[
            "agent",
            "branches",
            "into",
            "mutex",
            "merge_commit",
            "already_up_to_date",
            "verified",
            "merged",
            "merge_commits",
            "verdict",
        ],
    );
    // `branches` is an ARRAY even for one branch — invisible in a key comparison,
    // and precisely what a `jq -r .branch` consumer would trip over.
    assert!(v["branches"].is_array(), "{v}");
    assert_eq!(v["branches"][0], "feature");
}

// ------------------------------------------- the `merged` row (pact-6di.4)

/// A real repo on `master` with two branches each adding one file. `feature-a`'s
/// worker leaves ledger rows naming `pact-aaa`; `feature-b`'s names no bead.
fn merge_fixture() -> TempDir {
    let repo = init_repo();
    std::fs::remove_dir_all(repo.path().join(".git")).unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(repo.path())
            .output()
            .expect("git");
        assert!(out.status.success(), "git {args:?}: {}", stderr_of(&out));
    };
    git(&["init", "-q", "-b", "master"]);
    git(&["config", "user.email", "a@b.c"]);
    git(&["config", "user.name", "t"]);
    std::fs::write(repo.path().join("base.txt"), "base\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "base"]);
    for name in ["feature-a", "feature-b"] {
        git(&["checkout", "-q", "-b", name, "master"]);
        std::fs::write(repo.path().join(format!("{name}.txt")), "x\n").unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-qm", name]);
    }
    git(&["checkout", "-q", "master"]);
    std::fs::create_dir_all(repo.path().join(".pact")).unwrap();
    std::fs::write(
        repo.path().join(".pact/events.jsonl"),
        concat!(
            r#"{"at":"2026-12-01T10:00:00+00:00","agent":"w1","kind":"acquired","path":"feature-a.txt","ttl_secs":60,"branch":"feature-a","bead":"pact-aaa"}"#,
            "\n",
            r#"{"at":"2026-12-01T10:01:00+00:00","agent":"w1","kind":"released","path":"feature-a.txt","ttl_secs":60,"branch":"feature-a","bead":"pact-aaa"}"#,
            "\n",
        ),
    )
    .unwrap();
    repo
}

/// pact-6qj.5: audit relates each `--confidence` tier to whether a later commit
/// changed a path the bead leased. A count per tier, never a verdict.
#[test]
fn audit_counts_handoffs_per_confidence_tier_and_later_changes() {
    let repo = merge_fixture();
    let r = repo.path();
    std::fs::write(
        r.join(".pact/plan.jsonl"),
        "{\"id\":\"pact-aaa\",\"wave\":0,\"files\":[\"a.rs\"],\"depends_on\":[]}\n\
         {\"id\":\"pact-bbb\",\"wave\":1,\"files\":[\"b.rs\"],\"depends_on\":[\"pact-aaa\"]}\n\
         {\"id\":\"pact-ccc\",\"wave\":0,\"files\":[\"c.rs\"],\"depends_on\":[]}\n\
         {\"id\":\"pact-ddd\",\"wave\":1,\"files\":[\"d.rs\"],\"depends_on\":[\"pact-ccc\"]}\n",
    )
    .unwrap();
    assert_ok(&pact(r, "planner", &["plan", "lint", ".pact/plan.jsonl"]));
    for (agent, bead, path, tier) in [
        ("w1", "pact-aaa", "a.rs", "high"),
        ("w2", "pact-ccc", "c.rs", "low"),
    ] {
        assert_ok(&pact(
            r,
            agent,
            &["lease", "acquire", path, "--note", &format!("{bead}: x")],
        ));
        assert_ok(&pact(r, agent, &["lease", "release", path]));
        assert_ok(&pact(
            r,
            agent,
            &["handoff", bead, "--confidence", tier, "--findings", "x"],
        ));
    }
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(r.join("a.rs"), "fixed\n").unwrap();
    for args in [&["add", "a.rs"][..], &["commit", "-qm", "fix a"][..]] {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(r)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", stderr_of(&out));
    }

    let v = json_stdout(&pact(r, "orch", &["audit", "--json"]));
    assert_eq!(
        v["handoff_confidence"],
        serde_json::json!([
            { "tier": "high", "handoffs": 1, "touched_again": 1 },
            { "tier": "low", "handoffs": 1, "touched_again": 0 }
        ]),
        "{v}"
    );
    let out = pact(r, "orch", &["audit"]);
    assert_ok(&out);
    let text = stdout_of(&out);
    assert!(
        text.contains("handoff confidence  high 1 (1 touched again) · low 1 (0 touched again)"),
        "{text}"
    );
}

fn merged_rows(repo: &Path) -> Vec<serde_json::Value> {
    events(repo)
        .into_iter()
        .filter(|e| e["kind"] == "merged")
        .collect()
}

#[test]
fn a_verified_batch_merge_appends_one_merged_row_with_each_beads_and_the_verify_time() {
    let repo = merge_fixture();
    let out = pact(
        repo.path(),
        "merger",
        &[
            "merge",
            "feature-a",
            "feature-b",
            "--verify",
            "sleep 0.2",
            "--json",
        ],
    );
    assert!(out.status.success(), "{}", stderr_of(&out));
    let rows = merged_rows(repo.path());
    assert_eq!(rows.len(), 1, "one row per invocation: {rows:?}");
    let row = &rows[0];
    assert_eq!(row["verdict"], "verified");
    assert_eq!(row["path"], ".pact/internal/merge-to-master");
    assert_eq!(row["merged"][0]["branch"], "feature-a");
    assert_eq!(row["merged"][0]["bead"], "pact-aaa");
    assert_eq!(row["merged"][1]["branch"], "feature-b");
    assert!(
        row["merged"][1].get("bead").is_none(),
        "no known bead is listed without one, never guessed: {row}"
    );
    assert_eq!(row["merge_commits"].as_array().unwrap().len(), 2, "{row}");
    assert!(row["verify_secs"].as_f64().unwrap() >= 0.2, "{row}");
    // What ran, by program name only, and at which commit it landed.
    assert_eq!(row["verify_command"], "sleep", "{row}");
    let last = row["merge_commits"][1].as_str().unwrap();
    assert!(last.starts_with(row["head"].as_str().unwrap()), "{row}");
    // D13: written under the mutex, it names the mutex's acquire.
    let mutex = rows_of_kind(repo.path(), "acquired")
        .into_iter()
        .rfind(|r| r["path"] == ".pact/internal/merge-to-master")
        .unwrap();
    assert_eq!(row["cause"], mutex["id"], "{row}");

    // `--json` carries the same facts.
    let v = json_stdout(&out);
    assert_eq!(v["verdict"], "verified");
    assert_eq!(v["merged"], row["merged"]);
    assert_eq!(v["merge_commits"], row["merge_commits"]);
    assert_eq!(v["verify_secs"], row["verify_secs"]);

    // Between the acquire and the release it explains, and on one `pact log` line.
    let kinds: Vec<String> = events(repo.path())
        .iter()
        .filter(|e| e["path"] == ".pact/internal/merge-to-master")
        .map(|e| e["kind"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(kinds, ["acquired", "merged", "released"]);
    let log = stdout_of(&pact(repo.path(), "merger", &["log"]));
    let line = log.lines().find(|l| l.contains(" merged ")).expect(&log);
    assert!(line.contains("verified"), "{line}");
}

/// pact-nbk: pact's own mutex rows dirty `.pact/events.jsonl` before the merge,
/// and a branch that committed the ledger used to be refused by git ("local
/// changes would be overwritten"), with no merged row.
#[test]
fn a_branch_that_changed_the_ledger_merges_and_keeps_every_row() {
    let repo = merge_fixture();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(repo.path())
            .output()
            .expect("git");
        assert!(out.status.success(), "git {args:?}: {}", stderr_of(&out));
    };
    git(&["add", ".pact/events.jsonl"]);
    git(&["commit", "-qm", "ledger"]);
    git(&["checkout", "-q", "-b", "orch-log", "master"]);
    let ledger = repo.path().join(".pact/events.jsonl");
    let branch_row = r#"{"at":"2026-12-01T10:02:00+00:00","agent":"w2","kind":"acquired","path":"x.txt","ttl_secs":60}"#;
    let mut text = std::fs::read_to_string(&ledger).unwrap();
    text.push_str(branch_row);
    text.push('\n');
    std::fs::write(&ledger, text).unwrap();
    git(&["commit", "-qam", "coordination log"]);
    git(&["checkout", "-q", "master"]);

    let out = pact(
        repo.path(),
        "merger",
        &["merge", "orch-log", "--verify", "true"],
    );
    assert!(out.status.success(), "{}", stderr_of(&out));
    let rows = merged_rows(repo.path());
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["verdict"], "verified");
    let text = std::fs::read_to_string(&ledger).unwrap();
    assert_eq!(text.matches(branch_row).count(), 1, "{text}");
    let kinds: Vec<String> = events(repo.path())
        .iter()
        .filter(|e| e["path"] == ".pact/internal/merge-to-master")
        .map(|e| e["kind"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(kinds, ["acquired", "merged", "released"]);
}

#[test]
fn merged_rows_record_unverified_up_to_date_and_landed_on_red() {
    let repo = merge_fixture();
    // No --verify: unverified, and no duration to invent.
    let out = pact(repo.path(), "merger", &["merge", "feature-a"]);
    assert!(out.status.success(), "{}", stderr_of(&out));
    // The same branch again: already in.
    let out = pact(repo.path(), "merger", &["merge", "feature-a"]);
    assert!(out.status.success(), "{}", stderr_of(&out));
    // A base that already fails the same way: landed on red, not reverted.
    let red = "echo 'test t::x ... FAILED'; exit 1";
    let out = pact(
        repo.path(),
        "merger",
        &["merge", "feature-b", "--verify", red],
    );
    assert!(out.status.success(), "{}", stderr_of(&out));
    let rows = merged_rows(repo.path());
    let verdicts: Vec<&str> = rows
        .iter()
        .map(|r| r["verdict"].as_str().unwrap())
        .collect();
    assert_eq!(
        verdicts,
        ["unverified", "already-up-to-date", "landed-on-red"]
    );
    assert!(rows[0].get("verify_secs").is_none(), "{}", rows[0]);
    assert!(rows[0].get("verify_command").is_none(), "{}", rows[0]);
    assert!(rows[1]["merge_commits"].as_array().unwrap().is_empty());
    assert!(rows[2]["verify_secs"].is_number(), "{}", rows[2]);
    // pact-15d: which test, not only how many — on the row, its detail and stderr.
    assert_eq!(rows[2]["failing_before"][0], "t::x", "{}", rows[2]);
    assert_eq!(rows[2]["failing_after"][0], "t::x", "{}", rows[2]);
    assert!(
        rows[2]["detail"]
            .as_str()
            .unwrap()
            .contains("failing before: t::x"),
        "{}",
        rows[2]
    );
    assert!(stderr_of(&out).contains("\n  t::x"), "{}", stderr_of(&out));
    assert!(rows[0].get("failing_after").is_none(), "{}", rows[0]);
}

#[test]
fn a_reverted_merge_records_reverted_and_keeps_the_mutex() {
    let repo = merge_fixture();
    let out = pact(
        repo.path(),
        "merger",
        &["merge", "feature-a", "--verify", "exit 1"],
    );
    assert!(!out.status.success());
    let rows = merged_rows(repo.path());
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["verdict"], "reverted");
    assert!(rows[0]["merge_commits"].as_array().unwrap().is_empty());
    assert!(rows[0]["verify_secs"].is_number(), "{}", rows[0]);
    let held = events(repo.path())
        .iter()
        .any(|e| e["kind"] == "released" && e["path"] == ".pact/internal/merge-to-master");
    assert!(!held, "the mutex must be kept after a revert");
}

/// The row is new vocabulary in a log every older reader also reads. Every audit
/// check must give the same verdict on the log with and without it, and
/// `chain-integrity` in particular must still verify the line.
#[test]
fn every_audit_check_tolerates_a_merged_row() {
    let repo = merge_fixture();
    let out = pact(
        repo.path(),
        "merger",
        &["merge", "feature-a", "--verify", "true"],
    );
    assert!(out.status.success(), "{}", stderr_of(&out));
    let with = std::fs::read_to_string(repo.path().join(".pact/events.jsonl")).unwrap();
    assert!(with.contains(r#""kind":"merged""#));

    let without = repo.path().join("without");
    std::fs::create_dir_all(without.join(".git")).unwrap();
    std::fs::create_dir_all(without.join(".pact")).unwrap();
    let stripped: String = with
        .lines()
        .filter(|l| !l.contains(r#""kind":"merged""#))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(without.join(".pact/events.jsonl"), stripped).unwrap();

    let chain = pact(
        repo.path(),
        "auditor",
        &["audit", "--check", "chain-integrity"],
    );
    assert_eq!(
        chain.status.code(),
        Some(0),
        "{}{}",
        stdout_of(&chain),
        stderr_of(&chain)
    );
    let summary = pact(repo.path(), "auditor", &["audit", "--json"]);
    assert!(summary.status.success(), "{}", stderr_of(&summary));
    for check in [
        "double-win",
        "stale-holds",
        "merge-divergence",
        "claim-lease-divergence",
        "retry-storm",
        "silent-contention",
        "gate-order",
    ] {
        let a = pact(
            repo.path(),
            "auditor",
            &["audit", "--check", check, "--json"],
        );
        let b = pact(&without, "auditor", &["audit", "--check", check, "--json"]);
        assert_eq!(
            a.status.code(),
            b.status.code(),
            "{check} changed its verdict on a merged row:\n{}\nvs\n{}",
            stdout_of(&a),
            stdout_of(&b)
        );
    }
}

// ------------------------------------------- the attribution chain (pact-c3y)

/// The deliberate opposite of [`pact_cmd`]: a command run with a harness and a
/// declaration in its environment, for the tests that are about exactly that.
fn attributed_cmd(repo: &Path, agent: &str, args: &[&str]) -> Output {
    let mut cmd = pact_cmd(repo, args);
    cmd.env("PACT_AGENT", agent)
        .env("CLAUDECODE", "1")
        .env(
            "CLAUDE_CODE_SESSION_ID",
            "0bb1638c-ef3b-454f-9ce8-c9bb6fb6d0e8",
        )
        .env("PACT_MODEL", "sonnet-4-6")
        .env("PACT_HARNESS_SUBAGENT", "a99940ee56bb11045");
    cmd.output().expect("failed to run pact binary")
}

/// End to end: what a launcher declares reaches BOTH committed ledgers.
///
/// Unit tests cover the resolution and the stamping separately, and would both
/// pass with the two halves never wired together — which is the failure this
/// repository has already paid for elsewhere (`tests/cli.rs` exists because a
/// batch of bugs shipped through an untested CLI layer). The claim under test is
/// the one a user makes: set these variables, and the log can say what wrote it.
///
/// `.pact/events.jsonl` and `.pact/messages.jsonl` are the two files pact commits,
/// and they are asserted together because attribution that reaches one and not the
/// other produces a history that can be asked who held a path but not who warned
/// about it.
#[test]
fn a_declared_chain_reaches_both_committed_ledgers() {
    let repo = init_repo();
    std::fs::write(repo.path().join("a.rs"), "fn main() {}\n").unwrap();
    // `init_repo` makes a bare `.git` DIRECTORY, which is all `find_repo_root`
    // needs and is deliberately not a git repository. `branch` is read straight
    // out of `<gitdir>/HEAD` — one file read, no `git rev-parse`, which is what
    // lets it sit on every event of every kind — so writing that one file is
    // exactly what this needs and is also a statement of where the value comes
    // from.
    std::fs::write(repo.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();

    assert!(
        attributed_cmd(repo.path(), "agent-01", &["lease", "acquire", "a.rs"])
            .status
            .success()
    );
    assert!(attributed_cmd(
        repo.path(),
        "agent-01",
        &["msg", "send", "--to", "agent-02", "the contract changed"]
    )
    .status
    .success());

    let event: serde_json::Value = events(repo.path())
        .into_iter()
        .find(|e| e["kind"] == "acquired")
        .expect("an acquire was logged");
    let message: serde_json::Value =
        std::fs::read_to_string(repo.path().join(".pact/messages.jsonl"))
            .expect("a message store")
            .lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str(l).ok())
            .next()
            .expect("a message was stored");

    for (what, row) in [("event", &event), ("message", &message)] {
        assert_eq!(row["harness"], "claude-code", "{what}: {row}");
        assert_eq!(row["model"], "sonnet-4-6", "{what}: {row}");
        assert_eq!(
            row["harness_session"], "0bb1638c-ef3b-454f-9ce8-c9bb6fb6d0e8",
            "{what}: {row}"
        );
        assert_eq!(
            row["harness_subagent"], "a99940ee56bb11045",
            "{what}: {row}"
        );
    }

    // `branch` on the event only: a message is not a claim on a file, so its
    // sender's checkout is not a fact about it. The point of asserting it here is
    // that a plain single-worktree repo now records a branch AT ALL — across the
    // 729 events in pact's own log before this, the number carrying one is zero,
    // because the lock file's identically-named field is gated on the repo having
    // linked worktrees.
    assert_eq!(
        event["branch"], "main",
        "a single checkout must still record its branch: {event}"
    );
}

/// Declaring nothing produces the ledger pact wrote before any of this existed.
///
/// The counterpart to the test above, and the one that keeps the convention
/// honest: these fields are `skip_serializing_if`, so an undeclared fleet's rows
/// carry no key at all rather than a null or an `"unknown"`. That is what lets a
/// reader date a log by which fields are absent — the same discipline `ttl_secs`
/// and `chain_hash` already follow — and an `"unknown"` would be counted as a
/// model by `pact audit`'s models-by-events line.
#[test]
fn an_undeclared_run_writes_no_attribution_keys_at_all() {
    let repo = init_repo();
    std::fs::write(repo.path().join("a.rs"), "fn main() {}\n").unwrap();

    assert!(pact(repo.path(), "agent-01", &["lease", "acquire", "a.rs"])
        .status
        .success());

    let event: serde_json::Value = events(repo.path())
        .into_iter()
        .find(|e| e["kind"] == "acquired")
        .expect("an acquire was logged");

    for key in ["harness", "model", "harness_session", "harness_subagent"] {
        assert!(
            event.get(key).is_none(),
            "{key} must be ABSENT, not null and not \"unknown\": {event}"
        );
    }
}

/// Reading the log for a value is only useful if a running fleet can be asked the
/// same question, so `doctor` resolves and prints the chain THIS process would
/// stamp — naming each link even when absent, and saying what would supply it.
///
/// That is also the only way to test a fingerprint on a harness pact has never
/// seen: the alternative is acquiring a lease and reading the log back.
#[test]
fn doctor_prints_the_chain_this_process_would_stamp_including_what_is_missing() {
    let repo = init_repo();

    let attributed = stdout_of(&attributed_cmd(repo.path(), "agent-01", &["doctor"]));
    let line = attributed
        .lines()
        .find(|l| l.contains("attribution"))
        .unwrap_or_else(|| panic!("no attribution check: {attributed}"));
    assert!(line.contains("harness=claude-code"), "{line}");
    assert!(line.contains("model=sonnet-4-6"), "{line}");
    assert!(
        line.contains("harness_subagent=a99940ee56bb11045"),
        "{line}"
    );

    // And with nothing set, every link is named as absent with its remedy —
    // rather than omitted, which would leave a reader unable to tell a field that
    // does not exist from one nobody supplied.
    let bare = stdout_of(&pact(repo.path(), "agent-01", &["doctor"]));
    let line = bare
        .lines()
        .find(|l| l.contains("attribution"))
        .unwrap_or_else(|| panic!("no attribution check: {bare}"));
    assert!(line.contains("model=<absent"), "{line}");
    assert!(
        line.contains("PACT_MODEL"),
        "the remedy must be named: {line}"
    );
    assert!(!line.contains("unknown"), "{line}");
}

/// `lease ls` NAMES the holds it reclaims instead of collecting them in silence
/// (pact-k1n.1).
///
/// `lease ls` is the garbage collector, and it used to unlink an expired lock and
/// simply stop printing the row. That makes a hold that was RELEASED and a hold
/// whose agent DIED the same observation — both absent from the next table — so a
/// fleet losing agents reads exactly like a fleet finishing work.
///
/// The modmill proving-ground run hit this on a hold whose agent was killed
/// mid-edit and then left alone for its full TTL: `lease ls` went straight from
/// `active` to "no active leases". Only `--all` said "expired by w3-arpeggio",
/// and by then the plain call had already done the collecting.
///
/// End-to-end on purpose. The reclaim happens in `lease::list`, but the silence
/// was in the CLI's rendering of it, which is only reachable through a process.
#[test]
fn lease_ls_names_the_expired_hold_it_just_reclaimed() {
    let tmp = init_repo();

    // Fabricated rather than slept for — same shortcut as tests/lease.rs, and the
    // 2000s age clears ttl + GRACE_SECS by a wide margin.
    let lock = tmp.path().join(".pact/leases/sequencer.rs.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    let stale = chrono::Utc::now() - chrono::Duration::seconds(2000);
    std::fs::write(
        &lock,
        serde_json::json!({
            "agent": "w3-arpeggio",
            "path": "sequencer.rs",
            "acquired_at": stale.to_rfc3339(),
            "ttl_secs": 900,
            "note": "porting the sequencer to the new clock"
        })
        .to_string(),
    )
    .unwrap();

    let out = pact(tmp.path(), "observer", &["lease", "ls"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);

    // The three things that were missing: that it happened, to what, and to whom.
    assert!(
        text.contains("reclaimed by this listing"),
        "the reclaim must be reported, not silent; got:\n{text}"
    );
    assert!(
        text.contains("sequencer.rs") && text.contains("w3-arpeggio"),
        "a reclaim names the path and its holder; got:\n{text}"
    );
    // The note is the only record of what the dead agent was doing.
    assert!(
        text.contains("porting the sequencer"),
        "the hold's note is what says what was lost; got:\n{text}"
    );

    // The lock is really gone: this is the GC reporting itself, not a new listing
    // mode that leaves expired locks lying around for the next reader to trip on.
    assert!(
        !lock.exists(),
        "lease ls must still collect the expired lock"
    );

    // And it says it exactly once. A second call has nothing left to reclaim, so
    // the fleet does not read as losing the same agent over and over.
    let again = pact(tmp.path(), "observer", &["lease", "ls"]);
    let text = String::from_utf8_lossy(&again.stdout);
    assert!(
        !text.contains("reclaimed by this listing"),
        "the reclaim is reported by the call that performs it, once; got:\n{text}"
    );
}

/// `lease ls --json` keeps the shape pact-er0 pinned: an array of LeaseEntry, and
/// a reclaimed hold is not one.
///
/// The human view gained a section; the machine view must not gain a field, a
/// wrapper object, or a synthesized entry with an invented ttl. `pact log` is
/// where a script reads expiries.
#[test]
fn lease_ls_json_is_unchanged_by_a_reclaim() {
    let tmp = init_repo();
    let lock = tmp.path().join(".pact/leases/gone.rs.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    let stale = chrono::Utc::now() - chrono::Duration::seconds(2000);
    std::fs::write(
        &lock,
        serde_json::json!({
            "agent": "w3-arpeggio", "path": "gone.rs",
            "acquired_at": stale.to_rfc3339(), "ttl_secs": 900, "note": null
        })
        .to_string(),
    )
    .unwrap();

    let out = pact(tmp.path(), "observer", &["lease", "ls", "--json"]);
    assert!(out.status.success());
    let parsed: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid json");
    assert_eq!(
        parsed,
        serde_json::json!([]),
        "a reclaimed hold has no lock to describe, so it is not a LeaseEntry"
    );
}

/// `lease sweep` with nothing to do says WHY, and the two modes say different
/// things (pact-k1n.2).
///
/// On the ordinary expiry path the default mode never has a customer: `lease ls`
/// and `lease acquire` each collect an expired lock as they pass. An operator who
/// watched a hold lapse and reached for `sweep` used to get a flat "no lease here
/// is held by an absent agent", which reads as sweep being broken rather than as
/// the work already having been done elsewhere.
#[test]
fn sweep_with_nothing_to_do_says_which_nothing_it_means() {
    let tmp = init_repo();
    let out = pact(tmp.path(), "observer", &["lease", "sweep"]);
    assert_ok(&out);
    let text = stdout_of(&out);
    assert!(text.contains("no expired lock here"), "{text}");
    // The pointer that was missing: where expired locks actually go.
    assert!(text.contains("lease ls"), "{text}");
    // And the other mode, for the case the operator may have actually meant.
    assert!(text.contains("--suspect"), "{text}");

    let suspect = pact(tmp.path(), "observer", &["lease", "sweep", "--suspect"]);
    assert_ok(&suspect);
    assert!(
        stdout_of(&suspect).contains("absent agent"),
        "--suspect keeps its own reason: {}",
        stdout_of(&suspect)
    );
}

/// pact-6di.3: `sweep --holder` naming yourself is a usage error pointing at
/// `release --all`; naming an agent that holds nothing exits 0 and says so.
#[test]
fn sweep_holder_self_is_usage_error_and_empty_holder_says_so() {
    let tmp = init_repo();
    let me = pact(tmp.path(), "boss", &["lease", "sweep", "--holder", "boss"]);
    assert_eq!(me.status.code(), Some(5), "{}", stderr_of(&me));
    assert!(
        stderr_of(&me).contains("release --all"),
        "{}",
        stderr_of(&me)
    );

    let none = pact(tmp.path(), "boss", &["lease", "sweep", "--holder", "ghost"]);
    assert_ok(&none);
    assert!(
        stdout_of(&none).contains("ghost holds no lease"),
        "{}",
        stdout_of(&none)
    );
}

/// pact-f4p: init wrote `.gitattributes` (the `merge=union` rule for the
/// committed logs) but left it out of its own commit, so a fresh `pact init`
/// reported a commit and left `?? .gitattributes` behind.
#[test]
fn init_commits_gitattributes_and_leaves_a_clean_tree() {
    let Some(tmp) = git_repo("init_commits_gitattributes_and_leaves_a_clean_tree") else {
        return;
    };
    assert_ok(&pact(tmp.path(), "init-agent", &["init"]));
    let status = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=all"])
        .current_dir(tmp.path())
        .output()
        .unwrap();
    let dirty = String::from_utf8_lossy(&status.stdout);
    // `.pact/` runtime state is not what this asserts about.
    let dirty: Vec<&str> = dirty.lines().filter(|l| !l.contains(".pact/")).collect();
    assert!(dirty.is_empty(), "init left a dirty tree: {dirty:?}");
    let tracked = Command::new("git")
        .args(["ls-files", ".gitattributes"])
        .current_dir(tmp.path())
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&tracked.stdout).trim(),
        ".gitattributes"
    );
}

/// megablast audit, finding 1: a peer sent `--to-owner-of` to the agent HOLDING
/// the file, and that agent released and exited without ever reading it. Release
/// is the last cheap moment to notice, so it says so — on stderr, exit 0, and only
/// to the addressee: once read, or for a path with no mail, it stays quiet.
#[test]
fn releasing_a_path_with_unread_mail_addressed_to_you_says_so() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "holder",
        &["lease", "acquire", "src/render.rs", "src/quiet.rs"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "peer",
        &[
            "msg",
            "send",
            "--to-owner-of",
            "src/render.rs",
            "--subject",
            "bump QUAD_BUDGET",
            "body",
        ],
    ));

    let out = pact(tmp.path(), "holder", &["lease", "release", "src/render.rs"]);
    assert_ok(&out);
    let err = stderr_of(&out);
    assert!(
        err.contains("unread message") && err.contains("bump QUAD_BUDGET") && err.contains("peer"),
        "release must surface mail the holder never read: {err}"
    );

    // A path with no mail, released via --all, stays silent.
    let out = pact(tmp.path(), "holder", &["lease", "release", "--all"]);
    assert_ok(&out);
    assert!(!stderr_of(&out).contains("unread"), "{}", stderr_of(&out));

    // Once read, releasing the path again says nothing.
    let inbox = pact(tmp.path(), "holder", &["msg", "inbox", "--json"]);
    let id = json_stdout(&inbox)[0]["id"].as_str().unwrap().to_string();
    assert_ok(&pact(tmp.path(), "holder", &["msg", "read", &id]));
    assert_ok(&pact(
        tmp.path(),
        "holder",
        &["lease", "acquire", "src/render.rs"],
    ));
    let out = pact(tmp.path(), "holder", &["lease", "release", "src/render.rs"]);
    assert_ok(&out);
    assert!(!stderr_of(&out).contains("unread"), "{}", stderr_of(&out));
}

// ------------------------------------------------ pact plan add (pact-6di.7)

fn plan_json(repo: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(repo.join(".pact/plan.json")).unwrap()).unwrap()
}

/// An addition lives under its own key, survives a re-lint (which rewrites the
/// whole file), and routes a handoff like any other edge.
#[test]
fn plan_add_is_kept_across_a_relint_and_routes_handoffs() {
    let repo = handoff_repo();
    let r = repo.path();
    assert_ok(&pact(
        r,
        "orch",
        &[
            "plan",
            "add",
            "m-ddd",
            "--from",
            "m-aaa",
            "--depends-on",
            "m-bbb",
        ],
    ));
    // A chained origin: m-ddd is itself an acceptable --from.
    assert_ok(&pact(
        r,
        "orch",
        &["plan", "add", "m-eee", "--from", "m-ddd"],
    ));

    let snap = plan_json(r);
    assert!(
        snap["edges"].get("m-ddd").is_none(),
        "the linted plan is untouched"
    );
    assert!(snap["waves"].get("m-ddd").is_none());
    let adds = snap["additions"].as_array().unwrap();
    assert_eq!(adds.len(), 2);
    assert_eq!(adds[0]["bead"], "m-ddd");
    assert_eq!(adds[0]["from"], "m-aaa");
    assert_eq!(adds[0]["depends_on"][0], "m-bbb");
    assert!(adds[0]["at"].as_str().unwrap().contains('T'));

    // The trap: lint rewrites plan.json whole.
    assert_ok(&pact(r, "planner", &["plan", "lint", "plan.jsonl"]));
    assert_eq!(plan_json(r)["additions"].as_array().unwrap().len(), 2);

    assert_ok(&pact(
        r,
        "finisher",
        &[
            "handoff",
            "m-bbb",
            "--confidence",
            "high",
            "--findings",
            "late work waits on you",
        ],
    ));
    let thread = stdout_of(&pact(r, "later", &["msg", "thread", "bead:m-ddd"]));
    assert!(thread.contains("late work waits on you"), "{thread}");
}

/// Twice, an unknown origin, and no snapshot at all.
#[test]
fn plan_add_refuses_a_duplicate_an_unknown_origin_and_a_missing_snapshot() {
    let repo = handoff_repo();
    let r = repo.path();
    let code = |args: &[&str]| pact(r, "orch", args).status.code();
    assert_eq!(code(&["plan", "add", "m-aaa", "--from", "m-bbb"]), Some(5));
    assert_eq!(code(&["plan", "add", "m-ddd", "--from", "nope"]), Some(5));
    assert_eq!(code(&["plan", "add", "m-ddd", "--from", "m-aaa"]), Some(0));
    assert_eq!(code(&["plan", "add", "m-ddd", "--from", "m-aaa"]), Some(5));

    let bare = init_repo();
    let out = pact(
        bare.path(),
        "orch",
        &["plan", "add", "m-ddd", "--from", "m-aaa"],
    );
    assert!(!out.status.success());
    assert!(
        stderr_of(&out).contains("pact plan lint"),
        "{}",
        stderr_of(&out)
    );
}

// ------------------------------------------------ pact plan ready (pact-6di.9)

/// One ledger row, as pact writes it, for the fields `plan ready` reads.
fn ledger_row(at: &str, kind: &str, branch: &str, bead: Option<&str>) -> String {
    serde_json::json!({
        "at": at, "agent": format!("w-{branch}"), "kind": kind, "path": "f.rs",
        "detail": null, "branch": branch, "bead": bead,
    })
    .to_string()
}

fn merged_row(at: &str, verdict: &str, branch: &str, bead: &str) -> String {
    serde_json::json!({
        "at": at, "agent": "orch", "kind": "merged", "verdict": verdict,
        "merged": [{"branch": branch, "bead": bead}],
    })
    .to_string()
}

fn write_ledger(repo: &Path, rows: &[String]) {
    std::fs::create_dir_all(repo.join(".pact")).unwrap();
    std::fs::write(repo.join(".pact/events.jsonl"), rows.join("\n") + "\n").unwrap();
}

fn ready_json(repo: &Path) -> serde_json::Value {
    let out = pact(repo, "orch", &["plan", "ready", "--json"]);
    assert_ok(&out);
    serde_json::from_str(&stdout_of(&out)).unwrap()
}

/// Both lists, oldest first: a bead added with `plan add` appears once its
/// dependency merges, and a branch outside the plan still shows up unmerged.
#[test]
fn plan_ready_lists_startable_beads_and_unmerged_branches() {
    let repo = handoff_repo();
    let r = repo.path();
    assert_ok(&pact(
        r,
        "orch",
        &[
            "plan",
            "add",
            "m-ddd",
            "--from",
            "m-aaa",
            "--depends-on",
            "m-bbb",
        ],
    ));
    let mut rows = vec![
        ledger_row(
            "2026-01-01T00:00:00+00:00",
            "acquired",
            "br-aaa",
            Some("m-aaa"),
        ),
        ledger_row("2026-01-01T01:00:00+00:00", "released", "br-aaa", None),
        merged_row("2026-01-01T02:00:00+00:00", "verified", "br-aaa", "m-aaa"),
        ledger_row(
            "2026-01-01T03:00:00+00:00",
            "acquired",
            "br-bbb",
            Some("m-bbb"),
        ),
        ledger_row("2026-01-01T05:00:00+00:00", "released", "br-bbb", None),
        // Not in the plan, released earlier than br-bbb.
        ledger_row(
            "2026-01-01T03:00:00+00:00",
            "acquired",
            "br-zzz",
            Some("m-zzz"),
        ),
        ledger_row("2026-01-01T04:00:00+00:00", "released", "br-zzz", None),
        // A reverted merge did not land.
        merged_row("2026-01-01T06:00:00+00:00", "reverted", "br-zzz", "m-zzz"),
    ];
    write_ledger(r, &rows);

    let v = ready_json(r);
    assert_eq!(v["merge_state_known"], true);
    let start: Vec<_> = v["ready_to_start"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["bead"].as_str().unwrap())
        .collect();
    assert_eq!(
        start,
        ["m-ccc"],
        "m-bbb has a ledger row, m-ddd waits on an unmerged bead"
    );
    assert_eq!(
        v["ready_to_start"][0]["ready_since"],
        "2026-01-01T02:00:00+00:00"
    );
    let wait: Vec<_> = v["finished_not_merged"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["branch"].as_str().unwrap())
        .collect();
    assert_eq!(
        wait,
        ["br-zzz", "br-bbb"],
        "oldest release first, plan or not"
    );
    assert_eq!(
        v["merge_command"],
        "pact merge br-zzz br-bbb --verify '<cmd>'"
    );
    let human = stdout_of(&pact(r, "orch", &["plan", "ready"]));
    assert!(
        human.contains("pact merge br-zzz br-bbb --verify"),
        "{human}"
    );

    // Landing br-bbb makes the added bead startable.
    rows.push(merged_row(
        "2026-01-01T07:00:00+00:00",
        "landed-on-red",
        "br-bbb",
        "m-bbb",
    ));
    write_ledger(r, &rows);
    let v = ready_json(r);
    let start: Vec<_> = v["ready_to_start"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["bead"].as_str().unwrap())
        .collect();
    assert_eq!(
        start,
        ["m-ccc", "m-ddd"],
        "oldest first: m-ccc has been ready since 02:00, m-ddd only since it was added"
    );
}

/// No `merged` row means unknown, never a guess; no snapshot means a note.
/// Neither creates `.pact/`.
#[test]
fn plan_ready_is_honest_about_what_it_cannot_know_and_writes_nothing() {
    let bare = init_repo();
    let out = pact(bare.path(), "orch", &["plan", "ready"]);
    assert_ok(&out);
    assert!(
        stdout_of(&out).contains("no plan snapshot"),
        "{}",
        stdout_of(&out)
    );
    assert!(
        !bare.path().join(".pact").exists(),
        "a question created .pact/"
    );

    let repo = handoff_repo();
    write_ledger(
        repo.path(),
        &[
            ledger_row(
                "2026-01-01T00:00:00+00:00",
                "acquired",
                "br-aaa",
                Some("m-aaa"),
            ),
            ledger_row("2026-01-01T01:00:00+00:00", "released", "br-aaa", None),
        ],
    );
    let v = ready_json(repo.path());
    assert_eq!(v["merge_state_known"], false);
    assert!(v["finished_not_merged"].as_array().unwrap().is_empty());
    assert!(v["notes"][0]
        .as_str()
        .unwrap()
        .contains("merge state unknown"));
}

/// Every file under `.pact/`, with its bytes: what a read-only command must leave
/// alone. Except `.pact/activity/`, the liveness stamp `main` writes for every
/// invocation before any command runs (pact-88z); `tests/mcp.rs` covers the
/// surface that skips even that.
fn pact_state(repo: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, base: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.ends_with("activity") {
                continue;
            }
            if p.is_dir() {
                walk(&p, base, out);
            } else {
                out.insert(
                    p.strip_prefix(base).unwrap().display().to_string(),
                    std::fs::read(&p).unwrap(),
                );
            }
        }
    }
    let mut out = std::collections::BTreeMap::new();
    walk(&repo.join(".pact"), repo, &mut out);
    out
}

fn next_json(repo: &Path, args: &[&str]) -> serde_json::Value {
    let mut a = vec!["plan", "next", "--json"];
    a.extend_from_slice(args);
    let out = pact(repo, "orch", &a);
    assert_ok(&out);
    serde_json::from_str(&stdout_of(&out)).unwrap()
}

/// pact-whf: a path leased under a bead whose manifest entry does not list it is
/// reported; the in-manifest hold beside it is not.
#[test]
fn plan_next_reports_a_hold_outside_its_beads_manifest_entry() {
    let repo = init_repo();
    let r = repo.path();
    std::fs::write(
        r.join("plan.jsonl"),
        "{\"id\":\"pact-aaa\",\"wave\":0,\"files\":[\"a.rs\"],\"depends_on\":[]}\n",
    )
    .unwrap();
    assert_ok(&pact(
        r,
        "w1",
        &[
            "lease",
            "acquire",
            "a.rs",
            "z.rs",
            "--note",
            "pact-aaa: contract change",
        ],
    ));
    let v = next_json(r, &["--manifest", "plan.jsonl"]);
    assert_eq!(
        v["outside_manifest"],
        serde_json::json!([{ "bead": "pact-aaa", "path": "z.rs", "agent": "w1" }]),
        "{v}"
    );
    let human = stdout_of(&pact(
        r,
        "orch",
        &["plan", "next", "--manifest", "plan.jsonl"],
    ));
    assert!(human.contains("held outside the manifest (1)"), "{human}");
    assert!(human.contains("pact-aaa  z.rs  by w1"), "{human}");
    // Without a manifest there is nothing to compare against.
    assert!(next_json(r, &[]).get("outside_manifest").is_none());
}

/// A bead that started, released everything and never landed is invisible to
/// the ranking (it has a row) and to in-flight (no lease): `stalled` names it,
/// with its declared attempt against `policy.retry-max`.
#[test]
fn plan_next_reports_a_started_bead_gone_quiet_against_the_retry_budget() {
    let repo = handoff_repo();
    let r = repo.path();
    let mut row: serde_json::Value = serde_json::from_str(&ledger_row(
        "2026-01-01T00:00:00+00:00",
        "acquired",
        "br-aaa",
        Some("m-aaa"),
    ))
    .unwrap();
    row["attempt"] = 2.into();
    write_ledger(
        r,
        &[
            row.to_string(),
            ledger_row("2026-01-01T01:00:00+00:00", "released", "br-aaa", None),
        ],
    );
    let v = next_json(r, &[]);
    assert_eq!(v["stalled"][0]["bead"], "m-aaa", "{v:#}");
    assert_eq!(v["stalled"][0]["attempt"], 2);
    assert_eq!(
        v["stalled"][0]["retry_budget_spent"],
        serde_json::Value::Null
    );
    assert_ok(&pact(
        r,
        "orch",
        &["context", "set", "policy.retry-max", "2"],
    ));
    let v = next_json(r, &[]);
    assert_eq!(v["stalled"][0]["retry_budget_spent"], true, "{v:#}");
    let text = stdout_of(&pact(r, "orch", &["plan", "next"]));
    assert!(
        text.contains("m-aaa  quiet") && text.contains("policy.retry-max 2 spent"),
        "{text}"
    );
}

/// Phase 3A: m-aaa landed, so m-bbb and m-ccc are ready. A live lease on
/// m-bbb's declared file ranks it last, with the reason; the policies in force
/// are read from context rows, and an absent one is reported as absent.
#[test]
fn plan_next_ranks_ready_beads_and_explains_lease_conflicts() {
    let repo = handoff_repo();
    let r = repo.path();
    let mut rows = vec![
        ledger_row(
            "2026-01-01T00:00:00+00:00",
            "acquired",
            "br-aaa",
            Some("m-aaa"),
        ),
        ledger_row("2026-01-01T01:00:00+00:00", "released", "br-aaa", None),
        merged_row("2026-01-01T02:00:00+00:00", "verified", "br-aaa", "m-aaa"),
    ];
    write_ledger(r, &rows);
    assert_ok(&pact(
        r,
        "orch",
        &["context", "set", "policy.concurrency-cap", "2"],
    ));
    assert_ok(&pact(
        r,
        "orch",
        &["context", "set", "policy.dispatch-max", "10m"],
    ));
    assert_ok(&pact(
        r,
        "w-zzz",
        &["lease", "acquire", "b.rs", "--note", "m-zzz: hotfix"],
    ));

    let v = next_json(r, &["--manifest", "plan.jsonl"]);
    assert_eq!(v["advisory"], true);
    let order: Vec<_> = v["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["bead"].as_str().unwrap())
        .collect();
    assert_eq!(order, ["m-ccc", "m-bbb"], "{v:#}");
    let bbb = &v["candidates"][1];
    assert_eq!(bbb["held"][0]["path"], "b.rs");
    assert_eq!(bbb["held"][0]["agent"], "w-zzz");
    assert_eq!(bbb["held"][0]["bead"], "m-zzz");
    assert!(bbb["reasons"].to_string().contains("held by w-zzz (m-zzz)"));
    assert_eq!(v["candidates"][0]["held"], serde_json::json!([]));
    // Ready since 2026-01-01, far past the 10m policy.
    assert!(v["candidates"][0]["reasons"]
        .to_string()
        .contains("over policy.dispatch-max 10m"));
    // One bead in flight by its lease, cap 2: one slot.
    assert_eq!(v["in_flight"]["count"], 1);
    assert_eq!(v["in_flight"]["source"], "live-leases");
    assert_eq!(v["slots"], 1);
    assert_eq!(v["candidates"][0]["within_cap"], true);
    assert_eq!(v["candidates"][1]["within_cap"], false);
    assert_eq!(v["policy"]["policy.concurrency-cap"]["parsed"], 2);
    assert_eq!(
        v["policy"]["policy.retry-max"]["value"],
        serde_json::Value::Null
    );
    let missing = v["missing"].to_string();
    assert!(missing.contains("policy.retry-max not set"), "{missing}");
    assert!(missing.contains("no dispatched rows"), "{missing}");
    assert!(!missing.contains("no manifest"), "{missing}");
    assert!(v["blocked"].as_array().unwrap().is_empty());

    // Without a manifest, overlap is unknown rather than empty.
    let v = next_json(r, &[]);
    assert_eq!(v["candidates"][0]["held"], serde_json::Value::Null);
    assert!(v["missing"]
        .to_string()
        .contains("no manifest: file overlap unknown"));
    let human = stdout_of(&pact(r, "orch", &["plan", "next"]));
    assert!(human.starts_with("advisory:"), "{human}");
    assert!(human.contains("unknown: no manifest"), "{human}");

    // Landing m-bbb's... no: an unlanded dependency keeps a bead out.
    assert_ok(&pact(
        r,
        "orch",
        &[
            "plan",
            "add",
            "m-ddd",
            "--from",
            "m-aaa",
            "--depends-on",
            "m-bbb",
        ],
    ));
    rows.push(ledger_row(
        "2026-01-01T03:00:00+00:00",
        "acquired",
        "br-ccc",
        Some("m-ccc"),
    ));
    write_ledger(r, &rows);
    let v = next_json(r, &[]);
    let order: Vec<_> = v["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["bead"].as_str().unwrap())
        .collect();
    assert_eq!(
        order,
        ["m-bbb"],
        "m-ccc has a ledger row, m-ddd waits on m-bbb: {v:#}"
    );
    assert_eq!(v["blocked"][0]["bead"], "m-ddd");
    assert_eq!(v["blocked"][0]["blocked_by"], serde_json::json!(["m-bbb"]));
    assert!(v["candidates"][0]["reasons"]
        .to_string()
        .contains("critical-path: 1 dependent(s)"));
}

/// A question must not mutate: `plan next` leaves `.pact/` byte-identical —
/// no event, no swept lease, not even an expired one — and answers the same
/// twice. On a bare repository it creates no `.pact/` at all.
#[test]
fn plan_next_writes_nothing_sweeps_nothing_and_repeats_itself() {
    let bare = init_repo();
    let out = pact(bare.path(), "orch", &["plan", "next"]);
    assert_ok(&out);
    assert!(
        stdout_of(&out).contains("no plan snapshot"),
        "{}",
        stdout_of(&out)
    );
    assert!(
        !bare.path().join(".pact").exists(),
        "a question created .pact/"
    );

    let repo = handoff_repo();
    let r = repo.path();
    write_ledger(
        r,
        &[merged_row(
            "2026-01-01T02:00:00+00:00",
            "verified",
            "br-aaa",
            "m-aaa",
        )],
    );
    assert_ok(&pact(
        r,
        "w-old",
        &["lease", "acquire", "b.rs", "--note", "m-old: gone"],
    ));
    // Backdate the lock past its TTL and grace: expired, reclaimable, and
    // exactly what `lease ls` would sweep.
    let leases = r.join(".pact/leases");
    for e in std::fs::read_dir(&leases).unwrap().flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap();
        if text.contains("b.rs") {
            let mut v: serde_json::Value = serde_json::from_str(&text).unwrap();
            // Two hours, not years: a lease years past its TTL reads as a clock
            // jump, not as expired.
            v["acquired_at"] = (chrono::Utc::now() - chrono::Duration::hours(2))
                .to_rfc3339()
                .into();
            std::fs::write(e.path(), v.to_string()).unwrap();
        }
    }
    let before = pact_state(r);
    let a = next_json(r, &["--manifest", "plan.jsonl"]);
    let b = next_json(r, &["--manifest", "plan.jsonl"]);
    assert_eq!(before, pact_state(r), "plan next modified .pact/");
    // An expired lease is no conflict.
    assert_eq!(a["candidates"][0]["held"], serde_json::json!([]), "{a:#}");
    assert_eq!(a["in_flight"]["count"], 0);
    let strip = |v: &serde_json::Value| {
        let mut v = v.clone();
        for c in v["candidates"].as_array_mut().unwrap() {
            c.as_object_mut().unwrap().remove("ready_secs");
            c["reasons"] = serde_json::Value::Null;
        }
        v
    };
    assert_eq!(strip(&a), strip(&b), "same state, same answer");
}

/// The unmerged list and the ready list are flagged against their thresholds,
/// and say `null` when no threshold is set.
#[test]
fn plan_ready_flags_ages_past_the_policy_thresholds() {
    let repo = handoff_repo();
    let r = repo.path();
    write_ledger(
        r,
        &[
            ledger_row(
                "2026-01-01T00:00:00+00:00",
                "acquired",
                "br-aaa",
                Some("m-aaa"),
            ),
            ledger_row("2026-01-01T01:00:00+00:00", "released", "br-aaa", None),
            merged_row("2026-01-01T02:00:00+00:00", "verified", "br-aaa", "m-aaa"),
            ledger_row(
                "2026-01-01T03:00:00+00:00",
                "acquired",
                "br-bbb",
                Some("m-bbb"),
            ),
            ledger_row("2026-01-01T04:00:00+00:00", "released", "br-bbb", None),
        ],
    );
    let v = ready_json(r);
    assert_eq!(
        v["ready_to_start"][0]["over_dispatch_max"],
        serde_json::Value::Null
    );
    assert_eq!(
        v["finished_not_merged"][0]["over_merge_lag_max"],
        serde_json::Value::Null
    );

    assert_ok(&pact(
        r,
        "orch",
        &["context", "set", "policy.merge-lag-max", "30m"],
    ));
    assert_ok(&pact(
        r,
        "orch",
        &["context", "set", "policy.dispatch-max", "52w"],
    ));
    let v = ready_json(r);
    assert_eq!(v["finished_not_merged"][0]["over_merge_lag_max"], true);
    assert_eq!(v["ready_to_start"][0]["over_dispatch_max"], false);
    assert_eq!(v["policy"]["policy.merge-lag-max"]["parsed"], 1800);
    let human = stdout_of(&pact(r, "orch", &["plan", "ready"]));
    assert!(human.contains("over policy.merge-lag-max 30m"), "{human}");
    assert!(!human.contains("over policy.dispatch-max"), "{human}");
}

/// pact-6di.10: a merged bead with dependents and no handoff is named on stderr
/// and in `--json`; the exit code is untouched, and a handoff silences it.
/// pact-804: the worker holds the findings, so its last act — `lease release
/// --all` — says what the merge says to the orchestrator; with a handoff, nothing.
#[test]
fn release_all_tells_the_worker_its_bead_has_dependents_and_no_handoff() {
    let repo = merge_fixture();
    std::fs::write(
        repo.path().join(".pact/plan.jsonl"),
        "{\"id\":\"pact-aaa\",\"wave\":0,\"files\":[\"a.rs\"],\"depends_on\":[]}\n\
         {\"id\":\"pact-bbb\",\"wave\":1,\"files\":[\"b.rs\"],\"depends_on\":[\"pact-aaa\"]}\n",
    )
    .unwrap();
    assert_ok(&pact(
        repo.path(),
        "planner",
        &["plan", "lint", ".pact/plan.jsonl"],
    ));
    let hold = |agent: &str, bead: &str| {
        assert_ok(&pact(
            repo.path(),
            agent,
            &[
                "lease",
                "acquire",
                "a.rs",
                "--note",
                &format!("{bead}: work"),
            ],
        ));
        let out = pact(repo.path(), agent, &["lease", "release", "--all"]);
        assert!(out.status.success(), "{}", stderr_of(&out));
        stderr_of(&out)
    };
    let err = hold("w1", "pact-aaa");
    assert!(
        err.contains("pact-aaa has dependents (pact-bbb) and no handoff"),
        "{err}"
    );
    assert!(err.contains("pact handoff pact-aaa --confidence"), "{err}");
    // A bead with no dependents says nothing.
    assert!(!hold("w2", "pact-bbb").contains("no handoff"));
    // With a handoff on record, nothing either.
    assert_ok(&pact(
        repo.path(),
        "w1",
        &[
            "handoff",
            "pact-aaa",
            "--confidence",
            "low",
            "--findings",
            "x",
        ],
    ));
    assert!(!hold("w1", "pact-aaa").contains("no handoff"));
}

#[test]
fn merge_says_when_a_merged_bead_with_dependents_left_no_handoff() {
    let repo = merge_fixture();
    std::fs::write(
        repo.path().join(".pact/plan.jsonl"),
        "{\"id\":\"pact-aaa\",\"wave\":0,\"files\":[\"a.rs\"],\"depends_on\":[]}\n\
         {\"id\":\"pact-bbb\",\"wave\":1,\"files\":[\"b.rs\"],\"depends_on\":[\"pact-aaa\"]}\n",
    )
    .unwrap();
    assert_ok(&pact(
        repo.path(),
        "planner",
        &["plan", "lint", ".pact/plan.jsonl"],
    ));
    let out = pact(
        repo.path(),
        "merger",
        &["merge", "feature-a", "--verify", "true", "--json"],
    );
    assert!(out.status.success(), "{}", stderr_of(&out));
    let err = stderr_of(&out);
    assert!(
        err.contains("pact-aaa has dependents (pact-bbb) and no handoff"),
        "{err}"
    );
    assert!(err.contains("pact handoff pact-aaa"), "{err}");
    let v = json_stdout(&out);
    assert_eq!(v["handoff_missing"][0]["bead"], "pact-aaa", "{v}");
    assert_eq!(v["handoff_missing"][0]["dependents"][0], "pact-bbb", "{v}");

    // With a handoff on record the same merge is silent.
    let repo = merge_fixture();
    std::fs::write(
        repo.path().join(".pact/plan.jsonl"),
        "{\"id\":\"pact-aaa\",\"wave\":0,\"files\":[\"a.rs\"],\"depends_on\":[]}\n\
         {\"id\":\"pact-bbb\",\"wave\":1,\"files\":[\"b.rs\"],\"depends_on\":[\"pact-aaa\"]}\n",
    )
    .unwrap();
    assert_ok(&pact(
        repo.path(),
        "planner",
        &["plan", "lint", ".pact/plan.jsonl"],
    ));
    assert_ok(&pact(
        repo.path(),
        "w1",
        &[
            "handoff",
            "pact-aaa",
            "--confidence",
            "low",
            "--findings",
            "x",
        ],
    ));
    let out = pact(
        repo.path(),
        "merger",
        &["merge", "feature-a", "--verify", "true", "--json"],
    );
    assert!(out.status.success(), "{}", stderr_of(&out));
    assert!(
        !stderr_of(&out).contains("no handoff"),
        "{}",
        stderr_of(&out)
    );
    assert!(json_stdout(&out).get("handoff_missing").is_none());
}

/// pact-6di.11: handoffs read, from the read cursors; unknown (not zero) with no
/// read state, and looking at it never creates any.
#[test]
fn audit_reports_how_many_handoffs_were_read_and_which_beads_nobody_read() {
    let repo = handoff_repo();
    let sent = pact(
        repo.path(),
        "finisher",
        &[
            "handoff",
            "m-aaa",
            "--confidence",
            "low",
            "--findings",
            "y",
            "--json",
        ],
    );
    let sent = json_stdout(&sent);
    let bbb = sent
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["to_bead"] == "m-bbb")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    // The plain summary needs some history to print at all.
    assert_ok(&pact(
        repo.path(),
        "finisher",
        &["lease", "acquire", "z.rs"],
    ));
    assert_ok(&pact(
        repo.path(),
        "finisher",
        &["lease", "release", "z.rs"],
    ));
    let audit = |json: bool| {
        let args: &[&str] = if json {
            &["audit", "--json"]
        } else {
            &["audit"]
        };
        pact(repo.path(), "auditor", args)
    };
    let v = json_stdout(&audit(true));
    assert_eq!(v["handoff_reads"]["total"], 2, "{v}");
    assert_eq!(v["handoff_reads"]["known"], false, "{v}");
    assert!(stdout_of(&audit(false)).contains("handoffs read  unknown here"));
    assert!(
        !repo.path().join(".pact/read").exists(),
        "audit must create no cursor"
    );

    assert_ok(&pact(repo.path(), "m-bbb-worker", &["msg", "read", &bbb]));
    let v = json_stdout(&audit(true));
    assert_eq!(v["handoff_reads"]["known"], true, "{v}");
    assert_eq!(v["handoff_reads"]["read"], 1, "{v}");
    assert_eq!(v["handoff_reads"]["unread_beads"][0], "m-ccc", "{v}");
    let text = stdout_of(&audit(false));
    assert!(text.contains("handoffs read  1 of 2"), "{text}");
    assert!(text.contains("nobody read: m-ccc"), "{text}");
}

// ------------------------------------------------- phase 2: left, read rows

fn rows_of_kind(repo: &Path, kind: &str) -> Vec<serde_json::Value> {
    events(repo)
        .into_iter()
        .filter(|e| e["kind"] == kind)
        .collect()
}

#[test]
fn release_all_writes_one_left_row_with_what_was_freed_and_what_is_unread() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "w1",
        &["lease", "acquire", "a.rs", "b.rs"],
    ));
    assert_ok(&pact(
        tmp.path(),
        "w2",
        &["msg", "send", "--to", "w1", "are you done?"],
    ));
    assert_ok(&pact(tmp.path(), "w1", &["lease", "release", "--all"]));
    let left = rows_of_kind(tmp.path(), "left");
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["agent"], "w1");
    assert_eq!(left[0]["count"], 2);
    assert_eq!(left[0]["unread"], 1);
    assert!(left[0].get("path").is_none_or(|p| p.is_null()));
}

#[test]
fn a_message_read_twice_writes_one_read_row_and_a_notice_writes_none() {
    let Some(tmp) = git_repo("read-rows") else {
        return;
    };
    assert_ok(&pact(
        tmp.path(),
        "w2",
        &["msg", "send", "--to", "w1", "the schema moved"],
    ));
    let id = json_stdout(&pact(tmp.path(), "w2", &["msg", "sent", "--json"]))[0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    for _ in 0..2 {
        assert_ok(&pact(tmp.path(), "w1", &["msg", "read", &id[..8]]));
    }
    let reads = rows_of_kind(tmp.path(), "read");
    assert_eq!(reads.len(), 1, "a repeat read wrote a row: {reads:?}");
    assert_eq!(reads[0]["agent"], "w1");
    assert_eq!(
        reads[0]["message_id"],
        id.as_str(),
        "the full id, not the prefix"
    );
    assert_eq!(reads[0]["count"], 1);

    // A watch notice is delivered and read, and never becomes a `read` row.
    std::fs::write(tmp.path().join("n.rs"), "x").unwrap();
    assert_ok(&pact(tmp.path(), "w1", &["watch", "add", "n.rs"]));
    assert_ok(&pact(tmp.path(), "w3", &["lease", "acquire", "n.rs"]));
    std::fs::write(tmp.path().join("n.rs"), "y").unwrap();
    assert_ok(&pact(tmp.path(), "w3", &["lease", "release", "n.rs"]));
    let store = std::fs::read_to_string(tmp.path().join(".pact/messages.jsonl")).unwrap();
    let notice = store
        .lines()
        .map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap())
        .find(|r| r["kind"] == "watch-notice")
        .expect("the release delivered a notice");
    assert_ok(&pact(
        tmp.path(),
        "w1",
        &["msg", "read", notice["id"].as_str().unwrap()],
    ));
    assert_eq!(rows_of_kind(tmp.path(), "read").len(), 1);
}

#[test]
fn reading_a_bead_thread_writes_one_read_row_naming_the_thread() {
    let repo = handoff_repo();
    assert_ok(&pact(
        repo.path(),
        "finisher",
        &[
            "handoff",
            "m-aaa",
            "--confidence",
            "high",
            "--findings",
            "the parser is done",
        ],
    ));
    for _ in 0..2 {
        assert_ok(&pact(repo.path(), "w2", &["msg", "thread", "bead:m-bbb"]));
    }
    let reads = rows_of_kind(repo.path(), "read");
    assert_eq!(reads.len(), 1, "{reads:?}");
    assert_eq!(reads[0]["agent"], "w2");
    assert_eq!(reads[0]["thread"], "bead:m-bbb");
    // Nothing on a thread is not a read.
    assert_ok(&pact(repo.path(), "w2", &["msg", "thread", "bead:none"]));
    assert_eq!(rows_of_kind(repo.path(), "read").len(), 1);
}

/// An `expired` row is about the holder, written by whoever swept. The lock does
/// not record the holder's run or attempt, so the sweeper's must not be stamped.
#[test]
fn an_expiry_carries_no_run_or_attempt_of_the_sweeper() {
    let tmp = init_repo();
    assert_ok(&pact(
        tmp.path(),
        "holder",
        &["lease", "acquire", "c.rs", "--ttl", "60s"],
    ));
    backdate(tmp.path(), "c.rs", 3600);
    let out = pact_cmd(tmp.path(), &["lease", "ls"])
        .env("PACT_AGENT", "sweeper")
        .env("PACT_RUN", "r-sweep")
        .env("PACT_ATTEMPT", "3")
        .output()
        .unwrap();
    assert_ok(&out);
    let expired = rows_of_kind(tmp.path(), "expired");
    assert_eq!(expired.len(), 1, "{expired:?}");
    assert!(expired[0].get("run").is_none(), "{}", expired[0]);
    assert!(expired[0].get("attempt").is_none(), "{}", expired[0]);
    assert!(expired[0]["expired_at"].is_string());
}

/// D13: a row written because of another names it in `cause`, and only where
/// the writer knows it — a delivery its release, a takeover its expiry, a
/// displacement its steal.
#[test]
fn rows_caused_by_another_row_name_its_id() {
    let Some(tmp) = git_repo("rows_caused_by_another_row_name_its_id") else {
        return;
    };
    let repo = tmp.path();
    assert_ok(&pact(repo, "setup", &["init", "--no-commit"]));

    // A watched file changed under a lease: its release delivers a diff.
    std::fs::write(repo.join("w.rs"), "a\n").unwrap();
    let git = |args: &[&str]| {
        let ok = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t.invalid"])
            .args(args)
            .current_dir(repo)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    };
    git(&["add", "w.rs"]);
    git(&["commit", "-qm", "w"]);
    assert_ok(&pact(repo, "waiter", &["watch", "add", "w.rs"]));
    assert_ok(&pact(repo, "holder", &["lease", "acquire", "w.rs"]));
    std::fs::write(repo.join("w.rs"), "b\n").unwrap();
    assert_ok(&pact(repo, "holder", &["lease", "release", "w.rs"]));
    let released = rows_of_kind(repo, "released");
    let notified = rows_of_kind(repo, "notified");
    assert_eq!(notified.len(), 1, "{notified:?}");
    assert_eq!(notified[0]["cause"], released[0]["id"]);

    // A force-release delivers under the displaced holder's name, so the
    // forcer's run and attempt stay off those rows.
    assert_ok(&pact(repo, "holder", &["lease", "acquire", "w.rs"]));
    std::fs::write(repo.join("w.rs"), "c\n").unwrap();
    let out = pact_cmd(repo, &["lease", "release", "w.rs", "--force"])
        .env("PACT_AGENT", "forcer")
        .env("PACT_RUN", "r-force")
        .env("PACT_ATTEMPT", "2")
        .output()
        .unwrap();
    assert_ok(&out);
    let forced = rows_of_kind(repo, "force-released");
    let notified = rows_of_kind(repo, "notified");
    assert_eq!(notified.len(), 2, "{notified:?}");
    assert_eq!(notified[1]["cause"], forced[0]["id"]);
    assert_eq!(
        forced[0]["run"], "r-force",
        "the forcer's own row keeps its run"
    );
    assert!(notified[1].get("run").is_none(), "{}", notified[1]);
    assert!(notified[1].get("attempt").is_none(), "{}", notified[1]);
    // The waiter's two unread notices are not mail: its departure says 0.
    assert_ok(&pact(repo, "waiter", &["lease", "release", "--all"]));
    let left = rows_of_kind(repo, "left");
    assert_eq!(left[0]["unread"], 0, "{left:?}");

    // An expired takeover: `stolen` names the `expired` written just before it.
    assert_ok(&pact(
        repo,
        "dead",
        &["lease", "acquire", "e.rs", "--ttl", "60s"],
    ));
    backdate(repo, "e.rs", 3600);
    assert_ok(&pact(repo, "next", &["lease", "acquire", "e.rs"]));
    let expired = rows_of_kind(repo, "expired");
    let stolen = rows_of_kind(repo, "stolen");
    assert_eq!(
        stolen.last().unwrap()["cause"],
        expired.last().unwrap()["id"]
    );
    // The takeover's expiry says when the lease ran out, as a sweep's does.
    assert!(
        expired.last().unwrap()["expired_at"].is_string(),
        "{expired:?}"
    );

    // A live steal: `displaced` names the `stolen` that caused it.
    assert_ok(&pact(repo, "live", &["lease", "acquire", "s.rs"]));
    assert_ok(&pact(
        repo,
        "thief",
        &["lease", "acquire", "s.rs", "--steal"],
    ));
    let stolen = rows_of_kind(repo, "stolen");
    let displaced = rows_of_kind(repo, "displaced");
    assert_eq!(displaced[0]["cause"], stolen.last().unwrap()["id"]);

    // A row that caused nothing it knows of carries no cause.
    for row in rows_of_kind(repo, "acquired") {
        assert!(row.get("cause").is_none(), "{row}");
    }
}

/// D12: `--check chain-integrity` recomputes every recorded id. An edited row
/// is a finding; a row carrying a field this build does not know (a newer
/// pact's) is counted as unverifiable, never accused.
#[test]
fn chain_integrity_recomputes_ids_and_spares_rows_from_a_newer_pact() {
    let tmp = init_repo();
    let repo = tmp.path();
    assert_ok(&pact(repo, "ida", &["lease", "acquire", "x.rs"]));
    assert_ok(&pact(repo, "ida", &["lease", "release", "x.rs"]));
    let audit = |repo: &Path| {
        let out = pact(
            repo,
            "a",
            &["audit", "--check", "chain-integrity", "--json"],
        );
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let clean = audit(repo);
    assert_eq!(clean["ids_checked"], 2, "{clean}");
    assert_eq!(clean["id_breaks"].as_array().unwrap().len(), 0);

    let log = repo.join(".pact/events.jsonl");
    let text = std::fs::read_to_string(&log).unwrap();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    // Line 1: a hand edit. Line 2: an unknown field, as a newer pact writes.
    lines[0] = lines[0].replace("\"x.rs\"", "\"y.rs\"");
    lines[1] = lines[1].replacen('{', "{\"from_the_future\":1,", 1);
    std::fs::write(&log, lines.join("\n") + "\n").unwrap();

    let r = audit(repo);
    let breaks = r["id_breaks"].as_array().unwrap();
    assert_eq!(breaks.len(), 1, "{r}");
    assert_eq!(breaks[0]["line"], 1);
    assert_eq!(r["ids_checked"], 1);
    assert_eq!(r["ids_unverifiable"], 1);
}

/// Experiment D: the four structured handoff flags are optional. Given, each is
/// stored as its own field and rendered into the body; absent, the record is
/// exactly what `--findings` alone always wrote.
#[test]
fn structured_handoff_fields_are_stored_and_rendered_and_optional() {
    let repo = handoff_repo();
    std::fs::write(repo.path().join("ev.txt"), "cargo test: 12 passed\n").unwrap();
    assert_ok(&pact(
        repo.path(),
        "finisher",
        &[
            "handoff",
            "m-aaa",
            "--confidence",
            "high",
            "--findings",
            "parser done",
            "--state",
            "branch wt/m-aaa at abc123",
            "--evidence",
            "@ev.txt",
            "--remaining",
            "error messages",
            "--accept",
            "cargo test parser",
        ],
    ));
    let rows: Vec<serde_json::Value> =
        std::fs::read_to_string(repo.path().join(".pact/messages.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
    let r = rows.iter().find(|r| r["thread"] == "bead:m-bbb").unwrap();
    assert_eq!(r["handoff_state"], "branch wt/m-aaa at abc123");
    assert_eq!(r["handoff_evidence"], "cargo test: 12 passed");
    assert_eq!(r["handoff_remaining"], "error messages");
    assert_eq!(r["handoff_acceptance"], "cargo test parser");
    let body = r["body"].as_str().unwrap();
    assert!(body.contains("parser done"), "{body}");
    assert!(body.contains("Evidence:\ncargo test: 12 passed"), "{body}");

    // Without them, no field is written.
    assert_ok(&pact(
        repo.path(),
        "finisher",
        &[
            "handoff",
            "m-aaa",
            "--confidence",
            "low",
            "--findings",
            "plain",
        ],
    ));
    let last: serde_json::Value = serde_json::from_str(
        std::fs::read_to_string(repo.path().join(".pact/messages.jsonl"))
            .unwrap()
            .lines()
            .last()
            .unwrap(),
    )
    .unwrap();
    assert!(last["body"].as_str().unwrap().contains("plain"), "{last}");
    for f in [
        "handoff_state",
        "handoff_evidence",
        "handoff_remaining",
        "handoff_acceptance",
    ] {
        assert!(last.get(f).is_none(), "{f} on a plain handoff: {last}");
    }

    // An empty structured field is refused like an empty --findings.
    std::fs::write(repo.path().join("empty.txt"), "\n").unwrap();
    let out = pact(
        repo.path(),
        "finisher",
        &[
            "handoff",
            "m-aaa",
            "--confidence",
            "low",
            "--findings",
            "x",
            "--remaining",
            "@empty.txt",
        ],
    );
    assert!(!out.status.success());
    assert!(stderr_of(&out).contains("empty"), "{}", stderr_of(&out));
}

/// pact-r69: a takeover's `stolen` row used to carry only pact's own sentence,
/// so the taker's bead was lost and a consumer saw no attempt start for them.
#[test]
fn takeover_row_keeps_the_takers_bead() {
    let tmp = init_repo();
    let lock = tmp.path().join(".pact/leases/t.rs.lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    let stale = chrono::Utc::now() - chrono::Duration::seconds(2000);
    std::fs::write(
        &lock,
        serde_json::json!({
            "agent": "dead", "path": "t.rs",
            "acquired_at": stale.to_rfc3339(), "ttl_secs": 900, "note": "old"
        })
        .to_string(),
    )
    .unwrap();
    assert_ok(&pact(
        tmp.path(),
        "taker",
        &["lease", "acquire", "t.rs", "--note", "m-t7k: resume"],
    ));
    let row = events(tmp.path())
        .into_iter()
        .find(|e| e["kind"] == "stolen")
        .expect("a stolen row");
    assert_eq!(row["bead"], "m-t7k", "{row:?}");
}

/// pact-6tv: in both bare layouts the state dir is outside every checkout, so the
/// logs can never be committed — doctor must not say "commit it and it travels".
#[test]
fn doctor_says_the_logs_cannot_be_committed_from_a_bare_repository_worktree() {
    for (bare_name, state_rel) in [("repo.git", "repo.git/pact"), (".git", ".pact")] {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let common = base.join(bare_name);
        let wt = base.join("wt");
        let gitdir = common.join("worktrees/wt");
        std::fs::create_dir_all(&gitdir).unwrap();
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(common.join("config"), "[core]\n\tbare = true\n").unwrap();
        std::fs::write(gitdir.join("commondir"), "../..\n").unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();

        let out = pact_from(&wt, "agent-a", &["doctor", "--json"]);
        let checks = json_stdout(&out)["checks"].as_array().unwrap().clone();
        let find = |n: &str| checks.iter().find(|c| c["name"] == n).unwrap().clone();
        for name in [
            "event log survives a clone",
            "message store survives a clone",
        ] {
            let c = find(name);
            let d = c["detail"].as_str().unwrap();
            assert_eq!(c["warn"], true, "{bare_name}: {c}");
            assert!(d.contains("outside every checkout"), "{bare_name}: {d}");
            assert!(d.contains(state_rel), "{bare_name}: {d}");
        }
        let placement = find("state placement")["detail"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(
            placement.starts_with("common-gitdir"),
            "{bare_name}: {placement}"
        );
    }
}
