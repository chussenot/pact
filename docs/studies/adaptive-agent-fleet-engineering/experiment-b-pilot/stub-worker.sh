#!/usr/bin/env bash
# stub-worker.sh <bead> <run-dir>: the harness's test double. No model, no cost.
# Leases the bead's files, sleeps est_min * XB_STUB_SCALE minutes, commits one
# marker file, releases. Its timings test the scheduler; they are not data.
set -euo pipefail
K=$(cd "$(dirname "$0")" && pwd)
b=$1 OUT=$2
read -r -a files <<< "$(jq -r --arg b "$b" '.tasks[] | select(.id == $b) | .files | join(" ")' "$K/tasks.json")"
mins=$(jq -r --arg b "$b" '.tasks[] | select(.id == $b) | .est_min' "$K/tasks.json")
cd "$OUT/wt/$b"
export PACT_AGENT=w-$b PACT_ATTEMPT=1 PACT_MODEL=stub
pact lease acquire "${files[@]}" --note "$b: stub" --wait 20m >/dev/null
sleep "$(echo "$mins * ${XB_STUB_SCALE:-0.1} * 60" | bc -l)"
mkdir -p .xb-stub && echo "$b" > ".xb-stub/$b"
git add ".xb-stub/$b" && git commit -q --trailer "Pact-Agent=w-$b" -m "test(xb): stub $b" -- ".xb-stub/$b"
pact lease release --all >/dev/null
