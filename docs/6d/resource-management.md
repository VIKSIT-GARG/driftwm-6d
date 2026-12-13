# Resource management (faces.idle)

A face's tier is a pure function of how long it has been hidden
(not shown on any output) since its last *user-intent* touch:
becoming visible, receiving keyboard focus, a window mapping or
moving onto it, or an explicit wake. Background client commits,
damage, and network activity never reset the clock.

| Tier | Hidden for | Compositor behavior |
|---|---|---|
| Active | visible on ≥1 output | normal |
| Warm | < 60 s | stock |
| Quiet | 60–300 s | frame-callback heartbeat 995 ms → 5 s for its windows |
| Sleep | 300–900 s | heartbeat → 15 s |
| DeepSleep | > 900 s | heartbeat → 30 s; process freeze eligible (opt-in, below) |

Thresholds: `[faces.idle] quiet_after_seconds / sleep_after_seconds /
deep_sleep_after_seconds` (validated non-decreasing at load), scaled
earlier by battery profiles. `[faces.power] profile` +
`automatic` (30 s-cached `/sys/class/power_supply` probe; no polling).

Frame-callback stretching only reduces how often hidden clients are
*asked* to render. It does not throttle their background CPU — that
needs the process controller.

## Process controller (opt-in, off by default)

Requires **both** `[faces.idle] process_management = true` and
`allow_freeze = true`. The shipped controller freezes via a delegated
cgroup v2 child (`driftwm-6d/cgroup.freeze`); the default Noop and
the test Mock record intent only.

Never frozen, even when opted in:

- the compositor's own pid, and the xwayland-satellite pid;
- any pid with a window on a visible face, or windows spanning
  multiple faces (shared processes inherit the conservative reading);
- app_ids listed in `[faces.idle] no_freeze_apps`.

During development the controller additionally acts only on pids
whose environment carries this compositor's `XDG_RUNTIME_DIR`
(sandbox test clients). Any cgroup IO error disables it permanently
with a log line. Wake paths (switch-in, focus, IPC wake/move)
thaw immediately through the reconcile diff.

Inspect: `driftwm msg face` (per-face tier + idle seconds),
`driftwm msg face --wake <face>`, `RUST_LOG=debug` for controller
decisions. Freezing does not free RAM; frozen processes keep their
memory — the win is purely CPU/scheduling.
