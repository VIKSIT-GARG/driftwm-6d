#!/usr/bin/env bash
# Headless verification: the in-process fixture tests (real DriftWm, real
# Wayland clients over socketpairs, no display/GPU). Optional filter arg.
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
cd "$S6D_REPO"
CARGO_TARGET_DIR="$S6D_TARGET" cargo test --locked --bin driftwm "${1:-faces}" 2>&1 | tee "$S6D_LOGS/headless.log"
