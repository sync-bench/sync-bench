#!/usr/bin/env bash
# Xcode Cloud runs this after each xcodebuild action. On an archive, a schema Production lacks or a
# build that names the Development environment fails the build before it reaches TestFlight.
#
# Copy it and ../check.sh into the ci_scripts folder beside your project, make both executable,
# and add SYNC_BENCH_CONTAINER, SYNC_BENCH_TEAM and SYNC_BENCH_CKTOOL_TOKEN (as a secret) to the
# workflow's environment. Add SYNC_BENCH_APP, relative to the repository, if the app ships a schema
# file.
set -euo pipefail

[[ ${CI_XCODEBUILD_ACTION:-} == archive ]] || exit 0

export SYNC_BENCH_BUILD="$CI_ARCHIVE_PATH"
[[ -n ${SYNC_BENCH_APP:-} ]] && export SYNC_BENCH_APP="$CI_PRIMARY_REPOSITORY_PATH/$SYNC_BENCH_APP"

exec "$CI_PRIMARY_REPOSITORY_PATH/ci_scripts/check.sh"
