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
- **M4 next** — cube rendering spike (fragment-warp decision).

## Status board

| Area | Status |
|---|---|
| Baseline build | IMPLEMENTED AND VERIFIED (exit 0) |
| Baseline tests | IMPLEMENTED AND VERIFIED (3,295 pass / 0 fail) |
| Sandbox scripts | IMPLEMENTED AND VERIFIED (nested + clients + cleanup cycle) |
| Face model / switching | IMPLEMENTED AND VERIFIED (7 fixture tests + live nested run) |
| Idle tiers / frame throttle | IMPLEMENTED AND VERIFIED (tier tests; live `msg face` output) |
| Cube 3D rendering | BLOCKED on smithay vertex API — fragment-warp spike planned (M4) |
| Process control (real) | NOT YET IMPLEMENTED (mock/Noop seam in place; freeze default off) |
