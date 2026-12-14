#!/usr/bin/env python3
"""measure.py <run-dir>: the pilot's measurements for one run, as figures.

Reads only what the run left behind: harness.jsonl (this kit's own log),
friction.json (recount friction --json over the run's clone) and, when present,
cost.tsv (Claude Code's api_request logs, joined on the run's sessions).
Writes <run-dir>/measures.json. Definitions: experiment-b-pilot.md, "Measurements".

Every figure: value, unit, kind (observed | derived | estimated | proxy),
sources, coverage, limitations. Unknown is null, never 0. A figure takes the
weakest kind among its inputs.
"""
import json
import sys
from datetime import datetime
from pathlib import Path

ORDER = ["proxy", "estimated", "derived", "observed"]


def weakest(*kinds):
    return min(kinds, key=ORDER.index)


def fig(value, unit, kind, sources, coverage=None, limitations=()):
    if isinstance(value, float):
        value = round(value, 3)
    return {"value": value, "unit": unit, "kind": kind, "sources": list(sources),
            "coverage": coverage, "limitations": list(limitations)}


def ts(s):
    return datetime.fromisoformat(s.replace("Z", "+00:00"))


def cov(observed, eligible, population):
    return {"observed": observed, "eligible": eligible, "population": population}


def recount_fig(f, **extra):
    """A recount figure carried over unchanged, with its own provenance."""
    if f is None:
        return fig(None, "seconds", "estimated", ["recount"], limitations=["recount reported nothing"])
    v = f.get("value")
    return fig(v, f.get("unit"), f.get("kind"), ["recount:" + s for s in f.get("sources", [])],
               f.get("coverage"), f.get("limitations", []) + extra.get("limitations", []))


def main(run_dir):
    d = Path(run_dir)
    h = [json.loads(l) for l in (d / "harness.jsonl").read_text().splitlines()]
    tasks = json.loads((d / "tasks.json").read_text())["tasks"]
    ids = {t["id"] for t in tasks}
    fr = json.loads((d / "friction.json").read_text())
    plan = fr.get("plan") or {}
    beads = [b for b in plan.get("beads", []) if b["bead"] in ids]
    run = next((r for r in fr.get("runs", []) if r.get("run") == d.name), None)  # the run id is the dir name
    m = {}

    # Primary: first eligible task start -> last verified merge.
    starts = [ts(b["start"]) for b in beads if b.get("start")]
    verified = [ts(b["merged"]) for b in beads if b.get("verdict") == "verified" and b.get("merged")]
    n = len(tasks)
    m["elapsed_first_start_to_last_verified_merge"] = fig(
        (max(verified) - min(starts)).total_seconds() if starts and verified else None,
        "seconds", "derived", ["ledger", "merged-row"], cov(len(verified), n, "workload beads verified-merged"),
        ["start: the first ledger row naming a workload bead, not the agent's spawn (no dispatch row exists, D20)",
         "a run with fewer than all beads verified ends at its last verified merge: read it with the count beside it"])
    dispatch = [ts(e["at"]) for e in h if e["event"] == "dispatch"]
    m["time_to_last_verified_merge_from_first_dispatch"] = fig(
        (max(verified) - min(dispatch)).total_seconds() if dispatch and verified else None,
        "seconds", "derived", ["harness-log", "merged-row"], cov(len(verified), n, "workload beads verified-merged"),
        ["the dispatch time is this kit's own log, not a pact row"])
    m["verified_merges"] = fig(len(verified), "count", "observed", ["merged-row"], cov(len(verified), n, "workload beads"))

    r2f = [b["ready_to_first_observed_activity"] for b in beads if b.get("ready_to_first_observed_activity")]
    vals = [f["value"] for f in r2f if f.get("value") is not None]
    m["ready_to_first_observed_activity_total"] = fig(
        sum(vals) if vals else None, "seconds",
        weakest(*[f["kind"] for f in r2f]) if r2f else "estimated", ["recount:plan.json", "recount:ledger"],
        cov(len(vals), n, "workload beads"),
        ["sum over beads of first observed activity minus ready; not a dispatch delay",
         "a bead whose dependency never landed has no ready time"])

    acc = (run or {}).get("critical_path", {}).get("accounting") if run else None
    basis = (run or {}).get("critical_path", {}).get("basis") if run else None
    extra = {"limitations": [f"critical path basis: {basis}"]} if basis else {}
    for k in ("duration", "work", "wait", "unattributed", "start_delay", "merge_delay"):
        m[f"critical_path_{k}"] = recount_fig((acc or {}).get(k), **extra) if acc else fig(
            None, "seconds", "estimated", ["recount"], limitations=["recount found no critical path for this run"])

    merge_lags = [b["merge_lag"] for b in beads if b.get("merge_lag")]
    lv = [f["value"] for f in merge_lags if f.get("value") is not None]
    m["merge_delay_total"] = fig(sum(lv) if lv else None, "seconds",
                                 weakest(*[f["kind"] for f in merge_lags]) if merge_lags else "estimated",
                                 ["recount:merged-row", "recount:last-release"], cov(len(lv), n, "workload beads"),
                                 ["recount's merge lag: merged minus closed (the close estimated from the last release; bd is not used in this pilot)"])

    # Idle slots: only where the harness recorded that it had a free slot and nothing it could start.
    idle, open_ = 0.0, None
    for e in h:
        if e["event"] == "idle-start":
            open_ = (ts(e["at"]), int(e.get("free", "1")))
        elif e["event"] == "idle-end" and open_:
            idle += (ts(e["at"]) - open_[0]).total_seconds() * open_[1]
            open_ = None
    m["idle_slot_seconds"] = fig(idle, "seconds", "observed", ["harness-log"], None,
                                 ["slot-seconds during which the harness had a free slot and no startable bead; "
                                  "time a slot sat free while a merge ran is not counted"])

    tok = (fr.get("tokens") or {}).get("output_tokens")
    m["output_tokens"] = recount_fig(tok) if tok else fig(None, "count", "observed", ["transcript"],
                                                          limitations=["no transcript found"])
    cost = d / "cost.tsv"
    if cost.exists() and cost.read_text().strip():
        rows = [l.split("\t") for l in cost.read_text().splitlines() if l.strip()]
        m["cost_usd"] = fig(round(sum(float(r[6]) for r in rows), 3), "usd", "estimated", ["claude-code:api_request"],
                            cov(len(rows), n, "worker sessions found in telemetry"),
                            ["Claude Code's own cost_usd estimate, not an invoice"])
    else:
        m["cost_usd"] = fig(None, "usd", "estimated", ["claude-code:api_request"],
                            limitations=["no telemetry collected for this run"])

    if acc and acc.get("unattributed"):
        m["unattributed_on_critical_path"] = recount_fig(acc["unattributed"], **extra)
    failed = [e for e in h if e["event"] == "merged" and e.get("verdict") != "verified"]
    repeated = [b for b in beads if b.get("merge_count", 0) > 1]
    m["failed_or_repeated_verifications"] = fig(len(failed) + len(repeated), "count", "observed",
                                                ["harness-log", "merged-row"], cov(n, n, "workload beads"),
                                                ["retry-max is 0: a failed bead is not retried, and its dependents never start"])

    out = {"run": d.name, "arm": next(e.get("arm") for e in h if e["event"] == "start"), "measures": m}
    (d / "measures.json").write_text(json.dumps(out, indent=1))
    for k, f in m.items():
        print(f"{k:48} {str(f['value']):>10} {f['unit']:8} {f['kind']}")


if __name__ == "__main__":
    main(sys.argv[1])
