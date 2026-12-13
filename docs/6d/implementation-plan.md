# Implementation plan (milestones M0–M14)

- **M0** Worktree `experimental/driftwm-6d` + sandbox + scripts. Done.
- **M1** Baseline build (pass) + baseline `cargo test` (recording).
- **M2** Lib face model: `src/faces.rs` (`FaceId`, labels validation,
  `ResourceTier` policy, cube adjacency + quaternion orientation math)
  with unit/proptest coverage. Stage `Entry.face`, `face_of`,
  `windows_on_face`, `set_face`; stage tests extended.
- **M3** Functional canvases: `OutputState.active_face` + per-face
  camera slots, `DriftWm::switch_face/rotate_face/move_window_to_face`
  in `src/state/faces.rs`, actions (`go-to-face`, `next-face`,
  `prev-face`, `last-face`, `move-window-to-face {follow}`), default
  bindings, `[faces]` config (+ generated docs), render/hit-test/
  membership/navigation filtering. Opt-out via `enabled = false`.
- **M4** Cube rendering spike: snapshot a face to a texture via the
  existing offscreen capture path; fragment-warp prototype behind
  `[faces.cube]`; decide go/no-go for M6 with evidence.
- **M5** Isolation & persistence hardening: focus restore per face,
  cluster move, session VERSION bump + migration, IPC face surface.
- **M6** Interactive transitions: timed cube rotation (220–320 ms,
  scrub/commit/cancel), quality modes (quality/balanced/powersaver),
  texture budget enforcement, reduced-motion honoring.
- **M7** Gestures (4-finger swipe rotate, threshold + velocity commit)
  and overview (Super+Space: six previews w/ labels + counts, keyboard
  selection). Drag-between-faces only if grab plumbing allows cheaply.
- **M8** Idle tiers live: last-used tracking (user-intent only),
  frame-callback stretch for Quiet+, animation freeze on hidden faces.
- **M9** ResourceController: Mock (recording) implemented + tested;
  CgroupController behind explicit opt-in, sandbox workloads only.
- **M10** Power profiles adjust cube/idle knobs; on-demand AC read.
- **M11** Multi-monitor audit: per-output faces in render/input/membership,
  hotplug paths, mixed scale (no new math — per-output state already).
- **M12** Config/IPC/docs integration: reference config, generated docs,
  `docs/6d/` user docs, ext-workspace faces mapping.
- **M13** Stress + benchmarks: repeated switching soak via fixture,
  idle RSS/CPU sampling script, results in `benchmark-results.md`.
- **M14** Stabilization: fmt/clippy/full tests, rig scenarios hand-run
  checklist, final docs with honest status labels.

Each milestone ends with: build, relevant tests, regression check,
`progress.md` update, one local commit on `experimental/driftwm-6d`.
