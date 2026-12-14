// Scratch measurements for the gitoxide study. Each closure models ONE pact
// CLI invocation: it opens the repository itself, as a fresh process would.
use std::path::Path;
use std::process::Command;
use std::time::Instant;

fn med(name: &str, n: usize, mut f: impl FnMut()) {
    f(); // warm the page cache, not counted
    let mut v: Vec<u128> = (0..n).map(|_| { let t = Instant::now(); f(); t.elapsed().as_nanos() }).collect();
    v.sort();
    println!("{name}\t{}\t{}\t{}", v[n / 2] / 1000, v[0] / 1000, v[n * 9 / 10] / 1000);
}

fn cli(repo: &Path, args: &[&str]) -> Vec<u8> {
    Command::new("git").arg("-C").arg(repo).args(args).output().unwrap().stdout
}

// The no-dependency alternative: HEAD -> loose ref -> packed-refs, 7 chars.
fn std_head(repo: &Path) -> Option<String> {
    let git = repo.join(".git");
    let head = std::fs::read_to_string(git.join("HEAD")).ok()?;
    let full = match head.trim().strip_prefix("ref: ") {
        None => head.trim().to_string(),
        Some(r) => match std::fs::read_to_string(git.join(r)) {
            Ok(s) => s.trim().to_string(),
            Err(_) => std::fs::read_to_string(git.join("packed-refs")).ok()?
                .lines().find_map(|l| l.strip_suffix(r).map(|h| h.trim().to_string()))?,
        },
    };
    Some(full[..7].to_string())
}

