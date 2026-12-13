#!/usr/bin/env bash
# Launch test clients connected EXCLUSIVELY to the sandbox compositor's
# private Wayland socket. Usage: launch-test-clients.sh [alacritty ...]
# Default: one alacritty. Extra args are passed to every client.
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"

PIDFILE="$S6D_LOGS/nested.pid"
[ -f "$PIDFILE" ] && kill -0 "$(cat "$PIDFILE")" 2>/dev/null || s6d_die "no running nested instance; run run-nested.sh first"
SOCK="$(grep -o 'WAYLAND_DISPLAY=[^ ]*' "$S6D_LOGS/nested.log" | tail -1 | cut -d= -f2)"
[ -n "$SOCK" ] || s6d_die "could not find sandbox WAYLAND_DISPLAY in nested.log"
[ -S "$S6D_RUNTIME/$SOCK" ] || s6d_die "sandbox socket $S6D_RUNTIME/$SOCK not found"
CLIENT_BIN="${1:-alacritty}"; shift || true
command -v "$CLIENT_BIN" >/dev/null || s6d_die "client not found in PATH: $CLIENT_BIN"
echo "6d: launching $CLIENT_BIN on sandbox display $SOCK"
s6d_env env WAYLAND_DISPLAY="$SOCK" XDG_RUNTIME_DIR="$S6D_RUNTIME" \
  "$CLIENT_BIN" "$@" >"$S6D_LOGS/client-$CLIENT_BIN.log" 2>&1 &
sleep 0.5
# Record the real client pid(s): every process with the sandbox runtime
# marker that is not already recorded and not the compositor.
MARKER="XDG_RUNTIME_DIR=$S6D_RUNTIME"
for d in /proc/[0-9]*; do
  pid="${d#/proc/}"
  [ -r "$d/environ" ] || continue
  cat "$d/environ" 2>/dev/null | tr '\0' '\n' | grep -qxF "$MARKER" || continue
  first=$(head -c 4096 "$d/cmdline" 2>/dev/null | tr '\0' '\n' | head -1)
  [ "${first##*/}" = "$CLIENT_BIN" ] || continue
  grep -qx "$pid" "$S6D_LOGS/clients.pid" 2>/dev/null || echo "$pid" >> "$S6D_LOGS/clients.pid"
done
echo "6d: client launched (pids recorded in $S6D_LOGS/clients.pid)"
