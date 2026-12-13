#!/usr/bin/env bash
# Stop ONLY processes carrying the sandbox environment marker
# (XDG_RUNTIME_DIR=<sandbox>/runtime in /proc/<pid>/environ) plus pidfile
# entries whose cmdline provably names the sandbox binary/config. Never
# signals anything else. --deep also removes the sandbox cargo target.
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"

MARKER="XDG_RUNTIME_DIR=$S6D_RUNTIME"
sandbox_pids() {
  local pid envline
  for d in /proc/[0-9]*; do
    pid="${d#/proc/}"
    [ -r "$d/environ" ] || continue
    if cat "$d/environ" 2>/dev/null | tr '\0' '\n' | grep -qxF "$MARKER"; then
      echo "$pid"
    fi
  done
}

# Clients first (reverse order: newest last launched dies first is fine),
# then the compositor — identified by the sandbox binary in its cmdline.
mapfile -t PIDS < <(sandbox_pids)
comp_pid=""
for pid in "${PIDS[@]}"; do
  if grep -qa "$S6D_SANDBOX" "/proc/$pid/cmdline" 2>/dev/null && grep -qa "driftwm" "/proc/$pid/cmdline" 2>/dev/null; then
    comp_pid="$pid"
  fi
done
for pid in "${PIDS[@]}"; do
  [ "$pid" = "$comp_pid" ] && continue
  kill "$pid" 2>/dev/null && echo "6d: stopped sandbox client pid $pid"
done
[ -n "$comp_pid" ] && kill "$comp_pid" 2>/dev/null && echo "6d: stopped sandbox compositor pid $comp_pid"

# Pidfile fallback with strict verification (covers a compositor whose
# environ was scrubbed by its launcher, should that ever happen).
stop_pidfile() {
  [ -f "$1" ] || return 0
  for pid in $(cat "$1"); do
    case "$pid" in *[!0-9]*|'') continue ;; esac
    kill -0 "$pid" 2>/dev/null || continue
    if grep -qa "$S6D_SANDBOX" "/proc/$pid/cmdline" 2>/dev/null \
       && [ "$(basename "$(readlink "/proc/$pid/exe" 2>/dev/null)")" = "driftwm" ]; then
      kill "$pid" 2>/dev/null && echo "6d: stopped pidfile pid $pid ($1)"
    else
      echo "6d: pid $pid in $1 is not a sandbox process; leaving it alone"
    fi
  done
  rm -f "$1"
}
stop_pidfile "$S6D_LOGS/clients.pid"
stop_pidfile "$S6D_LOGS/nested.pid"
sleep 0.3
rm -f "$S6D_RUNTIME"/wayland-* "$S6D_RUNTIME"/driftwm-* "$S6D_RUNTIME"/xwls-* 2>/dev/null || true
rm -rf "$S6D_RUNTIME/driftwm" 2>/dev/null || true
[ "${1:-}" = "--deep" ] && rm -rf "$S6D_TARGET"
echo "6d: sandbox cleaned (host session untouched)"
