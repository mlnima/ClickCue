#!/bin/sh
set -eu
cd "$(dirname "$0")"
. ./scripts/vision-env.sh
if [ "$(uname -sm)" = "Darwin arm64" ]; then
  sh scripts/build-mlx.sh debug
fi
exec cargo run --locked
