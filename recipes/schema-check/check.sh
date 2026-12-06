#!/usr/bin/env bash
# Installs sync-bench and runs the schema check against Production, exiting with the check's code
# so a finding or a check that couldn't run fails the CI step. Each CI's recipe sets these and
# calls this script:
#
#   SYNC_BENCH_CONTAINER       the iCloud container, like iCloud.com.example.app
#   SYNC_BENCH_TEAM            the Apple Developer team the container belongs to
#   SYNC_BENCH_CKTOOL_TOKEN    a CloudKit management token, from the CI's secrets
#   SYNC_BENCH_APP             optional: the schema file the app ships with
#   SYNC_BENCH_BUILD           optional: a signed .xcarchive or .app about to be uploaded
set -euo pipefail

: "${SYNC_BENCH_CONTAINER:?Set SYNC_BENCH_CONTAINER to the iCloud container to check.}"
: "${SYNC_BENCH_TEAM:?Set SYNC_BENCH_TEAM to the Apple Developer team ID that owns the container.}"
: "${SYNC_BENCH_CKTOOL_TOKEN:?Set SYNC_BENCH_CKTOOL_TOKEN from a secret holding a CloudKit management token.}"

if ! command -v sync-bench >/dev/null; then
  if ! command -v cargo >/dev/null; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
    # shellcheck source=/dev/null
    source "$HOME/.cargo/env"
  fi
  cargo install --locked --quiet --git https://github.com/sync-bench/sync-bench sync-bench
  export PATH="$HOME/.cargo/bin:$PATH"
fi

args=(schema check --container "$SYNC_BENCH_CONTAINER" --team "$SYNC_BENCH_TEAM")
[[ -n ${SYNC_BENCH_APP:-} ]] && args+=(--app "$SYNC_BENCH_APP")
[[ -n ${SYNC_BENCH_BUILD:-} ]] && args+=(--build "$SYNC_BENCH_BUILD")

exec sync-bench "${args[@]}"
