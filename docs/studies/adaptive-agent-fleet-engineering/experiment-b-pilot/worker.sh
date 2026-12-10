#!/usr/bin/env bash
# worker.sh <bead> <run-dir>: one headless agent on one bead, in the worktree
# run-arm.sh made for it. Same model, tools, budget rule and prompt in both arms.
set -euo pipefail
K=$(cd "$(dirname "$0")" && pwd)
b=$1 OUT=$2
t() { jq -r --arg b "$b" ".tasks[] | select(.id == \$b) | $1" "$K/tasks.json"; }
files=$(t '.files | join(" ")'); test=$(t .test); budget=$(t .budget_usd)
dependents=$(jq -r --arg b "$b" '[.tasks[] | select(.depends_on | index($b)) | .id] | join(", ")' "$K/tasks.json")
verify="$(jq -r .verify_common "$K/tasks.json") && cargo test -q -- --exact $test 2>&1 | grep -q '1 passed'"
handoff="No bead depends on yours."
[[ -n $dependents ]] && handoff="Beads that depend on yours: $dependents. Before you exit, run: pact handoff $b --confidence high|medium|low --findings \"<the interface they will use, and anything you did not check>\""
prompt="You are w-$b, one agent of a small pact-coordinated fleet on NicoloBros, a Rust pixel-art platformer. Your bead: $b.

Objective: $(t .objective)
Acceptance: $(t .acceptance)
The acceptance test must be named exactly: $test

Files you own (lease them; touch nothing else): $files
Verify (must pass before you commit): $verify

Protocol, in order:
0. pact msg thread bead:$b
1. pact lease acquire $files --note \"$b: <one line>\". On exit 2: the same command with --wait 20m. Never poll.
2. Do the task. Keep the change small; no new dependency. If you need a file you do not own, stop and say so in your reply.
3. Run the verify command until it passes.
4. git add <your files> && git commit --trailer Pact-Agent=w-$b -m \"<conventional commit message>\" -- <your files>. No Co-Authored-By trailer, no mention of any AI model. Never --amend. Never commit .pact/ or .beads/. Do not run bd.
5. $handoff
6. pact lease release --all
7. Do not merge, push or switch branches. Reply with the commit hash, the verify result and what you did not check."
cd "$OUT/wt/$b"
export PACT_AGENT=w-$b BEADS_ACTOR=w-$b PACT_ATTEMPT=1 PACT_MODEL=${XB_MODEL:-claude-sonnet-5-5}
exec timeout 30m claude -p --model "$PACT_MODEL" --permission-mode acceptEdits \
  --allowedTools "Bash Read Edit Write Grep Glob" --settings '{"includeCoAuthoredBy":false}' \
  --max-budget-usd "$budget" "$prompt"
