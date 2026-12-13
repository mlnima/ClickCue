# ClickCue

ClickCue includes an auto clicker, key presser, input recorder, reactive visual workflows,
and a local visual decision agent.
The manual tools work without an AI model. The decision agent observes a selected screen or
application and chooses mouse and keyboard actions from the available controls.

## Download

Download the application for your platform from [GitHub Releases](https://github.com/mlnima/ClickCue/releases/latest).
See the [changelog](CHANGELOG.md) for new features and upgrade notes.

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
| Workflows      | F5               | Run or stop the workflow open in the visual editor.                            |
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

## Activity overlay

Enable **Settings → Overlay → Show activity overlay** to see live status and the five most
recent completed actions above other applications. Choose a display, position, edge spacing,
and transparency there. Changes save immediately, including while a task is running. The
overlay starts disabled and shows the configured Stop all shortcut. Missing settings are
initialized and saved: top right, 12% transparency, and 20 px edge spacing. Existing values,
including 0% transparency, are preserved.

The overlay is a separate, click-through ClickCue window that does not take keyboard focus.
It does not inject into other processes, hook their graphics, or modify their memory. On
Windows it applies and checks capture exclusion before showing its own window. Desktop
screenshots check that exclusion before and after capture; a failed check hides the overlay
and stops the screenshot from reaching the model. The overlay refreshes its topmost position
without activating itself or changing the target application.

Windowed, borderless fullscreen, and Windows-optimized fullscreen allow desktop overlays.
True exclusive fullscreen cannot be guaranteed without intercepting the game's rendering.
Windows capture exclusion covers supported capture APIs, not every possible program or
capture method. It does not conceal ClickCue's process or guarantee anti-cheat compatibility.

## Using the decision agent

The Decision Agent interprets images only through its configured decision model. OCR and
OpenCV are confined to the separate Reactive Workflow tool.

## Reactive workflows

Open **Workflows** in the sidebar to see your library. Workflows run locally
without the Decision Agent. All plans and reference images are saved under the
user's home directory in `.ClickCue/workflows`, outside the source checkout.

1. Open a saved workflow or choose **New workflow**. The canvas begins with **Start**.
   Choose a target window, display, all displays, or a selected screen region in the toolbar.
   Typing and key actions require an application window or all displays.
2. Choose **Add node → Image match** or **Text match**. Select the node to see its settings.
   Capture a reference or choose a PNG/JPEG; replace it at any time. Text nodes find a word
   or phrase. **Search area** limits recognition to a rectangle for better speed and accuracy.
   **Match options** contains similarity, image scales, stability, and case sensitivity.
3. Drag an output dot to an input dot, or click the output then the input. **Match** and
   **No match** are separate paths. Connect any output back to an earlier node, including
   **Start**, to loop. Choose **On match → Click the match** or **Click and type** to act on
   the detected position. **Check now** branches immediately; **Wait for a match** waits
   until a match or its timeout. Unconnected normal outputs end the run; an unconnected
   timeout stops with an error.
4. Add click, typing, key, movement, scroll, drag, **Delay**, or **Finish** nodes as needed.
   Each node can have its own delay. Relative movement requires the all-displays target.
   **Watch for image/text** nodes detect interruptions during other nodes and delays.
   Their priority selects the first matching watcher; they rearm after an observed disappearance.
   An interruption releases held controls and follows its connection rather than resuming
   the abandoned node. Connect its handler back into the main flow to resume at a chosen point.
5. Changes save automatically. Drag nodes to organize them, drag the background to pan,
   scroll to zoom, and use **Fit** to see the graph. Undo/redo also supports Ctrl+Z/Ctrl+Shift+Z.
   Select a node or wire and press Delete to remove it. Start cannot be deleted.
   Rename, arrange, export, and delete are in the **···** menu, not permanent forms.
6. **Test this match** checks the selected condition without input. **Run** starts the graph
   and becomes **Stop** while active. The current node is highlighted; the bottom bar shows
   the actual state and timings. The global **Stop all** shortcut remains available.

Typing nodes show their text directly on the canvas. For a value shared across nodes or changed
before each run, choose **Inputs → Add input**, name it, and select it as the typing node's
**Text source**. Its field appears above the canvas and on each connected typing node.
Required inputs must have a value before **Run** starts. Values remain text, including leading
zeros. **Replace existing text** clicks the input, selects its contents, clears it, and types
the supplied value. Leave that option off to keep the target's existing insertion behavior.
For a text match, **Search using input** binds the same value to recognition.
Captured templates store their original target size. At runtime, image scales adapt to the
current dimensions. Matching includes proportional and centered layouts when the aspect
ratio changes. Choose the target again after reopening a window or changing its geometry.

**Export workflow** saves a `.clickcue.json` file in the operating system's Downloads folder.
Change the folder under **Settings → Workflows → Export folder** and apply settings; clearing
the setting uses Downloads again. The export notification shows the saved file's full path.
Repeated exports get numbered filenames so existing files are preserved. Each file includes
the graph, node positions, timing, input definitions and values, and embedded reference images.
**Import** in the library adds an independent copy without
overwriting an existing workflow. Choose the target again after import; window IDs do not
travel with the file. Text to type is included, so inspect it before sharing an export.
Existing saved workflows open on the canvas with their original executable connections.

Use **Save** or Ctrl+S to flush edits immediately. **Load** returns to the saved library.
New and older profiles without a workflow binding get **F5** if the key is free in the
configuration. Customize or clear it in **Settings → Keybindings**. The shortcut saves and runs
the selected draft, and pressing it again stops the running workflow.

The image interval controls the minimum time between checks, not a guaranteed reaction time.
Every step's delay is a minimum; recognition, frame arrival, and scheduling can extend it.
The observer stays active during delays. OCR runs independently of image matching and only
reuses a text result when the relevant pixels remain unchanged. Pending recognition does not
count as an absent condition. A check waits for a valid observation; a wait node can take its
configured timeout branch. Target changes and invalid input modes stop the affected run.

Windows workflows retain a native capture session. Decision Agent snapshots retain their
existing fresh-capture behavior. The activity panel reports actual capture and detection
durations, including separate OCR timings; these are not promises of a universal 1 ms response.

Image matching uses statically linked [OpenCV 4.12](https://docs.opencv.org/4.12.0/).
Windows uses the native [Windows OCR engine](https://learn.microsoft.com/en-us/uwp/api/windows.media.ocr.ocrengine).
macOS and Linux use [Ocrs](https://github.com/robertknight/ocrs) and RTen in-process, with verified
model downloads on the first text workflow or condition test. No Python or external OCR executable
is needed at runtime. Development launchers prepare the required OpenCV libraries; the first
setup takes longer. Windows also prepares Clang when it is not installed. These build tools
stay in the ignored development cache and are not shipped with ClickCue.

## Decision Agent setup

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

### Sensitivity and saved prompts

The **Sensitivity** button is always visible below the Decision agent prompt, beneath the
options menu. It opens the same controls available for each template in **Settings → Prompts**.
Drag a horizontal slider or enter a number on its right. Both controls use a 0–100 scale and
stay synchronized, including zero and fractional values. A blank number means the labelled
default is in use; the slider still shows that default's actual position. **Use default**
clears an override. **Apply values** applies the dialog changes; Cancel discards them.

| Control                                    | Default | Effect                                                                      |
| ------------------------------------------ | ------: | --------------------------------------------------------------------------- |
| Target score lead                          |      18 | Minimum lead over the next most likely click target, in percentage points.  |
| Separate control score lead                |       6 | Minimum lead when distinguishing a result from the previously filled field. |
| Target confidence for direct acceptance    |      85 | Lower scores require a closer view before accepting the click.              |
| Placement confidence for direct acceptance |      55 | Lower scores require a closer view of the point inside the control.         |
| Cue confidence                             |      60 | Minimum confidence that a visual key cue is active or inactive.             |
| Key confidence                             |      20 | Minimum confidence in the key identified from the cue.                      |
| Key score lead                             |       7 | Minimum lead over the next most likely key, in percentage points.           |

These are model-score thresholds, not a guarantee of accuracy. Higher leads reject more
ambiguous choices. Higher direct-acceptance thresholds can cause more close-view checks.
The dialog does not change screenshot resolution or add confirmation steps.

Open **Prompts** to select a template. The first entry is **no prompt selected**. With that
entry selected and nonempty task text, **Save as new prompt** saves the text and current
sensitivity under a name. Selecting a saved template loads both. Changing its text or
sensitivity reveals **Update prompt**. Changes to the current draft do not overwrite a
saved template until you select that button. Selecting **no prompt selected** keeps your
current draft so you can save a separate template.

In **Settings → Prompts**, each prompt has its own **Sensitivity**, **Import JSON**, and
**Export JSON** controls. Applying sensitivity from a library row saves it immediately.
When editing a template, **Save prompt** saves its name, text, and sensitivity together.
**Import prompts** adds a whole library; **Export all prompts** exports the current library.
Export offers a JSON download and copyable text. Import accepts a file or pasted JSON.
Single-prompt import loads the editor for review before saving. Library import appends
templates and adds numbered suffixes to duplicate names; it does not overwrite existing ones.

Single and multiple exports use the same versioned format. Unlike the UI's 0–100 scale,
JSON sensitivity values are fractions from 0 to 1. Omitted keys use the documented defaults:

```json
{
  "version": 1,
  "prompts": [
    {
      "name": "My task",
      "text": "Select the control described in this task.",
      "sensitivity": {
        "clickTargetMargin": 0.18,
        "clickFieldMargin": 0.06,
        "clickTargetConfidence": 0.85,
        "clickPlacementConfidence": 0.55,
        "cueConfidence": 0.6,
        "keyConfidence": 0.2,
        "keyMargin": 0.07
      }
    }
  ]
}
```

Import rejects unsupported versions, invalid sensitivity values, empty templates, and files
larger than 16 MB. A failed import leaves the existing library intact. Prompt text is limited
to 16,000 UTF-8 bytes. Share only templates whose contents you intend to disclose.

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

| Platform | Data directory |
| -------- | -------------- |
| Windows  | `%USERPROFILE%\.ClickCue` |
| macOS    | `~/.ClickCue` |
| Linux    | `~/.ClickCue` |

On first launch with no home profile, ClickCue moves the earlier local data folder
into the home directory. It never merges two existing profiles.

Settings are stored in `settings.json`. A previously configured custom model directory
continues to be respected. Application downloads contain no personal settings, profiles,
recordings, model weights, or development artifacts.

## MCP connections

Select a task area, then configure **Settings → MCP** to enable STDIO, HTTPS, or both.
Apply the settings and copy the generated client configuration into your MCP client.
Both transports share the application's job controller and Stop all control.

- Use `clickcue_observe` before each `clickcue_act` on the selected agent target.
  `clickcue_run_agent` starts a task and `clickcue_decision_details` reads its trace.
  `clickcue_run_tool` supports decision replay and configured click, key and input replay.
  Global input requires **All displays**.
- Use `clickcue_workflow_list` to find the workflow ID and `clickcue_workflow_get` to load it.
  `clickcue_workflow_observe` returns the saved workflow target as a screenshot and bounds,
  including during a run. It does not authorize direct input.
- The other `clickcue_workflow_` tools provide defaults, save, validate, image inspection,
  reference capture, preview, run, import, export and deletion by ID and exact name.
  Preview checks matches without sending input. Preview and run accept temporary text values
  keyed by input UUID. Save keeps the existing scope or uses the selected agent target.
  The MCP request limit is 256 KiB. Use the library UI for larger imports.
- Poll `clickcue_status` for current job, recent actions, detections, timings, and workflow
  events. Use `clickcue_stop` to cancel and release the session.
- Enable MCP only for trusted clients. Connected agents can see saved workflows and their
  targets, change the library, and run workflows.

HTTPS requires a bind address, port, authentication key, and certificate. You can provide
PEM files or let ClickCue generate a local certificate. Trust that certificate in your client;
its hostname must match the address used to connect. Keep authentication keys private.

## Build from source

Use stable Rust. Windows requires the MSVC C++ build tools, Windows SDK, CMake, Ninja, and WebView2.
Linux requires the WebKitGTK, GTK, XTest, XKB/XCB, PipeWire, GBM, Clang, and CMake development
packages listed in the [desktop workflow](.github/workflows/desktop.yml).
Apple silicon requires Xcode 26.5, Swift 6.3, the Metal toolchain, and CMake for the MLX helper.

Clone the repository and install the locked frontend development tools with a current Node.js:

```sh
git clone https://github.com/mlnima/ClickCue.git
cd ClickCue
npm ci
```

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

### Development checks

On Windows, prepare the MSVC and libclang environment in the same PowerShell session before
running Cargo directly:

```powershell
. ./scripts/dev.ps1 -PrepareOnly
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

On Linux/macOS, first run `. ./scripts/vision-env.sh` from the checkout to prepare OpenCV,
then run the same Cargo checks after installing the native build prerequisites.
Frontend and repository checks are:

```sh
npm run format
npm run lint
npm run size
```

`size` checks physical file length and line width independently of formatting.

For UI checks, a debug build accepts `CLICKCUE_DEV_PROFILE`, containing 1–48 letters, digits,
or hyphens. It stores settings under the normal data directory's `development/<name>` folder
and gives Tauri a separate application identifier and WebView data directory. Release builds
ignore this variable. Use a fresh profile for each repeatable UI run. Do not select personal
browser profiles, run automation on live applications, or run game tests from this harness.

Keep settings, model weights, recordings, credentials, caches, and test output outside commits.
Before sharing changes, inspect `git status --short`, `git diff --check`, and the actual diff.
Published release files should be built from their corresponding source commit. A local
build or passing check does not publish or update the GitHub release.
