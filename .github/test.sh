#!/usr/bin/env bash
# Runs cargo test and puts the names of the failures in annotations, which can
# be read without signing in to see the log.
set -o pipefail
log="$(mktemp)"
cargo test --no-fail-fast "$@" 2>&1 | tee "$log" && exit 0
grep -E '^test .* FAILED$|panicked at|^error' "$log" | head -n 9 | sed 's/^/::error::/'
exit 1
