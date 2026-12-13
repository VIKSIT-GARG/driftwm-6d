#!/usr/bin/env bash
# Run the test suite against the sandbox target dir. Extra args: cargo test
# filters, e.g. `run-tests.sh faces` or `run-tests.sh -- --include-ignored`.
source "$(dirname "${BASH_SOURCE[0]}")/env.sh"
mkdir -p "$S6D_LOGS"
cd "$S6D_REPO"
CARGO_TARGET_DIR="$S6D_TARGET" cargo test --locked "$@" 2>&1 | tee "$S6D_LOGS/test.log"
