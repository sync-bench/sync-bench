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
#
# Without sync-bench on the PATH, it downloads the release below and runs it only if it matches the
# checksum published with that release. The download runs without the token in its environment.
set -euo pipefail

SYNC_BENCH_VERSION=0.1.3

: "${SYNC_BENCH_CONTAINER:?Set SYNC_BENCH_CONTAINER to the iCloud container to check.}"
: "${SYNC_BENCH_TEAM:?Set SYNC_BENCH_TEAM to the Apple Developer team ID that owns the container.}"
: "${SYNC_BENCH_CKTOOL_TOKEN:?Set SYNC_BENCH_CKTOOL_TOKEN from a secret holding a CloudKit management token.}"

install_sync_bench() {
  local bin=$1
  local release=${SYNC_BENCH_RELEASE_URL:-https://github.com/sync-bench/sync-bench/releases/download/v$SYNC_BENCH_VERSION}
  local tarball=sync-bench-v$SYNC_BENCH_VERSION-macos-universal.tar.gz
  local checksums=sync-bench-v$SYNC_BENCH_VERSION-sha256.txt

  if [[ $(uname -s) != Darwin ]]; then
    echo "The schema check runs on a Mac, because it reads the container through cktool, which ships with Xcode. Run this step on a macOS machine." >&2
    exit 2
  fi

  mkdir -p "$bin"
  if ! curl --fail --silent --show-error --location --retry 3 \
    --output "$bin/$tarball" "$release/$tarball" \
    --output "$bin/$checksums" "$release/$checksums"; then
    echo "Couldn't download sync-bench $SYNC_BENCH_VERSION from $release. Re-run the step: downloads sometimes fail for a moment." >&2
    exit 2
  fi

  if ! (cd "$bin" && grep " $tarball\$" "$checksums" | shasum -a 256 --check --status); then
    echo "The downloaded $tarball doesn't match the checksum published with its release, so it wasn't run. Re-run the step, and if it fails again, open an issue at https://github.com/sync-bench/sync-bench/issues." >&2
    exit 2
  fi

  tar -xzf "$bin/$tarball" -C "$bin"
  rm "$bin/$tarball" "$bin/$checksums"
}

if ! command -v sync-bench >/dev/null; then
  bin=$(mktemp -d)/sync-bench
  (
    unset SYNC_BENCH_CKTOOL_TOKEN
    install_sync_bench "$bin"
  )
  export PATH="$bin:$PATH"
fi

args=(schema check --container "$SYNC_BENCH_CONTAINER" --team "$SYNC_BENCH_TEAM")
[[ -n ${SYNC_BENCH_APP:-} ]] && args+=(--app "$SYNC_BENCH_APP")
[[ -n ${SYNC_BENCH_BUILD:-} ]] && args+=(--build "$SYNC_BENCH_BUILD")

exec sync-bench "${args[@]}"
