# Baseline (M1)

Recorded before any 6D source change, in the isolated worktree
(`/home/viksit/Projects/driftwm-6d/driftwm-6d-dev`), commit
`8ca15cc11c03e0150fc108b8acf5b8f05987a2f1`, branch `experimental/driftwm-6d`.

- Toolchain: rustc 1.98.0 (88d9e12ae 2026-08-05), cargo 1.98.0.
- `cargo build --locked` (CARGO_TARGET_DIR=sandbox/cargo-target-baseline):
  **PASS**, exit 0, ~64 s. Log: `sandbox/logs/baseline-build.log`.
- `cargo test --locked`: **PASS**, exit 0 — 3,295 passed, 0 failed,
  86 ignored (GL pixel/soak/real-client lanes, `--include-ignored` in CI).
  Full log: `sandbox/logs/baseline-test.log`.

## Baseline test result

3,295 passed / 0 failed across lib (466), bin fixture+unit (2,452) and
integration suites. No pre-existing failures to carry forward.
