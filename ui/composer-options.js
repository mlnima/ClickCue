import { button, el } from "./dom.js";

export const composerOptions = (items) => {
  const panels = el("div", { class: "composer-panels", hidden: true });
  const controls = [];
  const bar = el("div", { class: "composer-options", "aria-label": "Task options" });
  for (const [label, symbol, ...fields] of items) {
    const id = "composer-" + symbol;
    const panel = el("div", { id, class: "option-fields", hidden: true }, ...fields);
    const toggle = button(
      label,
      () => {
        const opening = panel.hidden;
        for (const [control, content] of controls) {
          const active = opening && content === panel;
          control.setAttribute("aria-expanded", String(active));
          content.hidden = !active;
        }
        panels.hidden = !opening;
      },
      "composer-option quiet",
      symbol,
    );
    toggle.setAttribute("aria-expanded", "false");
    toggle.setAttribute("aria-controls", id);
    controls.push([toggle, panel]);
    bar.append(toggle);
    panels.append(panel);
  }
  return [bar, panels];
};
