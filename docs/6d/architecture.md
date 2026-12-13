# DriftWM-6D architecture

Status key used across `docs/6d/`: **IMPLEMENTED AND VERIFIED** /
**IMPLEMENTED BUT NOT RUNTIME VERIFIED** / **PARTIALLY IMPLEMENTED** /
**BLOCKED** / **NOT YET IMPLEMENTED**. Nothing is claimed verified without a
command whose output is recorded in `progress.md` or the sandbox logs.

## Baseline (verified by reading, M0)

- Starting commit `8ca15cc11c03e0150fc108b8acf5b8f05987a2f1` (main,
  post-v0.22.1 float-canvas work). Worktree
  `/home/viksit/Projects/driftwm-6d/driftwm-6d-dev`, branch
  `experimental/driftwm-6d`. Original repo untouched.
- Rust 1.98.0 / cargo 1.98.0 on CachyOS; host session is Niri
  (`WAYLAND_DISPLAY=wayland-1`). Smithay pinned rev `4cf0b620`.
- Baseline `cargo build --locked`: **passes** (sandbox target dir,
  64 s). Baseline `cargo test --locked`: see `baseline.md`.
- Sandbox: `../sandbox/` with private HOME/XDG_*/runtime (0700), sandbox
  config, separate `CARGO_TARGET_DIR`. Runtime isolation is env-based
  (same model as upstream `dev/scripts/nested`): the nested winit backend
  sees only the host Wayland socket to draw its window; test clients get
  only the sandbox socket. Bubblewrap exists on the host but is not used:
  a nested compositor must be handed the host socket + GPU nodes, which
  negates most of the gain, and env isolation already keeps configs,
  sockets, D-Bus and credentials separate. No script touches /etc, /usr,
  the host session, or processes it did not start.

## Integration points (verified against source)

- **Stage** (`src/stage/mod.rs`, lib): smithay-free source of truth.
  `Entry { window, id, position, fit_saved, fit_push, restore_size,
  fill_saved, pinned }` in z-order; `StageEntry { window, position,
  pinned }` yielded by `entries()`. Face lives here as a new Entry field;
  `map()` re-map preserves it, `map_with_face()` sets it for first maps.
- **DriftWm chokepoint** (`src/state/window_lifecycle.rs`):
  `map_window` computes the placement face (active face of the focused
  output, or the window's existing face on re-map).
- **Per-output state** (`OutputState`, `src/state/mod.rs`): camera/zoom
  live here; faces add `active_face`, per-face camera slots,
  `previous_face`.
- **Render** (`src/render/mod.rs:519 compose_frame`): per-output element
  loop over `stage.windows().rev()` — the face filter site. Frame
  callbacks in `render/lifecycle.rs::post_render` (995 ms heartbeat).
- **Hit-testing** (`src/input/hit_test.rs`): four `stage.entries()`
  walks; filter to the pointing output's active face (pinned bypasses).
- **Membership** (`src/state/membership.rs`): desired outputs per window;
  filter by the output's active face (pinned bypasses).
- **Actions** (`src/input/actions.rs::execute_action`): new face actions
  dispatch here; fullscreen guard applies as for other actions.
- **Config** (`src/config/{mod,toml,types,parse,display,defaults}.rs`):
  `[faces]` section; `config.reference.toml` → generated `docs/config.md`.
- **Session** (`src/session.rs` lib types + `src/state/session_store.rs`):
  `VERSION` bump with migration; legacy windows → face 0.
- **IPC** (`src/ipc/{protocol,mod,client}.rs`): `face` request family +
  `faces`/`active_face` in state replies.
- **ext-workspace-v1** (`src/protocols/ext_workspace.rs`): when faces are
  enabled the six labels replace bookmarks as the exported workspaces
  (one group, single `active` = focused output's face — the protocol has
  no per-output active bit; per-output truth is on IPC). Bookmarks stay
  available via keybinds/IPC.
- **Cube rendering**: smithay's public GLES API exposes only axis-aligned
  textured quads (`render_texture_from_to`, fixed vertex shader in
  `compile_custom_texture_shader`) — there is no custom-vertex-shader
  path. Implemented as a *fragment-shader* warp (`src/shaders/cube_warp.glsl`):
  each pixel ray-casts a virtual cube and samples the destination
  face's snapshot texture. Two fullscreen warp elements cover the
  cube between them; snapshots are GPU textures captured at switch
  time (no CPU readback), budget-bounded, freed at transition end.
  Switching queues a pending cube in state; the render loop captures
  outgoing → performs the switch → captures incoming, then rotates
  via quaternion slerp between discrete face orientations. Verified
  live in the nested sandbox at 260 ms and 1000 ms durations.

## Face semantics (locked decisions)

- Exactly six faces, labels configurable `[faces] names` (validated to
  six, deduplicated, empties replaced by `Face N`).
- Each stage entry belongs to exactly one face. Pinned-to-screen windows
  are face-agnostic (screen space); everything else is invisible,
  unpickable, unfocusable and unsnappable on other faces.
- Per-output active face + per-(output,face) camera/zoom memory.
- Bookmarks: Phase-1 global points interpreted on the active face;
  per-face namespacing is a later milestone (documented wart).
- Idle tiers are pure policy over monotonic age (`src/faces.rs` lib):
  Active (visible on some output) / Warm <60 s / Quiet 60–300 s /
  Sleep 300–900 s / DeepSleep >900 s. Only Quiet+ changes compositor
  behavior (frame-callback stretch); process control is a separate
  opt-in `ResourceController` (Noop/Mock implemented; cgroup/systemd
  scope controller is **NOT YET IMPLEMENTED** and never SIGSTOPs
  anything). Disabling `[faces]` restores stock behavior (all face 0).
