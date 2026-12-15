#!/usr/bin/env bash
# Runtime driver CLI (Bootstrap Phase 3). One sanctioned way to touch the running app.
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
BIN="${TASKMGR_BIN:-target/debug/taskmgr}"
BIN_ABS="$(realpath -m "$BIN")"
PIDFILE=".agent/app.pid"
LOGFILE=".agent/app.log"

ensure_bin() {
  if [ ! -x "$BIN" ]; then
    echo "drive: building $BIN" >&2
    cargo build --locked -q || exit 1
  fi
}

case "${1:-state}" in
  state)
    ensure_bin
    exec "$BIN" --snapshot
    ;;
  smoke)
    ensure_bin
    mkdir -p .agent/artifacts
    "$BIN" --snapshot > .agent/artifacts/smoke-snapshot.json || exit 1
    python3 - .agent/artifacts/smoke-snapshot.json <<'PY'
import json, sys
d = json.load(open(sys.argv[1]))
assert d["mem_total_bytes"] > 0, "mem_total_bytes"
assert d["process_count"] >= 1, "process_count"
assert len(d["per_core_pct"]) >= 1, "per_core_pct"
assert isinstance(d["processes"][0]["pid"], int), "processes[0].pid"
print(f"PASS smoke processes={d['process_count']} cpu={d['cpu_pct']}% temp_c={d['temp_c']}")
PY
    ;;
  toggle)
    ensure_bin
    exec "$BIN" --toggle
    ;;
  up)
    ensure_bin
    mkdir -p .agent/artifacts
    if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
      echo "drive: already running pid $(cat "$PIDFILE")"
      exit 0
    fi
    setsid -f sh -c "echo \$\$ > '$ROOT/$PIDFILE'; exec '$BIN_ABS' >> '$ROOT/$LOGFILE' 2>&1"
    sleep 2
    echo "drive: started (pid $(cat "$PIDFILE" 2>/dev/null)), log: $LOGFILE"
    ;;
  down)
    if [ -f "$PIDFILE" ]; then
      kill "$(cat "$PIDFILE")" 2>/dev/null || true
      rm -f "$PIDFILE"
      echo "drive: stopped"
    else
      echo "drive: not running"
    fi
    ;;
  shot)
    out="${2:-.agent/artifacts/shot.png}"
    [ -n "${WAYLAND_DISPLAY:-}" ] || { echo "drive shot: WAYLAND_DISPLAY unset" >&2; exit 1; }
    mkdir -p "$(dirname "$out")"
    grim "$out" && echo "drive: screenshot $out"
    ;;
  logs)
    [ -f "$LOGFILE" ] && tail -n 100 "$LOGFILE" || echo "drive: no log yet"
    ;;
  perf)
    ensure_bin
    python3 - "$BIN_ABS" <<'PY'
import subprocess, sys, time
bin_path = sys.argv[1]
times = []
for _ in range(5):
    t0 = time.perf_counter()
    subprocess.run([bin_path, "--snapshot"], stdout=subprocess.DEVNULL, check=True)
    times.append(time.perf_counter() - t0)
print(f"perf snapshot wall: min={min(times)*1000:.0f}ms avg={sum(times)/len(times)*1000:.0f}ms max={max(times)*1000:.0f}ms (includes 300ms sampling window)")
PY
    ;;
  *)
    echo "usage: drive.sh state|smoke|toggle|up|down|shot [file]|logs|perf" >&2
    exit 2
    ;;
esac
