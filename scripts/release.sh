#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
root=$(pwd)
export RUSTFLAGS="--remap-path-prefix=$HOME=/user --remap-path-prefix=$root=/clickcue"
export CFLAGS="-ffile-prefix-map=$root=/clickcue -ffile-prefix-map=$HOME=/user"
export CXXFLAGS="$CFLAGS"
. ./scripts/vision-env.sh
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
export CMAKE_BUILD_PARALLEL_LEVEL="$CARGO_BUILD_JOBS"
if [ "$(uname -s)" = Darwin ] && [ "$(uname -m)" = arm64 ]; then
  sh scripts/build-mlx.sh release
fi
cargo build --locked --release --bin clickcue
target/release/clickcue --input-watchdog </dev/null
sh scripts/package.sh
