#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$repo_root"
export NINETO5_HOME="$repo_root"

CARGO_BUILD_JOBS=1 \
CARGO_PROFILE_DEV_DEBUG=0 \
CARGO_PROFILE_DEV_INCREMENTAL=false \
cargo run -p nineto5-cli --bin 9to5 --no-default-features --features std -- "$@"
