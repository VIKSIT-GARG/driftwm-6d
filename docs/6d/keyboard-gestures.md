# Keyboard & gesture reference (faces)

Defaults below are additions to stock driftwm bindings; every one is
rebindable in `[keybindings]` / gesture config like any other action.
Face actions are no-ops while `[faces] enabled = false`.

## Keyboard (mod = Super by default)

| Binding | Action |
|---|---|
| `Super+Alt+1..6` | `go-to-face` — show that face on the focused output |
| `Super+Alt+Shift+1..6` | `move-to-face` — move focused window (+ snap cluster) there |
| `Super+Alt+Tab` | `last-face` — back to the previously shown face |
| `Super+Alt+-` / `Super+Alt+=` | `prev-face` / `next-face` (yaw) |
| `Super+Space` | `cube-overview` — face list; ←/→/↑/↓ select, Enter switches, Esc closes |

Configurable actions: `go-to-face <1-6|label>`, `next-face`,
`prev-face`, `last-face`, `move-to-face <face> [follow]`,
`rotate-cube right|left|up|down`, `cube-overview`.

## Trackpad

| Gesture | Effect |
|---|---|
| 4-finger swipe (no modifiers) | Scrub the cube: direction resolves from the first decisive delta (left = next face yaw, right = previous, up = pitch down, down = pitch up); travel mirrors into the rotation; reversing reverses it. Release past ~35% (or fast) completes, otherwise it rolls back. |

This takes precedence over the stock 4-finger-swipe focus-nearest
binding while `[faces.cube] interactive = true`; unbind it or set
`interactive = false` to restore stock behavior. `Mod`+3-finger
navigation and all other gestures are unchanged. Touch gestures are
not cube-bound (keyboard/IPC only) in this milestone.

Status: scrub logic is fixture-verified; a physical-trackpad run is
**not yet runtime verified** (synthetic input into the host session
is deliberately avoided — try it in the sandbox window, where your
own trackpad works normally).
