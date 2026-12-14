#!/usr/bin/env bash
# run-arm.sh <A|B> <run-id> [--stub]
#
# One run of the Experiment B pilot, start to finish, with no human and no model
# in the scheduling loop. Both arms run this same script; they differ in ONE
# function, choose(). Everything else (clone, warm build, cap, spawn, merge,
# verify, retry policy, records) is shared code.
#
#   A: the first candidate of `pact plan next` not already dispatched.
#   B: oldest ready first, ties by bead id. Readiness is computed here from the
#      merges this script performed; pact's ranking is never read.
#
# --stub replaces each agent by stub-worker.sh (no model, no cost): it leases the
# bead's files, sleeps its est_min scaled by XB_STUB_SCALE, commits a marker
# file and releases. It exists to test this harness, never as data.
#
# Environment (required): XB_SRC  a NicoloBros checkout holding XB_BASE
#                         XB_OUT  results root; the run writes XB_OUT/<run-id>/
set -euo pipefail

K=$(cd "$(dirname "$0")" && pwd)
ARM=${1:?arm: A or B}
RUN=${2:?run id}
STUB=${3:-}
: "${XB_SRC:?XB_SRC: path to the NicoloBros checkout}" "${XB_OUT:?XB_OUT: results root}"
PACT_BIN=${XB_PACT:-$HOME/.local/share/mise/installs/github-chussenot-pact/0.22.0/pact}
BASE=$(jq -r .base_commit "$K/tasks.json")
CAP=2
OUT=$XB_OUT/$RUN
W=$OUT/repo

die() { echo "run-arm: $*" >&2; exit 1; }
# %N, sliced: uutils date 0.10 drops the leading zeros of %3N (002 ms prints as
# "237"), and arm B compares these strings to order ready times.
now() { local t; t=$(date -u +%Y-%m-%dT%H:%M:%S.%N); echo "${t:0:23}Z"; }
epoch() { date -u +%s.%N; }
# log <event> <jq object built from the --arg values that follow>
log() { jq -cn --arg at "$(now)" --arg ev "$1" "${@:3}" "{at: \$at, event: \$ev} + $2" >> "$OUT/harness.jsonl"; }

# --- preflight: refuse anything that would make two runs differ -------------
[[ $ARM == A || $ARM == B ]] || die "arm must be A or B"
[[ -z $STUB || $STUB == --stub ]] || die "third argument can only be --stub"
"$PACT_BIN" --version | grep -q '^pact 0.22.0' || die "$PACT_BIN is not pact 0.22.0"
git -C "$XB_SRC" cat-file -e "$BASE^{commit}" 2>/dev/null || die "$XB_SRC has no commit $BASE"
[[ -e $OUT ]] && die "$OUT exists: a run id is used once"
[[ -z $STUB ]] && { command -v claude >/dev/null || die "claude not on PATH"; }
mkdir -p "$OUT"/{bin,next,state,logs,wt,wt-target}

