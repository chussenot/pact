"""Offline prototype for the gitoxide study: what does plain git say about the
worker branches of a finished pact-bench run? Read-only: merge-tree writes
objects only into the run's own throwaway clone. Usage: overlap.py <run-dir>..."""
import json, os, re, subprocess, sys, time, itertools

def git(repo, *a, ok=(0,)):
    p = subprocess.run(["git", "-C", repo, *a], capture_output=True, text=True)
    return p.returncode, p.stdout

def hunks(repo, base, tip):
    """{file: [(start, end)]} on the base side, from a zero-context diff."""
    out, cur, res = git(repo, "diff", "-U0", "--no-color", base, tip)[1], None, {}
    for l in out.splitlines():
        if l.startswith("--- "): cur = l[6:] if l != "--- /dev/null" else None
        elif l.startswith("+++ ") and cur is None: cur = l[6:]
        m = re.match(r"@@ -(\d+)(?:,(\d+))? ", l)
        if m and cur:
            s, n = int(m[1]), int(m[2] or 1)
            res.setdefault(cur, []).append((s, s + max(n, 1) - 1) if n else (s, s))  # n=0: pure insertion after line s
    return res

tot = dict(runs=0, branches=0, pairs=0, contained=0, file_overlap=0, hunk_overlap=0, conflict=0, out_of_scope=0, scoped=0, same_patch=0, secs=0.0)
for run in sys.argv[1:]:
    repo = os.path.join(run, "repo")
    if not os.path.isdir(os.path.join(repo, ".git")): continue
    t0 = time.time()
    tasks = {t["id"]: t for t in json.load(open(os.path.join(run, "tasks.json")))["tasks"]}
    br = [b.strip("+* ") for b in git(repo, "branch", "--list", "cc/*")[1].split("\n") if b.strip()]
    root = git(repo, "rev-list", "--max-parents=0", "HEAD")[1].split()[0]
    info = {}
    mainline = git(repo, "rev-list", "--first-parent", "HEAD")[1].split()
    for b in br:
        bead = b.split("/")[1].rsplit("-", 1)[0]
        # fork point: the newest mainline (first-parent) commit the branch contains
        start = next(c for c in mainline if git(repo, "merge-base", "--is-ancestor", c, b)[0] == 0)
        files = set(git(repo, "diff", "--name-only", start, b)[1].split())
        pid = git(repo, "diff", start, b)[1]
        pid = subprocess.run(["git", "patch-id", "--stable"], input=pid, capture_output=True, text=True).stdout.split()[:1]
        info[b] = dict(bead=bead, start=start, files=files, hunks=hunks(repo, start, b), pid=pid)
        decl = set(tasks.get(bead, {}).get("files") or [])
        if decl:
            tot["scoped"] += 1
            tot["out_of_scope"] += bool(files - decl)
    for a, b in itertools.combinations(br, 2):
        A, B = info[a], info[b]
        tot["pairs"] += 1
        if A["pid"] and A["pid"] == B["pid"]: tot["same_patch"] += 1
        common = A["files"] & B["files"]
        if not common: continue
        tot["file_overlap"] += 1
        if any(s1 <= e2 and s2 <= e1 for f in common for s1, e1 in A["hunks"].get(f, []) for s2, e2 in B["hunks"].get(f, [])):
            tot["hunk_overlap"] += 1
        # would the two pieces of work merge, taken from a common start? only meaningful when they forked from the same commit
        if A["start"] == B["start"]:
            rc, _ = git(repo, "merge-tree", "--write-tree", "--merge-base", A["start"], a, b)
            tot["conflict"] += rc == 1
        else:
            tot["contained"] += 1
    tot["runs"] += 1; tot["branches"] += len(br); tot["secs"] += time.time() - t0
print(json.dumps(tot, indent=1))
