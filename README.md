# ClickCue

ClickCue is a desktop auto clicker, key presser, input recorder, and local visual decision agent.
The manual tools work without an AI model. The decision agent observes a selected screen or
application and chooses mouse and keyboard actions from the available controls.

## Download

Download the application for your platform from [GitHub Releases](https://github.com/mlnima/ClickCue/releases/latest).

| Platform            | Download                                                                                                 | Requirements                                                |
| ------------------- | -------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------- |
| Windows x64         | [ClickCue.exe](https://github.com/mlnima/ClickCue/releases/latest/download/ClickCue-windows-x64.exe)     | Windows 10/11 and Microsoft Edge WebView2 Runtime           |
| Linux x64           | [ClickCue executable](https://github.com/mlnima/ClickCue/releases/latest/download/ClickCue-linux-x86_64) | Ubuntu 24.04 or compatible distribution, X11, WebKitGTK 4.1 |
| macOS Apple silicon | [ClickCue.app ZIP](https://github.com/mlnima/ClickCue/releases/latest/download/ClickCue-macos-arm64.zip) | macOS 14 or newer                                           |

The downloads contain the runnable application, not the development workspace. Models are
downloaded separately when needed. Rust, Node.js, and Python are not required to run ClickCue.

**Windows:** download and open the `.exe`. If WebView2 is missing, install Microsoft's
[Evergreen WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).
The executable includes its C/C++ runtime and does not require adjacent runtime DLLs.
The current Windows download is not digitally signed.

**Linux:** install the runtime libraries, make the downloaded file executable, and launch it:

```sh
sudo apt install libwebkit2gtk-4.1-0 libgtk-3-0 libxtst6 libxkbcommon-x11-0 \
  libpipewire-0.3-0 libgbm1 libxcb-randr0
chmod +x ClickCue-linux-x86_64
./ClickCue-linux-x86_64
```

Use an X11 session. Wayland input restrictions prevent the same automation behavior.
This compact Linux download uses system libraries instead of bundling another browser engine.

**macOS:** extract the ZIP, move `ClickCue.app` to Applications, and open it. The app bundle
contains its native MLX helper and required resources. Grant Accessibility for input and
Screen Recording for screenshots. Microphone permission is only needed for dictation.
The current macOS package is ad-hoc signed, not Apple-notarized; Gatekeeper may require
approval in **System Settings → Privacy & Security** after the first launch attempt.

## Tools and shortcuts

| Tool           | Default shortcut | What it does                                                                   |
| -------------- | ---------------- | ------------------------------------------------------------------------------ |
| Auto clicker   | F6               | Repeat single, double, or triple clicks at the cursor or a chosen position.    |
| Key presser    | F7               | Repeat a key or physical scan code with configurable timing and hold duration. |
| Decision agent | F8               | Run the task in the current prompt against the selected target.                |
| Record input   | F9               | Record mouse and keyboard input outside ClickCue. Press again to finish.       |
| Replay input   | F10              | Replay the saved input sequence.                                               |
| **Stop all**   | **F11**          | Cancel the active operation and release held controls.                         |

**Stop all** is also available in the sidebar above Settings. Change shortcuts under
**Settings → Keybindings**. A registered emergency shortcut is required before input jobs
start. Holds are limited to 60 seconds and are released on cancellation or target failure.

The sidebar can be resized by dragging its right edge or focusing that edge and pressing
the arrow keys. Its width is saved under **Settings → Layout**. ClickCue also remembers
window size, position, display, and maximized state. The first launch uses a 16:9 window
fitted to the display.

## Using the decision agent

1. Select the task area: an application, a display, a drawn region, all displays, or a browser.
2. Describe the task and the visible conditions that determine each action.
3. For a new browser session, include an HTTP(S) starting URL.
4. Select **Run task** and follow the decisions in Task activity. Expand a step for details.

The agent captures a fresh screenshot after each action. It uses a local vision decision
model, checks pointer targets, and verifies a proposed completion against the task.
AI decisions can still be wrong; monitor the first run of a task and keep Stop all available.

**Timing & retries** controls retry limits and the delay before the next observation.
**Prompts** contains saved templates, managed under **Settings → Prompts**.
**Recording** optionally saves decisions for inspection and replay on the original target.
The microphone button transcribes a short spoken prompt locally; the text remains editable.

Keyboard input requires an application, browser, or all-displays target. A drawn region
supports pointer actions. A missing target or changed target geometry interrupts an action.
Some games and applications reject synthetic input. Platform permissions and application
input restrictions still apply.

## Models and browser settings

The default decision model is LiquidAI d1-Omni-2B GGUF, prepared as Q4_0 weights with a matching
vision projector. Model files and inference runtimes download on demand with progress and
cancellation. Their disk usage is separate from the small application download.

Under **Settings → Models**, manage repositories, select a model, set its context window,
choose CPU or a detected GPU, and remove downloaded models. Supported integrations include
GGUF, the d1-omni-600M ONNX graphs, and supported MLX decision checkpoints on Apple silicon.
An arbitrary vision model is not necessarily compatible with the decision protocol.

**Settings → Browser** controls Chromium selection, profiles, headless mode, viewport,
timeouts, and launch arguments. Each task uses its own tab. Direct profile mode uses the
configured profile; isolated mode uses a temporary profile.

## Local data

Settings, saved prompts, recordings, downloaded models, and managed runtimes are stored
outside the application directory:

| Platform | Data directory                                                  |
| -------- | --------------------------------------------------------------- |
| Windows  | `%LOCALAPPDATA%\.ClickCue`                                      |
| macOS    | `~/Library/Application Support/.ClickCue`                       |
| Linux    | `$XDG_DATA_HOME/.ClickCue`, normally `~/.local/share/.ClickCue` |

Settings are stored in `settings.json`. A previously configured custom model directory
continues to be respected. Application downloads contain no personal settings, profiles,
recordings, model weights, or development artifacts.

## MCP connections

Select a task area, then configure **Settings → MCP** to enable STDIO, HTTPS, or both.
Apply the settings and copy the generated client configuration into your MCP client.
Both transports share the application's job controller and Stop all control.

HTTPS requires a bind address, port, authentication key, and certificate. You can provide
PEM files or let ClickCue generate a local certificate. Trust that certificate in your client;
its hostname must match the address used to connect. Keep authentication keys private.

## Build from source

Use stable Rust. Windows requires the MSVC C++ build tools, Windows SDK, CMake, and WebView2.
Linux requires the WebKitGTK, GTK, XTest, XKB/XCB, PipeWire, GBM, Clang, and CMake development
packages listed in the [desktop workflow](.github/workflows/desktop.yml).
Apple silicon requires Xcode 26.5, Swift 6.3, the Metal toolchain, and CMake for the MLX helper.

For development, run `Run.bat` on Windows or `./run.sh` on Linux/macOS.
For optimized production builds, run:

```powershell
# Windows
./scripts/release.ps1
```

```sh
# Linux or macOS
sh scripts/release.sh
```

Production downloads are written to `target/packages`. The rest of `target` contains
compiler output and caches; it is not a distributable application.
The release profile removes symbols and uses link-time optimization while retaining
panic unwinding for the application's cleanup handlers.
