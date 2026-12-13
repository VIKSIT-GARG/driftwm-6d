#!/usr/bin/env bash
# Idempotently create the sandbox dirs + a sandbox-only driftwm config.
# Never touches the host config, Niri config, or anything under $HOME.
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"

if [ "${1:-}" = "--tidal-atlas" ]; then
  [ "$#" -eq 1 ] || s6d_die "usage: $0 [--tidal-atlas]"
  THEME="$S6D_REPO/extras/tidal-atlas"
  FILES=(driftwm.toml atlas-panel.py tidal-atlas.glsl alacritty.toml fuzzel.ini)
  DESTINATIONS=(
    config/driftwm/tidal-atlas.toml
    config/driftwm/tidal-atlas-panel.py
    home/tidal-atlas.glsl
    config/alacritty/alacritty.toml
    config/fuzzel/fuzzel.ini
  )
  for i in "${!FILES[@]}"; do
    destination="$S6D_SANDBOX/${DESTINATIONS[i]}"
    if [ -e "$destination" ] || [ -L "$destination" ]; then
      [ -f "$destination" ] && cmp -s "$THEME/${FILES[i]}" "$destination" \
        || s6d_die "existing sandbox file differs: $destination"
    fi
  done
  for i in "${!FILES[@]}"; do
    destination="$S6D_SANDBOX/${DESTINATIONS[i]}"
    [ -e "$destination" ] || install -Dm644 "$THEME/${FILES[i]}" "$destination"
  done
  echo "6d: Tidal Atlas ready at $S6D_SANDBOX"
  exit 0
fi

[ "$#" -eq 0 ] || s6d_die "usage: $0 [--tidal-atlas]"
mkdir -p "$(dirname "$S6D_CONFIG")"
if [ ! -f "$S6D_CONFIG" ]; then
  cat > "$S6D_CONFIG" <<'EOF'
# DriftWM-6D sandbox config — used ONLY inside the sandbox (XDG_CONFIG_HOME
# points at the sandbox). Your real ~/.config/driftwm is never read.
[faces]
enabled = true
names = ["Focus", "Code", "Browser", "Media", "Communication", "Scratch"]
default = 0
per_output = true

[faces.cube]
enabled = true
mode = "balanced"
duration_ms = 260
interactive = true
reduced_motion = false
texture_budget_mb = 128

[faces.idle]
enabled = true
quiet_after_seconds = 60
sleep_after_seconds = 300
deep_sleep_after_seconds = 900
process_management = false
allow_freeze = false

[faces.power]
profile = "balanced"
automatic = false
EOF
  echo "6d: wrote sandbox config $S6D_CONFIG"
else
  echo "6d: sandbox config exists, leaving it alone"
fi

command -v bwrap >/dev/null && echo "6d: bwrap available (not required; see docs/6d/architecture.md)" \
  || echo "6d: bwrap not found — env isolation only"
[ -n "$HOST_WAYLAND_DISPLAY" ] || echo "6d: WARNING: no host WAYLAND_DISPLAY — nested run needs an existing Wayland session"
echo "6d: sandbox ready at $S6D_SANDBOX"