fn main() {
    let repo = std::env::args().nth(1).unwrap();
    let repo = Path::new(&repo);
    let file = "src/merge.rs";
    let bytes = std::fs::read(repo.join(file)).unwrap();
    println!("name\tmedian_us\tmin_us\tp90_us");

    // 1. HEAD
    let a = String::from_utf8(cli(repo, &["rev-parse", "--short", "HEAD"])).unwrap();
    let b = gix::open(repo).unwrap().head_id().unwrap().shorten().unwrap().to_string();
    assert_eq!(a.trim(), b, "short HEAD differs");
    assert_eq!(a.trim(), std_head(repo).unwrap(), "std HEAD differs");
    med("head/cli", 200, || { cli(repo, &["rev-parse", "--short", "HEAD"]); });
    med("head/gix_open+head_id+shorten", 200, || { gix::open(repo).unwrap().head_id().unwrap().shorten().unwrap(); });
    med("head/gix_open+head_id", 200, || { gix::open(repo).unwrap().head_id().unwrap(); });
    med("head/gix_open_only", 200, || { gix::open(repo).unwrap(); });
    med("head/gix_open_isolated", 200, || { gix::open_opts(repo, gix::open::Options::isolated()).unwrap(); });
    med("head/std_fs", 200, || { std_head(repo).unwrap(); });

    // 2. hash-object -w (a 30-60 kB source file; content varied so a write really happens)
    let a = String::from_utf8(cli(repo, &["hash-object", "-w", "--", file])).unwrap();
    let b = gix::open(repo).unwrap().write_blob(&bytes).unwrap().to_string();
    assert_eq!(a.trim(), b, "blob id differs");
    let mut i = 0u64;
    let tmp = repo.join("bench-tmp.rs");
    med("hash/cli_new_object", 200, || { i += 1; let mut c = bytes.clone(); c.extend(i.to_string().bytes()); std::fs::write(&tmp, c).unwrap(); cli(repo, &["hash-object", "-w", "--", "bench-tmp.rs"]); });
    med("hash/gix_new_object", 200, || { i += 1; let mut c = bytes.clone(); c.extend(i.to_string().bytes()); std::fs::write(&tmp, &c).unwrap(); gix::open(repo).unwrap().write_blob(&c).unwrap(); });
    med("hash/cli_existing_object", 200, || { cli(repo, &["hash-object", "-w", "--", file]); });
    med("hash/gix_existing_object", 200, || { gix::open(repo).unwrap().write_blob(&bytes).unwrap(); });
    std::fs::remove_file(&tmp).ok();

    // 3. the whole acquire's git work in one process: HEAD + one blob
    med("acquire_git_work/cli(2 spawns)", 200, || { cli(repo, &["rev-parse", "--short", "HEAD"]); cli(repo, &["hash-object", "-w", "--", file]); });
    med("acquire_git_work/gix(1 open)", 200, || { let r = gix::open(repo).unwrap(); r.head_id().unwrap().shorten().unwrap(); r.write_blob(&bytes).unwrap(); });

    // 4. history: every commit with its changed paths (pact's commits_since, no date bound)
    let n_cli = String::from_utf8_lossy(&cli(repo, &["log", "--name-only", "--format=%x1e%H"])).matches('\u{1e}').count();
    let walk = || {
        let r = gix::open(repo).unwrap();
        let mut commits = 0usize; let mut paths = 0usize;
        for info in r.rev_walk([r.head_id().unwrap().detach()]).all().unwrap() {
            let c = info.unwrap().object().unwrap();
            commits += 1;
            let tree = c.tree().unwrap();
            let parent = c.parent_ids().next().map(|p| p.object().unwrap().into_commit().tree().unwrap());
            let parent = parent.unwrap_or_else(|| r.empty_tree());
            paths += r.diff_tree_to_tree(Some(&parent), Some(&tree), None).unwrap().len();
        }
        (commits, paths)
    };
    let (n_gix, p_gix) = walk();
    println!("# commits cli={n_cli} gix={n_gix} gix_changed_paths={p_gix}");
    med("log_name_only/cli", 20, || { cli(repo, &["log", "--name-only", "--format=%x1e%H"]); });
    med("log_name_only/gix", 20, || { walk(); });

    let walk_cached = || {
        let mut r = gix::open(repo).unwrap();
        r.object_cache_size_if_unset(64 * 1024 * 1024);
        let mut paths = 0usize;
        for info in r.rev_walk([r.head_id().unwrap().detach()]).all().unwrap() {
            let c = info.unwrap().object().unwrap();
            let tree = c.tree().unwrap();
            let parent = c.parent_ids().next().map(|p| p.object().unwrap().into_commit().tree().unwrap());
            let parent = parent.unwrap_or_else(|| r.empty_tree());
            paths += r.diff_tree_to_tree(Some(&parent), Some(&tree), None).unwrap().len();
        }
        paths
    };
    med("log_name_only/gix_object_cache", 20, || { walk_cached(); });
    med("log_ids_only/cli", 20, || { cli(repo, &["rev-list", "HEAD"]); });
    med("log_ids_only/gix", 20, || { let r = gix::open(repo).unwrap(); r.rev_walk([r.head_id().unwrap().detach()]).all().unwrap().count(); });

    // 4b. would these two commits merge cleanly? (no worktree, no index touched)
    let m = String::from_utf8(cli(repo, &["rev-list", "--merges", "-1", "HEAD"])).unwrap();
    let ps = String::from_utf8(cli(repo, &["rev-parse", &format!("{}^1", m.trim()), &format!("{}^2", m.trim())])).unwrap();
    let ps: Vec<&str> = ps.lines().collect();
    let (o, t) = (gix::ObjectId::from_hex(ps[0].as_bytes()).unwrap(), gix::ObjectId::from_hex(ps[1].as_bytes()).unwrap());
    let merge = || {
        let r = gix::open(repo).unwrap();
        let opts: gix::merge::commit::Options = r.tree_merge_options().unwrap().into();
        let out = r.merge_commits(o, t, gix::merge::blob::builtin_driver::text::Labels { ancestor: None, current: Some("a".into()), other: Some("b".into()) }, opts).unwrap();
        out.tree_merge.has_unresolved_conflicts(gix::merge::tree::TreatAsUnresolved::git())
    };
    let cli_conflict = !Command::new("git").arg("-C").arg(repo).args(["merge-tree", "--write-tree", ps[0], ps[1]]).output().unwrap().status.success();
    println!("# merge of {} and {}: cli_conflict={} gix_conflict={}", &ps[0][..7], &ps[1][..7], cli_conflict, merge());
    med("merge_dry_run/cli_merge-tree", 50, || { cli(repo, &["merge-tree", "--write-tree", ps[0], ps[1]]); });
    med("merge_dry_run/gix_merge_commits", 50, || { merge(); });

    // 5. status
    med("status/cli", 50, || { cli(repo, &["status", "--porcelain", "--untracked-files=no"]); });
    med("status/gix_is_dirty", 50, || { gix::open(repo).unwrap().is_dirty().unwrap(); });
}
