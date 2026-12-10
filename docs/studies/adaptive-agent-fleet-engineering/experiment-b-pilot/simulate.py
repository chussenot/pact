#!/usr/bin/env python3
"""Planning aid for the Experiment B pilot: replays both arms' selection rules
over tasks.json with ASSUMED durations (est_min), a cap of 2 and serial merges.

It answers one question before any money is spent: does this workload contain
a choice where the order changes when the last merge lands? Its numbers are
predictions from guessed durations, never results.

  python3 -I simulate.py [--noise 0.4] [--trials 2000] [--seed 1]
"""
import argparse
import json
import random
from pathlib import Path

CAP = 2
MERGE_MIN = 0.15  # one merge with its verify command, serial (pilot runs: ~4 s verify + bookkeeping)


def load():
    t = json.loads((Path(__file__).parent / "tasks.json").read_text())["tasks"]
    return {x["id"]: x for x in t}


def chain(tasks, i, landed):
    """Longest chain of unlanded dependents below i: pact plan next's key."""
    kids = [k for k, x in tasks.items() if i in x["depends_on"] and k not in landed]
    return 1 + max(chain(tasks, k, landed) for k in kids) if kids else 0


def pick(arm, tasks, ready, landed):
    if arm == "A":  # pact plan next: chain desc, then oldest ready, then id
        return min(ready, key=lambda i: (-chain(tasks, i, landed), ready[i], i))
    return min(ready, key=lambda i: (ready[i], i))  # baseline: oldest ready, then id


def run(arm, tasks, dur):
    t, landed, running, done_q, log = 0.0, {}, {}, [], []
    started = set()
    merge_free = 0.0
    while len(landed) < len(tasks):
        ready = {
            i: max([landed[d] for d in x["depends_on"]] or [0.0])
            for i, x in tasks.items()
            if i not in started and all(d in landed for d in x["depends_on"])
        }
        while ready and len(running) < CAP:
            i = pick(arm, tasks, ready, landed)
            log.append((round(t, 2), i))
            started.add(i)
            running[i] = t + dur[i]
            del ready[i]
        # next event: a worker finishes; its merge waits for the merge queue
        i = min(running, key=running.get)
        t = running.pop(i)
        merge_free = max(merge_free, t) + MERGE_MIN
        t = merge_free
        landed[i] = t
    return t, log


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--noise", type=float, default=0.4, help="lognormal sigma on each duration")
    ap.add_argument("--trials", type=int, default=2000)
    ap.add_argument("--seed", type=int, default=1)
    a = ap.parse_args()
    tasks = load()
    est = {i: x["est_min"] for i, x in tasks.items()}

    for name, ids in (("pre-registered ids", None), ("ids permuted so the chain head sorts first", "swap")):
        ts = tasks
        if ids == "swap":  # rename the chain head to sort first among roots: isolates the t=0 tie-break
            ts = {("xb-000" if i == "xb-gis" else i): dict(x, depends_on=["xb-000" if d == "xb-gis" else d for d in x["depends_on"]]) for i, x in tasks.items()}
        e = {("xb-000" if i == "xb-gis" and ids else i): v for i, v in est.items()}
        print(f"== {name}, durations = est_min")
        for arm in "AB":
            mk, log = run(arm, ts, e)
            print(f"  arm {arm}: last merge at {mk:.2f} min; starts: " + ", ".join(f"{i}@{s}" for s, i in log))
        rnd = random.Random(a.seed)
        diffs = []
        for _ in range(a.trials):
            d = {i: v * rnd.lognormvariate(0, a.noise) for i, v in e.items()}
            diffs.append(run("B", ts, d)[0] - run("A", ts, d)[0])
        diffs.sort()
        q = lambda p: diffs[int(p * (len(diffs) - 1))]
        print(f"  B - A under the SAME noisy durations (sigma {a.noise}): median {q(.5):.2f} min, "
              f"10-90% [{q(.1):.2f}, {q(.9):.2f}]; A not slower in {sum(x >= 0 for x in diffs) / len(diffs):.0%} of trials")
        # What a pilot sees: each run draws its own durations, and 3 runs per arm are compared by their means.
        noisy = lambda arm: run(arm, ts, {i: v * rnd.lognormvariate(0, a.noise) for i, v in e.items()})[0]
        means = sorted(sum(noisy("B") for _ in range(3)) / 3 - sum(noisy("A") for _ in range(3)) / 3
                       for _ in range(a.trials // 4))
        p = lambda f: means[int(f * (len(means) - 1))]
        print(f"  3 runs per arm, independent durations: mean(B) - mean(A) median {p(.5):.2f} min, "
              f"10-90% [{p(.1):.2f}, {p(.9):.2f}]; the sign is wrong in {sum(x < 0 for x in means) / len(means):.0%} of pilots")


def selftest():
    """The rule must reproduce pact's own tie-break order on a toy graph."""
    toy = {"x-aaa": {"depends_on": []}, "x-zzz": {"depends_on": []}, "x-mmm": {"depends_on": ["x-zzz"]}}
    assert pick("A", toy, {"x-aaa": 0.0, "x-zzz": 0.0}, {}) == "x-zzz", "chain wins over id"
    assert pick("B", toy, {"x-aaa": 0.0, "x-zzz": 0.0}, {}) == "x-aaa", "baseline: id breaks the tie"
    assert pick("B", toy, {"x-aaa": 1.0, "x-zzz": 0.0}, {}) == "x-zzz", "baseline: oldest first"


if __name__ == "__main__":
    selftest()
    main()
