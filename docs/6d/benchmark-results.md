# Benchmark results (DriftWM-6D vs stock behavior)

Method: release binary, nested winit inside the host Niri session,
sandbox config with one Alacritty client, 10 s idle samples from
`/proc/<pid>/stat` + `/proc/<pid>/status` via
`scripts/6d/run-benchmarks.sh`. Faces-off = same binary with
`[faces] enabled = false`. These are **nested-window numbers**, not
DRM/KMS numbers; a single sample per configuration; treat deltas as
indicative, not precise.

## Raw samples

Faces enabled (`sandbox/benchmark/idle-20261213-132055.json`):

```json
{"pid": 2249194, "seconds": 10, "rss_kb_start": 133564, "rss_kb_end": 143560,
 "cpu_ticks_start": 55, "cpu_ticks_end": 82,
 "clk_tck": 100, "note": "nested winit instance on host session; not DRM/KMS numbers"}
```

Faces disabled (`sandbox/benchmark/idle-20261213-132147.json`):

```json
{"pid": 2254629, "seconds": 10, "rss_kb_start": 135840, "rss_kb_end": 135840,
 "cpu_ticks_start": 19, "cpu_ticks_end": 33,
 "clk_tck": 100, "note": "nested winit instance on host session; not DRM/KMS numbers"}
```

## Summary

| Config | RSS (start → end) | CPU ticks / 10 s | ≈ CPU |
|---|---|---|---|
| Faces on | 133.6 → 143.6 MiB | 27 | 0.27 s (2.7% of one core) |
| Faces off | 135.8 → 135.8 MiB | 14 | 0.14 s (1.4% of one core) |

Face-switch latency (IPC `msg face --switch` → `active_face` flip in
`msg state`, 5 reps, faces on): median **8.9 ms** (range 7.2–16.7 ms;
the 260 ms visual rotation continues after the state flip).

## Caveats

- One sample each; the faces-on RSS growth during the window is cache
  warm-up noise (background/shader caches), not a leak indicator.
- Idle CPU in nested winit includes host-driven redraw pacing; udev
  numbers will differ. No battery-life claim is made from CPU ticks.
- GPU utilization / power were not measured (no reliable counter
  access from the sandbox); see `performance-analysis.md`.
