# Testing (DriftWM-6D additions)

Repo layers apply unchanged (see `dev/docs/testing.md`): unit tests beside
pure code, proptest for stage/policy, in-process fixture
(`src/tests/`) for protocol/policy wiring, VM rig hand-run only.

6D-specific coverage:

- `src/faces.rs` unit + proptest: FaceId bounds, label sanitization (six,
  unique, non-empty), tier monotonicity, adjacency symmetry, quaternion
  orientation (4× yaw = identity, rotation+inverse = identity).
- Stage proptest extensions: every entry has exactly one face;
  `windows_on_face` partitions the stage; switching never loses a window.
- Fixture (`src/tests/faces.rs`): switch restores per-face camera + last
  focus; window on inactive face is unrendered/unpickable/unfocusable;
  move-window-to-face (+follow); frame-callback stretch under Quiet with
  injected `last_used`; MockController records freeze/thaw requests and
  never when a pid has a window on an Active face; ext-workspace exports
  the six labels when enabled; session round-trip preserves faces and
  legacy (pre-version-bump) files migrate to face 0.
- Config: `[faces]` parse/validation tests; `docs/config.md` regenerated
  via `UPDATE_CONFIG_DOCS=1 cargo test docs_config_md_is_up_to_date`.
- Rendering: pixel tests only if the M6 warp lands (ignored lane,
  surfaceless EGL, `gl::lock()` first statement per repo rules).
- Rig (hand-run): real clients across faces, rotation smoothness,
  hotplug. Not part of CI.

Run: `scripts/6d/run-tests.sh [filter]` or
`scripts/6d/run-headless.sh [filter]`.
