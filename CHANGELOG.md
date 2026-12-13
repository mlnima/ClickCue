# Changelog

## 0.2.0 — Reactive workflows

ClickCue can now wait for a visual change, take an action, and choose what happens next.
Build a workflow once, then change its inputs each time you run it.

### Build and reuse workflows

- Connect image and text checks, clicks, keystrokes, delays, and branches on a visual canvas.
  Add a watcher to handle interruptions, or connect a branch back to an earlier step to retry.
- Share an input between a typing action and a text check. For example, enter a search term
  once and use the same value to verify the result before clicking it.
- Test a match without sending input. During a run, follow the active step and see how much
  time ClickCue spends capturing the screen and checking for matches.
- Save with **Ctrl+S** or **Save**, reopen with **Load**, and export a portable copy with
  its reference images. Review saved input values before sharing a workflow.
- Press **F5** to start or stop the open workflow. **F11** remains the default emergency stop.

### See what ClickCue is doing

- Turn on the optional activity overlay to see the current job, the five most recent
  actions, and the stop shortcut without switching windows.
- Save sensitivity settings with individual Decision Agent prompts. Import or export
  a single prompt or an entire library.
- Use the expanded MCP tools to inspect a workflow target, preview matches, run a saved
  graph with temporary inputs, and review detections, timings, and decision details.

### Performance and reliability

- Windows workflows read only the part of the selected window needed for active checks.
  The next scan waits for processing to finish, and idle text recognition sleeps.
- Captured image references adapt to changes in target size and aspect ratio. Windows
  text recognition enlarges small search regions to improve readability.
- Stopping a recording releases its input listener. Leaving the editor clears cached
  previews, and failed workflow imports clean up newly staged images.
- The Decision Agent requests a fresh frame after the configured action delay on Windows.

### Upgrading from 0.1.0

Close the previous version before launching this release. ClickCue now stores its profile
in `%USERPROFILE%\.ClickCue` on Windows and `~/.ClickCue` on macOS and Linux. If the new
folder is absent, ClickCue moves the earlier profile on first launch. If both folders
exist, ClickCue uses the home folder and leaves the other copy untouched.

Older profiles receive **F5** when the workflow shortcut is missing and the key is free
in ClickCue. Change it in **Settings → Keybindings**. After importing a workflow or
restarting its target application, select the target window again.

## 0.1.0 — First desktop release

Introduced the auto clicker, key presser, input recording and replay, local visual
Decision Agent, and MCP connections for Windows, Linux, and Apple silicon macOS.
