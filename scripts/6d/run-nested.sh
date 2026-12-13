#!/usr/bin/env bash
# Run DriftWM-6D nested (winit) inside the host session, fully sandboxed:
# private HOME/XDG_*, sandbox config, sandbox session file, no host D-Bus.
# The only host thing it can see is the host Wayland socket (to draw its
# window) — closing the window leaves the host session untouched.
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"

[ -n "$HOST_WAYLAND_DISPLAY" ] || s6d_die "no host WAYLAND_DISPLAY; run inside a Wayland session"
BIN="$S6D_TARGET/debug/driftwm"
for flag in "$@"; do
  case "$flag" in
    --release) BIN="$S6D_TARGET/release/driftwm" ;;
    --tidal-atlas) S6D_CONFIG="$S6D_SANDBOX/config/driftwm/tidal-atlas.toml" ;;
    *) s6d_die "usage: $0 [--release] [--tidal-atlas]" ;;
  esac
done
[ -x "$BIN" ] || s6d_die "no binary at $BIN — run scripts/6d/build.sh first"
[ -f "$S6D_CONFIG" ] || s6d_die "no config at $S6D_CONFIG — run scripts/6d/setup-sandbox.sh with the same profile first"
mkdir -p "$S6D_LOGS" "$S6D_SANDBOX/state"
LOG="$S6D_LOGS/nested.log"
PIDFILE="$S6D_LOGS/nested.pid"
if [ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null; then
  s6d_die "nested instance already running (pid $(cat "$PIDFILE")); see scripts/6d/cleanup.sh"
fi
echo "6d: launching nested DriftWM-6D (log: $LOG)"
s6d_env env DRIFTWM_ATLAS_BINARY="$BIN" "$BIN" --backend winit --config "$S6D_CONFIG" \
  --session-file "$S6D_SANDBOX/state/session.json" >"$LOG" 2>&1 &
WRAP_PID=$!
echo $WRAP_PID > "$PIDFILE"
# The env wrapper forks: resolve the real compositor pid by its cmdline
# (sandbox config path is unique) and record that instead.
for _ in $(seq 1 50); do
  for cand in $(pgrep -f "$S6D_CONFIG" || true); do
    # Verify by executable, not just cmdline: this script's own parent
    # shell can contain the config path in its command line.
    if [ "$(basename "$(readlink "/proc/$cand/exe" 2>/dev/null)")" = "driftwm" ]; then
      echo "$cand" > "$PIDFILE"
      break 2
    fi
  done
  sleep 0.1
done
# Wait briefly for the listening socket line so callers know the display name.
for _ in $(seq 1 50); do
  grep -q "Listening on WAYLAND_DISPLAY=" "$LOG" 2>/dev/null && break
  kill -0 "$(cat "$PIDFILE")" 2>/dev/null || s6d_die "compositor exited early; see $LOG"
  sleep 0.1
done
grep "Listening on WAYLAND_DISPLAY=" "$LOG" || true
echo "6d: pid $(cat "$PIDFILE") — launch clients with scripts/6d/launch-test-clients.sh"
