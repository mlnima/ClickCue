#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
dest=target/packages
mkdir -p "$dest"
case "$(uname -s)" in
Linux)
  cp target/release/clickcue "$dest/ClickCue-linux-$(uname -m)"
  chmod 755 "$dest/ClickCue-linux-$(uname -m)"
  strip "$dest/ClickCue-linux-$(uname -m)"
  ;;
Darwin)
  app="$dest/ClickCue.app"
  contents="$app/Contents"
  mkdir -p "$contents/MacOS" "$contents/Resources"
  cp Info.plist "$contents/Info.plist"
  cp target/release/clickcue "$contents/MacOS/"
  strip -x "$contents/MacOS/clickcue"
  if [ "$(uname -m)" = "arm64" ]; then
    cp target/release/clickcue-mlx "$contents/MacOS/"
    strip -x "$contents/MacOS/clickcue-mlx"
    for bundle in target/release/*.bundle; do
      if [ -d "$bundle" ]; then cp -R "$bundle" "$contents/Resources/"; fi
    done
  fi
  iconset="$dest/ClickCue.iconset"
  mkdir -p "$iconset"
  for size in 16 32 128 256 512; do
    sips -z "$size" "$size" icons/icon.png --out "$iconset/icon_${size}x$size.png" >/dev/null
    double=$((size * 2))
    sips -z "$double" "$double" icons/icon.png --out "$iconset/icon_${size}x$size@2x.png" \
      >/dev/null
  done
  iconutil -c icns -o "$contents/Resources/ClickCue.icns" "$iconset"
  codesign --force --deep --sign - "$app"
  codesign --verify --deep --strict "$app"
  ditto -ck --sequesterRsrc --keepParent "$app" "$dest/ClickCue-macos-$(uname -m).zip"
  ;;
*) exit 2 ;;
esac
