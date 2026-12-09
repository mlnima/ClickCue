#!/bin/sh
set -eu
root=$(CDPATH='' cd -- "$(dirname "$0")/.." && pwd)
profile=${1:-debug}
case "$profile" in debug | release) ;; *) exit 2 ;; esac
dest="$root/target/$profile"
cache="$root/.cache/mlx-build"
mkdir -p "$dest"
cd "$root/native/mlx"
set -- --scratch-path "$cache" --build-system swiftbuild --configuration release
swift build "$@" --product clickcue-mlx
products=$(swift build "$@" --show-bin-path)
if [ ! -x "$products/clickcue-mlx" ]; then
  product=$(find "$cache" -type f -path '*/Products/Release/clickcue-mlx' -print | head -n 1)
  test -n "$product"
  products=$(dirname "$product")
fi
test -n "$(find "$products" -name '*.metallib' -print | head -n 1)"
cp "$products/clickcue-mlx" "$dest/"
for bundle in "$products"/*.bundle; do
  if [ -d "$bundle" ]; then cp -R "$bundle" "$dest/"; fi
done
