import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { resolve } from "node:path";
import { spawn } from "node:child_process";

const version = "4.12.0";
const checksum = "fa3faf7581f1fa943c9e670cf57dd6ba1c5b4178f363a188a2c8bff1eb28b7e4";
const cache = resolve(".cache/vision");
const mode = process.argv.includes("--static-crt") ? "static" : "dynamic";
const prefix = resolve(cache, "install-" + mode);
const complete = resolve(prefix, "complete");
const run = (args, cwd = process.cwd()) =>
  new Promise((accept, reject) => {
    const child = spawn("cmake", args, { cwd, stdio: "inherit", windowsHide: true });
    child.on("error", reject);
    child.on("exit", (code) => (code === 0 ? accept() : reject(new Error("CMake failed"))));
  });

if (!existsSync(complete)) {
  await mkdir(cache, { recursive: true });
  const archive = resolve(cache, `opencv-${version}.zip`);
  if (!existsSync(archive)) {
    console.log("Downloading OpenCV core and image-processing sources…");
    const url = `https://github.com/opencv/opencv/archive/refs/tags/${version}.zip`;
    const response = await fetch(url);
    if (!response.ok) throw new Error(`OpenCV download failed: ${response.status}`);
    await writeFile(archive, Buffer.from(await response.arrayBuffer()));
  }
  const actual = createHash("sha256")
    .update(await readFile(archive))
    .digest("hex");
  if (actual !== checksum) throw new Error("OpenCV archive checksum mismatch");
  const source = resolve(cache, `opencv-${version}`);
  if (!existsSync(resolve(source, "CMakeLists.txt"))) {
    await run(["-E", "tar", "xf", archive], cache);
  }
  const build = resolve(cache, "build-" + mode);
  const flags = [
    "-S",
    source,
    "-B",
    build,
    "-G",
    process.platform === "win32" ? "Ninja" : "Unix Makefiles",
    "-DCMAKE_BUILD_TYPE=Release",
    `-DCMAKE_INSTALL_PREFIX=${prefix}`,
    "-DCMAKE_POLICY_DEFAULT_CMP0141=NEW",
    "-DCMAKE_MSVC_DEBUG_INFORMATION_FORMAT=Embedded",
    "-DBUILD_LIST=core,imgproc",
    "-DBUILD_SHARED_LIBS=OFF",
    "-DBUILD_TESTS=OFF",
    "-DBUILD_PERF_TESTS=OFF",
    "-DBUILD_EXAMPLES=OFF",
    "-DBUILD_opencv_apps=OFF",
    "-DBUILD_JAVA=OFF",
    "-DBUILD_opencv_python3=OFF",
    "-DOPENCV_PYTHON_SKIP_DETECTION=ON",
    "-DWITH_IPP=OFF",
    "-DWITH_ITT=OFF",
    "-DWITH_OPENCL=OFF",
    "-DWITH_TBB=OFF",
    "-DWITH_LAPACK=OFF",
    "-DWITH_EIGEN=OFF",
    "-DWITH_FFMPEG=OFF",
    "-DWITH_GSTREAMER=OFF",
    "-DWITH_V4L=OFF",
    "-DWITH_GTK=OFF",
    "-DWITH_AVFOUNDATION=OFF",
    "-DWITH_OPENEXR=OFF",
    "-DWITH_PROTOBUF=OFF",
    "-DOPENCV_GENERATE_PKGCONFIG=ON",
    "-DOPENCV_DOWNLOAD_PATH=" + cache,
    "-DBUILD_WITH_STATIC_CRT=" + (mode === "static" ? "ON" : "OFF"),
  ];
  await run(flags);
  await run(["--build", build, "--target", "install", "--parallel", "2"]);
  await writeFile(complete, version + "\n");
}
