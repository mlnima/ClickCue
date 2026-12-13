import { modelSettings } from "./model-settings.js";
import { promptSettings } from "./prompt-settings.js";
import { layoutSettings } from "./layout-settings.js";
import { overlaySettings } from "./overlay-settings.js";
import { workflowSettings } from "./workflow-settings.js";
import { set, textField, numField } from "./settings-fields.js";
import {
  actions,
  button,
  card,
  check,
  ctx,
  el,
  field,
  input,
  note,
  persist,
  row,
  rpc,
  select,
} from "./dom.js";

let tab = "Models";
let draft;
let redraw;
const apply = async () => {
  const next = structuredClone(draft);
  await persist(next);
  ctx.settings = {
    ...next,
    prompts: ctx.settings.prompts,
    layout: ctx.settings.layout,
    overlay: ctx.settings.overlay,
  };
  note("Settings saved.");
};
const keys = () => {
  const labels = {
    click: "Auto clicker",
    key: "Key presser",
    agent: "Decision agent",
    workflow: "Workflow (optional)",
    record: "Record input",
    replay: "Replay input",
    stop: "Emergency stop",
  };
  return card(
    "Global shortcuts",
    el("p", {}, "Enter a key or a combination such as Ctrl+Shift+F8."),
    ...Object.entries(labels).map(([k, v]) => textField(v, draft.bindings, k)),
  );
};
const browser = () => {
  const b = draft.browser;
  const args = el("textarea", {
    rows: 3,
    value: b.extraArgs.join("\n"),
    onchange: (e) => {
      b.extraArgs = e.target.value.split("\n").filter((v) => v.trim());
    },
  });
  return el(
    "div",
    { class: "stack" },
    card(
      "Chromium",
      textField("Executable path", b, "executablePath", {
        placeholder: "Detect or download Chromium",
      }),
      textField("User data directory", b, "userDataDir", {
        placeholder: "ClickCue browser profile",
      }),
      row(
        textField("Profile directory", b, "profileDirectory"),
        field(
          "Profile mode",
          select(
            b.profileMode,
            [
              ["direct", "Direct"],
              ["isolated", "Isolated"],
            ],
            set(b, "profileMode"),
          ),
        ),
      ),
      textField("CDP endpoint", b, "cdpEndpoint", { placeholder: "http://127.0.0.1:9222" }),
      check("Run headless", b.headless, set(b, "headless")),
    ),
    card(
      "Browser session",
      row(
        numField("Viewport width", b.viewport, "width"),
        numField("Viewport height", b.viewport, "height"),
      ),
      row(
        numField("Startup timeout (ms)", b, "timeoutMs"),
        numField("Action timeout (ms)", b, "actionTimeoutMs"),
      ),
      field("Extra launch arguments (one per line)", args),
    ),
  );
};
const mcp = async () => {
  const m = draft.mcp;
  const snippets = await rpc("snippets");
  const panels = Object.entries(snippets).map(([k, v]) => {
    const text = JSON.stringify(v, null, 2);
    return el(
      "details",
      {},
      el("summary", {}, k.toUpperCase() + " client configuration"),
      el("pre", {}, text),
      button("Copy JSON", async () => {
        await navigator.clipboard.writeText(text);
        note("Configuration copied.");
      }),
    );
  });
  const key = input(m.authKey, set(m, "authKey"), { type: "password", autocomplete: "off" });
  return el(
    "div",
    { class: "stack" },
    card(
      "Agent connections",
      check("Enable STDIO", m.stdio, set(m, "stdio")),
      check("Enable HTTPS", m.https, set(m, "https")),
      row(
        textField("Bind IP address", m, "host", { placeholder: "0.0.0.0" }),
        numField("Port", m, "port", { min: 1, max: 65535, placeholder: "8443" }),
      ),
      row(
        field("Authentication key", key),
        button("Generate key", () => {
          m.authKey = crypto.randomUUID().replaceAll("-", "");
          key.value = m.authKey;
        }),
      ),
      textField("Certificate PEM path", m, "certPath", {
        placeholder: "Generate a local certificate",
      }),
      textField("Private key PEM path", m, "keyPath", { placeholder: "Use generated key" }),
    ),
    card(
      "Client configuration",
      el("p", {}, "Apply settings to update these connection details."),
      panels,
    ),
  );
};
const renderers = {
  Layout: layoutSettings,
  Overlay: overlaySettings,
  Workflows: () => workflowSettings(draft),
  Models: () => modelSettings(draft, redraw, apply),
  Keybindings: keys,
  Browser: browser,
  MCP: mcp,
  Prompts: promptSettings,
};
export const refreshModels = () => {
  if (tab === "Models") return redraw();
};
export const settings = async () => {
  draft = structuredClone(ctx.settings);
  const tabs = el("div", { class: "tabs", "aria-label": "Settings sections" });
  const area = el("div");
  const applyBar = actions(
    button(
      "Apply settings",
      async () => {
        await apply();
        await redraw();
      },
      "primary",
    ),
  );
  redraw = async () => {
    const section = tab;
    applyBar.hidden = ["Prompts", "Layout", "Overlay"].includes(section);
    tabs.replaceChildren(
      ...Object.keys(renderers).map((name) => {
        const b = button(
          name,
          async () => {
            tab = name;
            await redraw();
          },
          name === tab ? "selected" : "",
        );
        b.setAttribute("aria-pressed", String(name === tab));
        return b;
      }),
    );
    const content = await renderers[section]();
    if (section === tab) area.replaceChildren(content);
  };
  await redraw();
  return el("div", { class: "stack" }, tabs, area, applyBar);
};
