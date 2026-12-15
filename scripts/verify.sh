#!/usr/bin/env bash
# Fast inner loop (Bootstrap Phase 1+3). Writes an artifact bundle per run.
set -u
export TZ=UTC LC_ALL=C
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
RUN_ID="$(date -u +%Y%m%dT%H%M%SZ)"
ART=".agent/artifacts/$RUN_ID"
mkdir -p "$ART"
LOG="$ART/commands.log"
SUMMARY="$ART/summary.md"
: > "$LOG"

pass=0; fail=0
declare -a lines
run_check() { # name, command...
  local name="$1"; shift
  local start end rc dur
  start=$(date +%s)
  echo "+ $*" >> "$LOG"
  "$@" >> "$LOG" 2>&1
  rc=$?
  end=$(date +%s); dur=$((end-start))
  if [ $rc -eq 0 ]; then
    lines+=("PASS $name (${dur}s)"); pass=$((pass+1))
  else
    lines+=("FAIL $name (${dur}s, exit $rc) — see $LOG"); fail=$((fail+1))
    grep -E '^FAIL ' "$LOG" | tail -5 >> "$SUMMARY" || true
  fi
}

run_check "fmt-check" cargo fmt --check
run_check "clippy-deny-warnings" cargo clippy --locked --all-targets -- -D warnings
run_check "boundaries" bash scripts/check-boundaries.sh
run_check "tests" cargo test --locked

{
  echo "# verify $RUN_ID"
  echo
  printf '%s\n' "${lines[@]}"
  echo
  echo "pass=$pass fail=$fail"
  echo "log: $LOG"
} >> "$SUMMARY"

ln -sfn "$RUN_ID" .agent/artifacts/latest
for line in "${lines[@]}"; do echo "$line"; done
echo "pass=$pass fail=$fail"
echo "artifact: $ART"
[ $fail -eq 0 ]
