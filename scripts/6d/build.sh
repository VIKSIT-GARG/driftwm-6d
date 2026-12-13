#!/usr/bin/env bash
# Build DriftWM-6D into the sandbox target dir (never the host cargo target
# of the original repo). Pass --release for a release build.
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
mkdir -p "$S6D_LOGS"
cd "$S6D_REPO"
PROFILE=debug
if [ "${1:-}" = "--release" ]; then
  PROFILE=release
  CARGO_TARGET_DIR="$S6D_TARGET" cargo build --locked --release 2>&1 | tee "$S6D_LOGS/build.log"
else
  CARGO_TARGET_DIR="$S6D_TARGET" cargo build --locked 2>&1 | tee "$S6D_LOGS/build.log"
fi
ls -la "$S6D_TARGET/$PROFILE/driftwm"
