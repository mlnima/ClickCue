import { card, ctx, el, field, guarded, numeric, rpc } from "./dom.js";
import { saveSidebarWidth } from "./sidebar.js";

export const layoutSettings = async () => {
  const saved = await rpc("settings");
  ctx.settings.layout = saved.layout;
  const layout = saved.layout;
  const width = numeric(layout?.sidebarWidth, guarded(saveSidebarWidth), {
    id: "sidebar-width-setting",
    min: 160,
    max: 4096,
  });
  const window = layout?.window;
  const details = window
    ? [
        el("p", {}, `Size: ${window.width} × ${window.height} pixels`),
        el("p", {}, `Position: ${window.x}, ${window.y}`),
        el("p", {}, `Display: ${window.display.name ?? "Unnamed display"}`),
        el("p", {}, window.maximized ? "Maximized" : "Normal window"),
      ]
    : [el("p", {}, "No window position has been saved yet.")];
  return el(
    "div",
    { class: "stack" },
    card(
      "Sidebar",
      field("Sidebar width (px)", width),
      el("p", {}, "Drag the sidebar edge to resize it. Changes are saved automatically."),
    ),
    card(
      "Window",
      el("p", {}, "Window size, position, and display are remembered automatically."),
      ...details,
    ),
  );
};
