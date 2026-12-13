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
- **M10 partial** — power profiles wired (effective thresholds/mode/
  duration, 30 s-cached `/sys` battery probe; no polling).
- **M13 partial** — rapid-switch stress fixture test (1,000 switches).
- **Next** — M7 gestures (4-finger rotate + scrub) and overview,
  M9 real cgroup controller (design'd, mock seam in place), M13
  benchmarks + final docs (M12/M14).

## Status board

| Area | Status |
|---|---|
| Baseline build | IMPLEMENTED AND VERIFIED (exit 0) |
| Baseline tests | IMPLEMENTED AND VERIFIED (3,295 pass / 0 fail) |
| Sandbox scripts | IMPLEMENTED AND VERIFIED (nested + clients + cleanup cycle) |
| Face model / switching | IMPLEMENTED AND VERIFIED (7 fixture tests + live nested run) |
| Idle tiers / frame throttle | IMPLEMENTED AND VERIFIED (tier tests; live `msg face` output) |
| Cube 3D rendering | IMPLEMENTED AND VERIFIED (fragment ray-cast warp, live mid-turn capture) |
| Process control (real) | NOT YET IMPLEMENTED (mock/Noop seam in place; freeze default off) |
