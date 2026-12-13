# Progress

Durable resume point. Each milestone: build + tests + one local commit.

- **M0 done** — isolated worktree + sandbox + `scripts/6d/` created;
  host Niri session, original repo, and real configs untouched.
- **M1 done** — baseline build PASS (64 s); baseline `cargo test` PASS:
  3,295 passed, 0 failed, 86 ignored. See `baseline.md`.
- **M2 next** — `src/faces.rs` lib model + stage face field.

## Status board

| Area | Status |
|---|---|
| Baseline build | IMPLEMENTED AND VERIFIED (exit 0) |
| Baseline tests | IMPLEMENTED AND VERIFIED (3,295 pass / 0 fail) |
| Sandbox scripts | IMPLEMENTED BUT NOT RUNTIME VERIFIED |
| Face model / switching | NOT YET IMPLEMENTED |
| Cube 3D rendering | BLOCKED on smithay vertex API — fragment-warp spike planned (M4) |
| Process control (real) | NOT YET IMPLEMENTED (mock planned M9; freeze default off) |
