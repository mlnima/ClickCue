import { el, icon } from "./dom.js";

const jobs = {
  agent: "Decision agent",
  click: "Auto clicker",
  key: "Key presser",
  replay: "Input replay",
  decisionReplay: "Decision replay",
  record: "Recording input",
  download: "Downloading model",
  mcp: "Connected agent",
};
const phases = {
  idle: "Ready",
  running: "Running",
  stopping: "Stopping",
  complete: "Complete",
  stopped: "Stopped",
  failed: "Needs attention",
};

export const activityPanel = () => {
  const badge = el("span", { class: "overlay-badge" }, "Starting");
  const title = el("h1", { class: "overlay-title" }, "ClickCue activity");
  const detail = el("p", { class: "overlay-detail" }, "Connecting to ClickCue…");
  const count = el("span", { class: "overlay-count" });
  const list = el("ol", { class: "overlay-actions", "aria-label": "Latest completed actions" });
  const empty = el("p", { class: "overlay-empty" }, "Completed actions will appear here.");
  const stop = el("span", { class: "overlay-stop" });
  const element = el(
    "section",
    { class: "activity-overlay", "aria-label": "ClickCue activity" },
    el(
      "div",
      { class: "overlay-heading" },
      el("span", { class: "overlay-brand" }, icon("agent"), "ClickCue"),
      badge,
    ),
    el("div", { class: "overlay-status", role: "status" }, title, detail),
    el("div", { class: "overlay-section" }, el("span", {}, "Latest actions"), count),
    list,
    empty,
    el("div", { class: "overlay-footer" }, el("span", {}, "Activity overlay"), stop),
  );
  let signature;
  const render = (data) => {
    const next = JSON.stringify(data);
    if (signature === next) return;
    signature = next;
    const { status, actions } = data;
    const phase = status.phase;
    element.dataset.phase = phase;
    element.style.opacity = String(data.opacity);
    badge.textContent = phases[phase] ?? phase;
    title.textContent = status.job ? (jobs[status.job] ?? status.job) : phases[phase];
    const download = status.download;
    let message =
      status.message || (status.job ? "Task in progress" : "Waiting for your next task");
    if (phase === "running" && data.pending) message = data.pending;
    if (download) message = `${download[0]} · ${Math.round(download[1])}%`;
    if (data.error) message = data.error;
    detail.textContent = message;
    count.textContent = `${actions.length} / 5`;
    empty.hidden = actions.length > 0;
    list.hidden = actions.length === 0;
    list.replaceChildren(
      ...actions.map((entry) => {
        const time = new Date(entry.time);
        return el(
          "li",
          {},
          el("span", { class: "overlay-action-mark", "aria-hidden": "true" }, "✓"),
          el("span", { class: "overlay-action-label" }, entry.label),
          el(
            "time",
            { datetime: time.toISOString() },
            time.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" }),
          ),
        );
      }),
    );
    stop.replaceChildren(...(data.stopKey ? [el("kbd", {}, data.stopKey), " Stop all"] : []));
  };
  const disconnected = () => {
    element.dataset.phase = "failed";
    badge.textContent = "Disconnected";
    title.textContent = "Updates unavailable";
    detail.textContent = "Reconnecting to ClickCue…";
    signature = undefined;
  };
  return { element, render, disconnected };
};
