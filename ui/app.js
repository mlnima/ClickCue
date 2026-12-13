import { cancelMic } from "./microphone.js";
import { button, ctx, el, guarded, note, rpc } from "./dom.js";
import { agent, runDraft } from "./agent.js";
import { recordings } from "./recordings.js";
import { refreshModels, settings } from "./settings.js";
import { tool } from "./tools.js";
import { initSidebar } from "./sidebar.js";
import { workflow } from "./workflow.js";
import { runWorkflowDraft } from "./workflow-session.js";

const titles = {
  click: "Auto clicker",
  key: "Key presser",
  agent: "Decision agent",
  workflow: "Workflows",
  record: "Record & replay",
  settings: "Settings",
};
const q = (id) => document.getElementById(id);
let shownBindings;
const sidebar = (job) => {
  shownBindings = ctx.settings.bindings;
  for (const nav of document.querySelectorAll("nav button")) {
    const id = nav.dataset.page;
    const keys = id === "record" ? ["record", "replay"] : [id];
    const bindings = keys.map((key) => ctx.settings.bindings[key]).filter(Boolean);
    const suffix = bindings.length ? " (" + bindings.join(" / ") + ")" : "";
    const title = titles[id] + suffix;
    const binding = nav.querySelector("small");
    if (binding.textContent !== suffix) binding.textContent = suffix;
    const running =
      keys.includes(job) ||
      (id === "agent" && job === "decisionReplay") ||
      (id === "workflow" && job === "workflow test") ||
      (id === "settings" && ["download", "delete model", "detect devices"].includes(job));
    nav.classList.toggle("running", running);
    nav.title = title + (running ? " · Running" : "");
    nav.setAttribute("aria-description", nav.title);
  }
};
let navigation = 0;
let chat;
const open = async (id) => {
  cancelMic();
  if (ctx.page !== id) note("");
  const version = ++navigation;
  ctx.page = id;
  let nextChat;
  let view;
  if (id === "agent") {
    nextChat = await agent();
    view = nextChat.element;
  } else if (id === "workflow") {
    nextChat = await workflow();
    view = nextChat.element;
  } else if (id === "settings") view = await settings();
  else if (id === "record") view = await recordings();
  else view = tool(id);
  if (version !== navigation) {
    nextChat?.dispose?.();
    return;
  }
  chat?.dispose?.();
  chat = nextChat;
  q("title").textContent = titles[id];
  q("workspace")
    .closest("main")
    .classList.toggle("agent-page", id === "agent");
  q("workspace")
    .closest("main")
    .classList.toggle("workflow-page", id === "workflow");
  q("workspace").replaceChildren(view);
  for (const nav of document.querySelectorAll("nav button")) {
    nav.classList.toggle("active", nav.dataset.page === id);
    nav.setAttribute("aria-current", nav.dataset.page === id ? "page" : "false");
  }
  await chat?.refresh();
};
const refreshTargetView = () => {
  if (["agent", "workflow"].includes(ctx.page) && chat) return chat.targets();
  return open(ctx.page);
};
ctx.refresh = async () => {
  ctx.settings = await rpc("settings");
  try {
    ctx.targets = await rpc("targets");
  } catch (e) {
    note(e);
    ctx.targets = [];
  }
  sidebar(ctx.status.job);
  await refreshTargetView();
};
const poll = async () => {
  const status = await rpc("status");
  const active = status.job;
  const last = ctx.status;
  ctx.status = status;
  if (last.job !== active || shownBindings !== ctx.settings.bindings) sidebar(active);
  const text = [
    active ? active + " running" : "Idle",
    status.count ? String(status.count) + " completed" : "",
    status.message,
  ]
    .filter(Boolean)
    .join(" · ");
  if (q("status").textContent !== text) q("status").textContent = text;
  q("status").classList.toggle("running", !!active);
  const modal = q("download");
  if (status.download) {
    const [file, percent] = status.download;
    q("download-title").textContent =
      active === "download" ? "Downloading model" : "Preparing task";
    q("file").textContent = file;
    q("progress").value = percent;
    q("percent").textContent = percent.toFixed(1) + "%";
    if (!modal.open) {
      modal.showModal();
      q("cancel").focus();
      await rpc("focusDownload");
    }
  } else if (modal.open) modal.close();
  if (["agent", "workflow"].includes(ctx.page)) await chat?.refresh();
  if (last.job === "record" && !active && ctx.page === "record") await open("record");
  if (
    last.job &&
    !active &&
    ctx.page === "settings" &&
    ["download", "delete model"].includes(last.job)
  ) {
    await refreshModels();
  }
};
const init = async () => {
  for (const [id, title] of Object.entries(titles)) {
    const label = el("span", { class: "nav-label" }, el("span", {}, title), el("small"));
    const nav = button(label, () => open(id), "nav", id);
    nav.dataset.page = id;
    nav.title = title;
    nav.setAttribute("aria-label", title);
    q(id === "settings" ? "preferences" : "tools").append(nav);
  }
  const stop = button(
    "Stop all",
    () => {
      cancelMic();
      return rpc("stop");
    },
    "stop",
    "stop",
  );
  q("safety").append(stop);
  q("cancel").addEventListener(
    "click",
    guarded(() => rpc("stop")),
  );
  q("download").addEventListener(
    "cancel",
    guarded((ev) => {
      ev.preventDefault();
      return rpc("stop");
    }),
  );
  await ctx.refresh();
  await window.__TAURI__.webviewWindow.getCurrentWebviewWindow().listen(
    "agent-shortcut",
    guarded(() => (ctx.page === "agent" && chat ? chat.shortcut() : runDraft())),
  );
  stop.append(el("kbd", { id: "stop-key" }, ctx.settings.bindings.stop));
  await window.__TAURI__.webviewWindow
    .getCurrentWebviewWindow()
    .listen("workflow-shortcut", guarded(runWorkflowDraft));
  sidebar(ctx.status.job);
  await initSidebar();
  const tick = async () => {
    try {
      await poll();
      q("stop-key").textContent = ctx.settings.bindings.stop;
    } catch (e) {
      note(e);
    } finally {
      setTimeout(tick, ctx.status.job ? 220 : 650);
    }
  };
  tick();
};
window.addEventListener(
  "focus",
  guarded(async () => {
    const saved = await rpc("settings");
    if (!ctx.settings || ctx.page === "settings") return;
    const changed =
      JSON.stringify(saved.scope) !== JSON.stringify(ctx.settings.scope) ||
      JSON.stringify(saved.click.point) !== JSON.stringify(ctx.settings.click.point);
    if (changed) {
      ctx.settings = saved;
      await refreshTargetView();
    }
  }),
);
guarded(init)();
