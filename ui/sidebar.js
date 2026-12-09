import { ctx, guarded, rpc } from "./dom.js";

const sidebar = () => document.querySelector("#sidebar");
const handle = () => document.querySelector("#sidebar-resize");
const limits = () => {
  const rail = sidebar();
  const previous = rail.style.getPropertyValue("--sidebar-width");
  rail.style.removeProperty("--sidebar-width");
  const min = Math.ceil(rail.getBoundingClientRect().width);
  rail.style.setProperty("--sidebar-width", previous);
  return { min, max: Math.max(min, Math.floor(window.innerWidth - 320)) };
};
const render = (width) => {
  const { min, max } = limits();
  const value = Math.min(max, Math.max(min, width ?? min));
  sidebar().style.setProperty("--sidebar-width", value + "px");
  handle().setAttribute("aria-valuemin", min);
  handle().setAttribute("aria-valuemax", max);
  handle().setAttribute("aria-valuenow", value);
  return value;
};
export const saveSidebarWidth = async (width) => {
  const sidebarWidth = width == null ? null : Math.round(render(width));
  ctx.settings.layout = await rpc("saveLayout", { sidebarWidth });
  render(ctx.settings.layout.sidebarWidth);
  const field = document.querySelector("#sidebar-width-setting");
  if (field) field.value = ctx.settings.layout.sidebarWidth ?? "";
};
export const initSidebar = async () => {
  await document.fonts.ready;
  const saved = ctx.settings.layout?.sidebarWidth;
  const initial = render(saved);
  if (saved == null) await saveSidebarWidth(initial);
  let drag;
  handle().addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    drag = { x: event.clientX, width: sidebar().getBoundingClientRect().width };
    handle().setPointerCapture(event.pointerId);
    document.body.classList.add("resizing-sidebar");
  });
  handle().addEventListener("pointermove", (event) => {
    if (drag) render(drag.width + event.clientX - drag.x);
  });
  const finish = guarded(async () => {
    if (!drag) return;
    drag = null;
    document.body.classList.remove("resizing-sidebar");
    await saveSidebarWidth(Math.round(sidebar().getBoundingClientRect().width));
  });
  handle().addEventListener("pointerup", finish);
  handle().addEventListener("lostpointercapture", finish);
  handle().addEventListener("pointercancel", finish);
  handle().addEventListener(
    "keydown",
    guarded(async (event) => {
      const { min, max } = limits();
      const width = sidebar().getBoundingClientRect().width;
      const next = { ArrowLeft: width - 10, ArrowRight: width + 10, Home: min, End: max };
      if (!(event.key in next)) return;
      event.preventDefault();
      await saveSidebarWidth(Math.round(render(next[event.key])));
    }),
  );
  window.addEventListener("resize", () => render(ctx.settings.layout?.sidebarWidth));
};
