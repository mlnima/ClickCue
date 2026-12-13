import { card, check, ctx, el, field, guarded, numeric, row, rpc, select } from "./dom.js";
import { activityPanel } from "./overlay-view.js";

const positions = [
  ["topLeft", "Top left"],
  ["topCenter", "Top center"],
  ["topRight", "Top right"],
  ["centerLeft", "Center left"],
  ["center", "Center"],
  ["centerRight", "Center right"],
  ["bottomLeft", "Bottom left"],
  ["bottomCenter", "Bottom center"],
  ["bottomRight", "Bottom right"],
];

export const overlaySettings = async () => {
  const [settings, options] = await Promise.all([rpc("settings"), rpc("overlayOptions")]);
  ctx.settings.overlay = settings.overlay;
  const controls = el("fieldset", { class: "dialog-fields" });
  const error = el("p", { role: "alert", hidden: true });
  const saved = el("p", { role: "status" });
  const preview = activityPanel();
  const save = async (key, value) => {
    controls.disabled = true;
    error.hidden = true;
    saved.textContent = "";
    try {
      const next = await rpc("saveOverlay", { ...ctx.settings.overlay, [key]: value });
      ctx.settings.overlay = next;
      saved.textContent = "Overlay settings saved.";
    } catch (e) {
      error.textContent = String(e);
      error.hidden = false;
    } finally {
      controls.disabled = false;
      render();
    }
  };
  const render = () => {
    const value = ctx.settings.overlay;
    const enabled = check("Show activity overlay", value.enabled === true, (next) =>
      save("enabled", next),
    );
    enabled.querySelector("input").indeterminate = value.enabled == null;
    const defaultPosition = positions.find(([id]) => id === options.defaults.position)?.[1];
    const displays = options.displays.map((display, index) => [
      JSON.stringify(display),
      display.name || `Display ${index + 1}`,
    ]);
    const selected = value.display ? JSON.stringify(value.display) : "";
    if (selected && !displays.some(([id]) => id === selected)) {
      displays.push([selected, `${value.display.name ?? "Saved display"} (unavailable)`]);
    }
    const range = el("input", {
      type: "range",
      min: 0,
      max: 100,
      step: 1,
      value: value.transparency ?? 0,
      "aria-label": "Overlay transparency",
      "aria-valuetext":
        value.transparency === null
          ? `Not set; default ${options.defaults.transparency} percent`
          : `${value.transparency} percent`,
    });
    const number = numeric(
      value.transparency,
      guarded((next) => save("transparency", next)),
      {
        max: 100,
        placeholder: String(options.defaults.transparency),
        "aria-label": "Overlay transparency percent",
      },
    );
    const opacity = el("div", { class: "overlay-opacity" }, range, number);
    opacity.classList.toggle("is-default", value.transparency == null);
    range.addEventListener("input", () => {
      number.value = range.value;
      opacity.classList.remove("is-default");
      range.setAttribute("aria-valuetext", `${range.value} percent`);
    });
    range.addEventListener(
      "change",
      guarded(() => save("transparency", Number(range.value))),
    );
    controls.replaceChildren(
      enabled,
      row(
        field(
          "Display",
          select(
            selected,
            displays,
            (next) => save("display", next ? JSON.parse(next) : null),
            "Follow ClickCue window",
          ),
        ),
        field(
          "Position",
          select(
            value.position,
            positions,
            (next) => save("position", next || null),
            `Default (${defaultPosition})`,
          ),
        ),
      ),
      field(
        "Transparency (%)",
        opacity,
        "0 is solid; 100 is invisible. Clear the number to use the default.",
      ),
      field(
        "Distance from display edges (px)",
        numeric(
          value.inset,
          guarded((next) => save("inset", next)),
          {
            max: 1000,
            placeholder: String(options.defaults.inset),
          },
        ),
      ),
    );
  };
  render();
  const element = el(
    "div",
    { class: "stack" },
    card(
      "Activity overlay",
      controls,
      error,
      saved,
      el(
        "p",
        {},
        "Shows the latest five completed actions and live status. Changes save immediately.",
      ),
      el(
        "p",
        {},
        "Clicks pass through to your application. Exclusive fullscreen may cover the overlay.",
      ),
    ),
    card("Live preview", el("div", { class: "overlay-preview" }, preview.element)),
  );
  const refresh = async () => {
    if (!element.isConnected) return;
    try {
      preview.render(await rpc("overlaySnapshot"));
    } catch {
      preview.disconnected();
    }
    if (element.isConnected) setTimeout(refresh, 750);
  };
  try {
    preview.render(await rpc("overlaySnapshot"));
  } catch (e) {
    preview.disconnected();
    error.textContent = String(e);
    error.hidden = false;
  }
  setTimeout(refresh, 750);
  return element;
};
