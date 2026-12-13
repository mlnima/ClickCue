#!/bin/sh
# Source this from the repository root before Cargo commands.
node scripts/vision-prepare.js
vision_prefix="$(pwd)/.cache/vision/install-dynamic"
export OPENCV_INCLUDE_PATHS="$vision_prefix/include/opencv4"
export OPENCV_LINK_PATHS="$vision_prefix/lib,$vision_prefix/lib/opencv4/3rdparty"
if [ "$(uname -s)" = Darwin ]; then
  export OPENCV_LINK_LIBS='static=opencv_imgproc,static=opencv_core,z,c++'
else
  export OPENCV_LINK_LIBS='static=opencv_imgproc,static=opencv_core,z,stdc++,dl,pthread,rt'
fi
