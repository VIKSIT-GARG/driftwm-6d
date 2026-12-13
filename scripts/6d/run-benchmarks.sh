#!/usr/bin/env bash
# Sample the running nested instance's RSS + CPU ticks from /proc while it
# idles, and write JSON to the sandbox benchmark dir. Compares nothing by
# itself: run once with faces enabled, once with a config where
# [faces] enabled=false, and diff the JSONs (see docs/6d/benchmark-results.md).
# Usage: run-benchmarks.sh [seconds]
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
PIDFILE="$S6D_LOGS/nested.pid"
[ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null || s6d_die "no running nested instance; run run-nested.sh first"
PID="$(cat "$PIDFILE")"
SECS="${1:-10}"
mkdir -p "$S6D_SANDBOX/benchmark"
OUT="$S6D_SANDBOX/benchmark/idle-$(date +%Y%m%d-%H%M%S).json"
read -r _ _ _ _ _ _ _ _ _ _ _ _ _ utime0 stime0 _ < <(awk '{print $1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16}' "/proc/$PID/stat")
RSS0=$(awk '/VmRSS/{print $2}' "/proc/$PID/status")
sleep "$SECS"
read -r _ _ _ _ _ _ _ _ _ _ _ _ _ utime1 stime1 _ < <(awk '{print $1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16}' "/proc/$PID/stat")
RSS1=$(awk '/VmRSS/{print $2}' "/proc/$PID/status")
HZ=$(getconf CLK_TCK)
cat > "$OUT" <<EOF
{"pid": $PID, "seconds": $SECS, "rss_kb_start": $RSS0, "rss_kb_end": $RSS1,
 "cpu_ticks_start": $((utime0 + stime0)), "cpu_ticks_end": $((utime1 + stime1)),
 "clk_tck": $HZ, "note": "nested winit instance on host session; not DRM/KMS numbers"}
EOF
echo "6d: wrote $OUT"
cat "$OUT"
