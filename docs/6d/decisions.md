# Decisions

Locked before implementation (user-approved defaults), amended only with a
note here when evidence forces it.

1. Six fixed faces, configurable labels. Face 0 = Focus is the migration
   target for legacy sessions.
2. Per-output active face (not one global face): outputs already own
   camera state; two monitors showing different faces both count Active
   for resource policy.
3. Opt-in `[faces] enabled = true`; disabled ⇒ single-canvas stock
   behavior, near-baseline overhead (all windows face 0, filters no-op).
4. Bookmarks remain an independent feature (keybinds + IPC). In Phase 1
   they are global points applied on the active face. Per-face bookmark
   namespacing deferred; revisit after M5.
5. ext-workspace-v1: faces replace bookmarks as exported workspaces when
   faces are enabled (capabilities: Activate only). Single-active
   projection retained — protocol limitation, per-output truth via IPC.
6. Resource policy: compositor-side throttling (frame callbacks) is the
   shipped mechanism. Process control is opt-in, mock-first, never
   SIGSTOP/renice; real control only via delegated cgroup v2 / systemd
   user scopes for processes the compositor itself launched. Disabled
   by default (`process_management = false`, `allow_freeze = false`).
7. Cube rendering: snapshot-based, perspective-projected. Smithay blocks
   custom vertex shaders, so the route is a fragment-shader ray-cast
   warp over snapshot textures (M6 spike decides). No fake-3D-as-done:
   until the warp lands, switching is instant and docs say so.
8. Isolation: env-isolated sandbox (private HOME/XDG/runtime/sockets/
   cargo target), nested winit backend only. No udev/DRM runs, no host
   config reads (explicit `--config` + `--session-file` in sandbox),
   scripts signal only pids they recorded.
9. Power profiles adjust cube mode/duration/texture scale and idle
   thresholds only. No governor/driver/system settings, no polling:
   AC/battery state is read on demand when `automatic = true`.