# pact on PATH for the workers, with its own OTLP endpoint: Claude Code strips
# OTEL_* from tool shells (docs/reference/telemetry.md).
cat > "$OUT/bin/pact" <<EOF
#!/bin/sh
export OTEL_EXPORTER_OTLP_ENDPOINT=\${XB_OTLP:-http://localhost:4318} OTEL_EXPORTER_OTLP_PROTOCOL=http/json
exec $PACT_BIN "\$@"
EOF
chmod +x "$OUT/bin/pact"
export PATH=$OUT/bin:$PATH PACT_AGENT=xb-orch PACT_RUN=$RUN CARGO_TARGET_DIR=$OUT/target

# --- identical initial conditions ---------------------------------------------
git clone -q --no-hardlinks "$XB_SRC" "$W"
git -C "$W" checkout -q -B xb-main "$BASE"
# The source checkout's identity may come from a directory-scoped include the
# clone's path does not match; commits need one, and it never leaves the clone.
for k in user.name user.email; do git -C "$W" config "$k" "$(git -C "$XB_SRC" config "$k")"; done
cp "$K/plan.jsonl" "$K/tasks.json" "$OUT/"
(cd "$W" && cargo test -q --no-run >/dev/null 2>&1) || die "the base commit does not build"
(cd "$W" && pact plan lint "$OUT/plan.jsonl" >/dev/null) || die "plan lint failed"
(cd "$W" && {
  pact context set run "$RUN"
  pact context set experiment xb-pilot
  pact context set arm "$ARM"
  pact context set workload "NicoloBros@$BASE"
  pact context set policy.concurrency-cap $CAP
  pact context set policy.retry-max 0
} >/dev/null)
log start '{arm: $arm, base: $base, stub: $stub}' --arg arm "$ARM" --arg base "$BASE" --arg stub "${STUB:-no}"

declare -A PID=() T0=()
ids=$(jq -r '.tasks[].id' "$K/tasks.json")
deps() { jq -r --arg b "$1" '.tasks[] | select(.id == $b) | .depends_on[]' "$K/tasks.json"; }
verify_of() {
  jq -r --arg b "$1" '.verify_common as $v | .tasks[] | select(.id == $b) |
    "\($v) && cargo test -q -- --exact \(.test) 2>&1 | grep -q \"1 passed\""' "$K/tasks.json"
}
status() { cat "$OUT/state/$1" 2>/dev/null || echo new; }   # new | running | landed | failed
landed_at() { jq -r .at "$OUT/state/$1.landed"; }

# --- the one difference between the arms ----------------------------------------
choose() {
  local n=$1
  if [[ $ARM == A ]]; then
    (cd "$W" && pact plan next --manifest "$OUT/plan.jsonl" --json) > "$OUT/next/$n.json"
    for b in $(jq -r '.candidates[].bead' "$OUT/next/$n.json"); do
      [[ $(status "$b") == new ]] && { echo "$b"; return 0; }
    done
  else
    local rows=()
    for b in $ids; do
      [[ $(status "$b") == new ]] || continue
      local since=$START ok=1
      for d in $(deps "$b"); do
        [[ $(status "$d") == landed ]] || { ok=0; break; }
        local t; t=$(landed_at "$d"); [[ $t > $since ]] && since=$t
      done
      ((ok)) && rows+=("$since $b")
    done
    printf '%s\n' "${rows[@]}" | grep . | sort | tee "$OUT/next/$n.txt" | head -1 | cut -d' ' -f2 || true
  fi
  return 0  # nothing startable is an answer, not an error
}

spawn() {
  local b=$1
  echo running > "$OUT/state/$b"
  git -C "$W" worktree add -q -b "cc/$b-1" "$OUT/wt/$b" xb-main
  # One target dir per checkout. cargo judges a path crate fresh by mtimes, so a
  # target shared across checkouts serves one checkout's build to another whose
  # files are older (pilot run xb-p1-A: a correct commit failed verification on
  # "running 0 tests"). The copy is taken after the worktree is written, so the
  # worker's first build recompiles the crate and reuses every dependency.
  cp -a --reflink=auto "$OUT/target" "$OUT/wt-target/$b"
  local worker=$K/worker.sh
  [[ -n $STUB ]] && worker=$K/stub-worker.sh
  CARGO_TARGET_DIR=$OUT/wt-target/$b "$worker" "$b" "$OUT" > "$OUT/logs/$b.log" 2>&1 &
  PID[$b]=$!
  T0[$b]=$(epoch)
  VER=$((VER + 1))
}

merge() {
  local b=$1 code=$2 v verdict
  v=$( [[ -n $STUB ]] && echo true || verify_of "$b")
  if ((code == 0)) && [[ -n $(git -C "$W" log --oneline "xb-main..cc/$b-1" 2>/dev/null) ]]; then
    (cd "$W" && pact merge "cc/$b-1" --verify "$v") > "$OUT/logs/$b.merge" 2>&1 || true
  fi
  # The verdict pact recorded, not a reading of its output text.
  verdict=$(jq -r --arg br "cc/$b-1" 'select(.kind == "merged" and any(.merged[]?; .branch == $br)) | .verdict' \
    "$W/.pact/events.jsonl" | tail -1)
  [[ $verdict == verified ]] || verdict=failed
  # pact keeps the merge mutex after a failed verify, for a human to look; this
  # harness records the failure and goes on, so it lets the mutex go.
  [[ $verdict == failed ]] && (cd "$W" && pact lease release ".pact/internal/merge-to-xb-main" >/dev/null 2>&1 || true)
  rm -rf "$OUT/wt-target/$b"  # this bead's build cache, made by spawn()
  if [[ $verdict == verified ]]; then
    echo landed > "$OUT/state/$b"
    jq -cn --arg at "$(now)" '{at: $at}' > "$OUT/state/$b.landed"
  else
    echo failed > "$OUT/state/$b"
  fi
  VER=$((VER + 1))
  log merged '{bead: $b, worker_exit: $c, verdict: $v}' --arg b "$b" --arg c "$code" --arg v "$verdict"
}

# --- the loop --------------------------------------------------------------------
START=$(now); n=0; idle_since=""; VER=0; ASKED=-1
while :; do
  for b in "${!PID[@]}"; do
    if ! kill -0 "${PID[$b]}" 2>/dev/null; then
      code=0; wait "${PID[$b]}" || code=$?
      unset "PID[$b]"
      merge "$b" "$code"
    fi
  done
  # Ask again only when something changed: a dispatch or a merge.
  while ((${#PID[@]} < CAP)) && ((VER != ASKED)); do
    ASKED=$VER
    n=$((n + 1))
    b=$(choose $n)
    if [[ -z $b ]]; then
      # An idle slot is recorded only here, where the harness KNOWS it had a
      # free slot and nothing it was allowed to start.
      [[ -z $idle_since ]] && { idle_since=$(now); log idle-start '{free: $f}' --arg f "$((CAP - ${#PID[@]}))"; }
      break
    fi
    [[ -n $idle_since ]] && { log idle-end '{}'; idle_since=""; }
    log dispatch '{bead: $b, decision: $n, in_flight: $f}' --arg b "$b" --arg n "$n" --arg f "${#PID[@]}"
    spawn "$b"
  done
  ((${#PID[@]} == 0)) && ((VER == ASKED)) && break
  sleep 2
done
[[ -n $idle_since ]] && log idle-end '{}'
log end '{landed: $l, failed: $f}' \
  --arg l "$(grep -lx landed "$OUT"/state/xb-??? 2>/dev/null | wc -l)" \
  --arg f "$(grep -lx failed "$OUT"/state/xb-??? 2>/dev/null | wc -l)"
cp "$W/.pact/events.jsonl" "$W/.pact/messages.jsonl" "$W/.pact/plan.json" "$OUT/" 2>/dev/null || true
echo "run $RUN (arm $ARM) done: $OUT"
