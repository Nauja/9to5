#!/bin/sh
set -eu

repo_root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
cd "$repo_root"
export NINETO5_HOME="$repo_root/public"

cargo run -p nineto5-cli --bin 9to5-analyzer --features sck -- "$@"
