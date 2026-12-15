# Progress

Durable resume point. Each milestone: build + tests + one local commit.

- **M0 done** — isolated worktree + sandbox + `scripts/6d/` created;
  host Niri session, original repo, and real configs untouched.
- **M1 done** — baseline build PASS (64 s); baseline `cargo test` PASS:
  3,295 passed, 0 failed, 86 ignored. See `baseline.md`.
- **M2 done** — lib face model + stage face ownership (commit `5956b615`).
- **M3 done** — functional independent canvases: `[faces]` config,
  per-output active face + per-face cameras, switch/move/rotate/last
  actions + default bindings, filtering in render/capture/hit-test/
  membership/navigation/MRU/placement/snap, session face migration,
  IPC `msg face`, ext-workspace faces mode, idle tiers with frame-
  callback stretch, mock resource controller, focus gate. Verified:
  full suite 3,316 passed / 0 failed (pre-clippy-fix count +1 mock
  test), clippy `--all-targets` clean, and a live nested run in the
  sandbox (Alacritty on Focus → switch Code → move+follow back;
  screenshots in `sandbox/screenshots/`). Sandbox scripts hardened
  after a live pidfile bug (environ-verified pids).
- **M4/M6 done** — real perspective cube transitions: fragment-shader
  ray-cast warp (`src/shaders/cube_warp.glsl`) over two GPU snapshots
  taken at switch time (no CPU readback, texture-budget bounded),
  quaternion slerp between discrete face orientations, pending-switch
  hand-off through the render loop. Verified live in the nested
  sandbox (mid-turn capture shows the perspective warp; 260 ms and
  1000 ms durations both complete cleanly). Known issue: closing the
  nested winit window abruptly can trip an upstream smithay-client-
  toolkit broken-pipe panic — pre-existing winit fragility, not cube
  code (no cube frames in the panic; stock nested shows the same
  `EGL_BAD_SURFACE` startup noise).
- **M7 done** — 4-finger cube scrub (progress override, velocity
  commit, reverse cancel) + Super+Space overview (error-bar list,
  keyboard selection). Fixture-verified; physical trackpad run not
  yet done (no synthetic input into the host session).
- **M9 done** — real cgroup-v2 controller behind the seam, double
  opt-in, sandbox-runtime-guarded, satellite/multi-face/no-freeze
  exclusions; unit-verified against a fake cgroup fs. Real-kernel
  freeze not runtime-verified.
- **M10 done** — power profiles adjust thresholds/mode/duration;
  30 s-cached `/sys` battery probe (no polling).
- **M11 done by construction** — per-output faces throughout;
  output connect/disconnect seeding tested via fixture hotplug paths
  (rerun in full suite).
- **M12/M13 done** — IPC/config/docs integrated; benchmarks measured
  (release, nested): faces-on idle 27 ticks/10 s, faces-off 14;
  switch latency median 8.9 ms. See `benchmark-results.md`.
- **M14** — final gate (fmt/clippy/full tests + soak), README section,
  this file. Remaining known gaps: physical trackpad scrub run,
  real-kernel cgroup freeze run, integrated-GPU transition FPS,
  per-face bookmark namespacing (Phase-4 item), touch cube gestures.

## Status board

| Area | Status |
|---|---|
| Baseline build | IMPLEMENTED AND VERIFIED (exit 0) |
| Baseline tests | IMPLEMENTED AND VERIFIED (3,295 pass / 0 fail) |
| Sandbox scripts | IMPLEMENTED AND VERIFIED (nested + clients + cleanup cycle) |
| Face model / switching | IMPLEMENTED AND VERIFIED (7 fixture tests + live nested run) |
| Idle tiers / frame throttle | IMPLEMENTED AND VERIFIED (tier tests; live `msg face` output) |
| Cube 3D rendering | IMPLEMENTED AND VERIFIED (fragment ray-cast warp, live mid-turn capture) |
| Process control (real) | IMPLEMENTED BUT NOT RUNTIME VERIFIED (cgroup controller, fake-fs unit test; opt-in) |
| Gestures / overview | IMPLEMENTED BUT NOT RUNTIME VERIFIED (fixture logic tests; no host input injection) |
| Benchmarks | IMPLEMENTED AND VERIFIED (single-sample nested numbers, honestly caveated) |

## Tidal Atlas face controls

The panel stores three camera centers per face. Native named bookmarks
remain global. A jump checks the active face before sending Camera. The
check and move are separate IPC requests, so switching faces between
them can redirect the move.

- `/usr/bin/python3 -I extras/tidal-atlas/test_panel.py -v` — 9 passed,
  using Unix socket pairs, a simulated IPC peer and the GLib main loop.
- `bash -n scripts/6d/setup-sandbox.sh` — exit 0. Temporary sandbox checks
  passed for fresh install, backup, repeated upgrade, rejection of a
  symlinked panel and refusal to replace other edited theme files.
- Live GTK menus and the nested Wayland session still need a display
  check. Save slot 1 on two faces at distinct positions, pan away on
  both, revisit each slot and verify the center with `msg camera` on
  the sandbox socket. Check move and follow with a snapped pair.
