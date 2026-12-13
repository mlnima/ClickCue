export const el = (tag, attrs = {}, ...children) => {
  const node = document.createElement(tag);
  node.append(...children.flat().filter((x) => x !== null && x !== undefined));
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else if (k === "class") node.className = v;
    else if (["value", "checked", "disabled", "hidden"].includes(k)) node[k] = v;
    else if (v !== undefined && v !== null) node.setAttribute(k, v);
  }
  return node;
};

const paths = {
  click: "m5 3 14 9-7 1-3 7z",
  key: "M3 6h18v12H3z M6 10h1m3 0h1m3 0h1m3 0h1M7 14h10",
  agent: "M5 8h14v11H5z M12 4v4 M8 12h1m6 0h1m-6 4h4",
  workflow: "M3 3h6v6H3z M15 15h6v6h-6z M6 9v9h9 M9 6h9v9",
  record: "M3 5h18v14H3z M7 9v6l5-3z M15 9h3m-3 5h3",
  settings: "M3 6h6m4 0h8M3 12h11m4 0h3M3 18h3m4 0h11 M9 3v6m5 0v6M7 15v6",
  stop: "M6 6h12v12H6z",
  play: "m7 4 13 8-13 8z",
  mic: "M9 10V5a3 3 0 0 1 6 0v5a3 3 0 0 1-6 0z M5 10a7 7 0 0 0 14 0 M12 17v4m-3 0h6",
  target: "M3 12h5m8 0h5M12 3v5m0 8v5",
  timer: "M12 6a7 7 0 1 1-0.1 0 M10 2h4m-2 7v4l3 1",
  prompt: "M4 4h16v13H9l-5 4z M8 8h8m-8 4h5",
};
export const icon = (name) => {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  const p = document.createElementNS(ns, "path");
  p.setAttribute("d", paths[name]);
  svg.append(p);
  return svg;
};
export const note = (message) => {
  const node = document.querySelector("#notice");
  node.textContent = String(message ?? "");
  node.hidden = !message;
};
export const guarded = (fn) => async (event) => {
  try {
    await fn(event);
  } catch (e) {
    note(e instanceof Error ? e.message : e);
  }
};
export const rpc = (method, args = {}) => window.__TAURI__.core.invoke("request", { method, args });
export const button = (label, fn, cls = "", symbol) =>
  el(
    "button",
    { type: "button", class: cls, onclick: guarded(fn) },
    symbol ? icon(symbol) : null,
    label,
  );
export const field = (label, control, hint) =>
  el(
    "label",
    { class: "field" },
    el("span", {}, label),
    control,
    hint ? el("small", {}, hint) : null,
  );
export const input = (value, change, attrs = {}) =>
  el("input", { value: value ?? "", ...attrs, onchange: (e) => change(e.target.value) });
export const numeric = (value, change, attrs = {}) =>
  input(value, (v) => change(v === "" ? null : Number(v)), {
    type: "number",
    min: 0,
    step: 1,
    ...attrs,
  });
export const select = (value, items, change, placeholder = "Select…") =>
  el(
    "select",
    { value: value ?? "", onchange: guarded((e) => change(e.target.value)) },
    el("option", { value: "" }, placeholder),
    items.map(([id, name]) => el("option", { value: id }, name)),
  );
export const check = (label, value, change) =>
  el(
    "label",
    { class: "check" },
    el("input", {
      type: "checkbox",
      checked: value,
      onchange: guarded((e) => change(e.target.checked)),
    }),
    label,
  );
export const card = (title, ...contents) =>
  el("section", { class: "card" }, el("h2", {}, title), ...contents);
export const row = (...contents) => el("div", { class: "row" }, ...contents);
export const actions = (...contents) => el("div", { class: "actions" }, ...contents);
export const ctx = { settings: null, page: "click", refresh: () => {}, targets: [], status: {} };
export const persist = async (settings = ctx.settings) => {
  const options = { ...settings };
  delete options.prompts;
  delete options.layout;
  delete options.overlay;
  await rpc("save", options);
};
export const areaName = (s) => {
  if (!s) return "Choose a task area";
  if (s.type === "all") return "All displays";
  if (s.type === "browser") return "Browser";
  if (s.type === "region") return "Region · " + s.rect.width + " × " + s.rect.height;
  return (
    ctx.targets.find((t) => t.scope.type === s.type && t.scope.id === s.id)?.name ||
    "Unavailable target"
  );
};
