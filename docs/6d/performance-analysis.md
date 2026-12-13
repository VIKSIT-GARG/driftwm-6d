# Performance analysis

Targets from the 6D spec vs. what was measured (nested winit, release
build, one Alacritty; see `benchmark-results.md` for raw data):

- **Near-baseline overhead with faces off**: by construction — face
  filters short-circuit on `faces_enabled()`, the stage carries one
  extra `u8` per entry, and the ext-workspace export reverts to the
  stock bookmark registry. Idle RSS faces-off (135.8 MiB) matches the
  faces-on baseline within warm-up noise.
- **Minimal idle overhead with faces on**: +13 CPU ticks/10 s
  (~1.3% of one core) in a single nested sample. The identifiable
  costs are the per-frame ext-workspace refresh (registry map build +
  set diffs, shared with the stock bookmark path) and tier
  evaluation. No continuous rendering was added: transitions render
  only for their 260 ms duration, snapshots are taken at switch time
  only, and idle faces never re-render compositor-side.
- **Bounded snapshot memory**: two textures per transition, sized by
  `mode scale × output scale × zoom` and halved until the pair fits
  `[faces.cube] texture_budget_mb` (default 128 MiB). At 2560×1440
  balanced (0.75) that is ~21 MiB — freed when the transition ends.
- **Background work reduction (Quiet+)**: frame-callback heartbeats
  stretch 995 ms → 5 s/15 s/30 s by tier. This limits how often
  hidden-face clients are asked to produce frames; it does not stop
  their own background CPU (timers, network, decode), which only the
  opt-in cgroup controller affects. The two are measured/reported
  separately (`msg face` tier vs. controller ops).
- **60 FPS transitions on integrated graphics**: NOT MEASURED. The
  warp is two fullscreen fragment passes over snapshot textures plus
  the capture renders; on the test machine (RTX 5060 Laptop, nested)
  transitions at 260 ms and 1000 ms completed without visible
  jank in the captured mid-turn frame. Integrated-GPU numbers need
  the VM rig / udev backend — listed under known limitations.

No battery-life improvement is claimed: no power rail data was
collected, and CPU ticks are not energy.
