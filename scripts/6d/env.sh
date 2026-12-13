#!/usr/bin/env bash
# Shared sandbox paths for the DriftWM-6D scripts. Sourced, not executed.
# Layout (relative to the worktree this repo lives in):
#   ../driftwm-6d-dev/   this worktree (branch experimental/driftwm-6d)
#   ../sandbox/          all runtime state: home, xdg dirs, cargo target, logs
set -euo pipefail

S6D_REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
S6D_ROOT="$(cd "$S6D_REPO/.." && pwd)"
S6D_SANDBOX="$S6D_ROOT/sandbox"
S6D_TARGET="$S6D_SANDBOX/cargo-target"
S6D_LOGS="$S6D_SANDBOX/logs"
S6D_RUNTIME="$S6D_SANDBOX/runtime"
S6D_CONFIG="$S6D_SANDBOX/config/driftwm/config.toml"
HOST_WAYLAND_DISPLAY="${WAYLAND_DISPLAY:-}"
# A relative display name resolves against XDG_RUNTIME_DIR — which the
# sandbox overrides — so hand the nested backend the host socket by
# absolute path instead.
case "$HOST_WAYLAND_DISPLAY" in
  */*) ;;
  "")
    ;;
  *)
    HOST_WL_SOCKET="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/$HOST_WAYLAND_DISPLAY"
    [ -S "$HOST_WL_SOCKET" ] && HOST_WAYLAND_DISPLAY="$HOST_WL_SOCKET"
    ;;
esac
export S6D_REPO S6D_ROOT S6D_SANDBOX S6D_TARGET S6D_LOGS S6D_RUNTIME S6D_CONFIG

s6d_die() { echo "6d: $*" >&2; exit 1; }

# Refuse to run if the sandbox resolved somewhere surprising (e.g. HOME).
s6d_check_sandbox() {
  case "$S6D_SANDBOX" in
    "$S6D_ROOT"/sandbox) ;;
    *) s6d_die "sandbox path looks wrong: $S6D_SANDBOX" ;;
  esac
  [ "$S6D_SANDBOX" != "$HOME" ] || s6d_die "sandbox must not be \$HOME"
}

s6d_check_sandbox
mkdir -p "$S6D_SANDBOX"/{home,config/driftwm,cache,data,state,logs,benchmark,screenshots,test-clients}
mkdir -p "$S6D_RUNTIME" && chmod 700 "$S6D_RUNTIME"

# The isolated environment every sandbox process runs with. The host
# WAYLAND_DISPLAY is preserved only so the nested winit backend can open its
# window on the host compositor; everything else host-session-shaped (D-Bus,
# SSH agent, notify socket) is dropped. Test clients get the *sandbox*
# WAYLAND_DISPLAY via launch-test-clients.sh, never the host one.
s6d_env() {
  env -i \
    PATH="/usr/local/bin:/usr/bin:/bin" \
    HOME="$S6D_SANDBOX/home" \
    XDG_CONFIG_HOME="$S6D_SANDBOX/config" \
    XDG_CACHE_HOME="$S6D_SANDBOX/cache" \
    XDG_DATA_HOME="$S6D_SANDBOX/data" \
    XDG_STATE_HOME="$S6D_SANDBOX/state" \
    XDG_RUNTIME_DIR="$S6D_RUNTIME" \
    LANG="${LANG:-C.UTF-8}" \
    USER="${USER:-sandbox}" \
    RUST_LOG="${RUST_LOG:-info}" \
    WAYLAND_DISPLAY="$HOST_WAYLAND_DISPLAY" \
    "$@"
}
