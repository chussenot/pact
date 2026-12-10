#!/usr/bin/env bash
# collect.sh <run-dir>: after a run, read it back. Writes friction.json,
# cost.tsv (when the local SigNoz is up) and measures.json. Reads, never changes,
# the run's clone.
set -euo pipefail
K=$(cd "$(dirname "$0")" && pwd)
OUT=${1:?run dir}
RECOUNT=${XB_RECOUNT:-recount}
RUN=$(basename "$OUT")
# The critical-path basis and accounting this pilot measures arrived after recount 0.6.0.
"$RECOUNT" friction --help | grep -q plan-edges || { echo "collect: $RECOUNT predates plan-edges paths; set XB_RECOUNT" >&2; exit 1; }
start=$(jq -r 'select(.event == "start") | .at' "$OUT/harness.jsonl")
end=$(jq -r 'select(.event == "end") | .at' "$OUT/harness.jsonl")
[[ -n $end ]] || { echo "collect: the run has no end row; it did not finish" >&2; exit 1; }
until_=$(date -u -d "$end + 2 minutes" +%Y-%m-%dT%H:%M:%SZ)
"$RECOUNT" --json friction --repo "$OUT/repo" --since "$start" --until "$until_" > "$OUT/friction.json"
C=signoz-telemetrystore-clickhouse-0-0
stub=$(jq -r 'select(.event == "start") | .stub' "$OUT/harness.jsonl")
if [[ $stub != no ]]; then
  : > "$OUT/cost.tsv"   # stubs spend nothing and share their launcher's session: no cost to read
elif docker inspect "$C" >/dev/null 2>&1; then
  sed "s/@RUN@/$RUN/" "$K/cost.sql" | docker exec -i "$C" clickhouse-client > "$OUT/cost.tsv" || true
fi
python3 -I "$K/measure.py" "$OUT"
