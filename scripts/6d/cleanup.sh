#!/usr/bin/env bash
# Stop ONLY the processes this sandbox launched (recorded pid files), and
# clear sandbox runtime sockets. --deep also removes the sandbox cargo
# target. Never signals anything it did not start.
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"

stop_pidfile() {
  local f="$1" all="${2:-}"
  [ -f "$f" ] || return 0
  for pid in $(cat "$f"); do
    case "$pid" in *[!0-9]*|'') continue ;; esac
    if kill -0 "$pid" 2>/dev/null; then
      # Verify it is really our binary before signalling.
      if grep -qa "driftwm" "/proc/$pid/cmdline" 2>/dev/null || [ -n "$all" ]; then
        kill "$pid" 2>/dev/null || true
        echo "6d: stopped pid $pid ($f)"
      else
        echo "6d: pid $pid in $f does not look like driftwm; leaving it alone"
      fi
    fi
  done
  rm -f "$f"
}
stop_pidfile "$S6D_LOGS/clients.pid" all
stop_pidfile "$S6D_LOGS/nested.pid"
sleep 0.3
rm -f "$S6D_RUNTIME"/wayland-* "$S6D_RUNTIME"/driftwm-* 2>/dev/null || true
[ "${1:-}" = "--deep" ] && rm -rf "$S6D_TARGET"
echo "6d: sandbox cleaned (host session untouched)"
