import { actions, button, el, rpc } from "./dom.js";

export const capture = async (scope, mode) => {
  if (!scope) throw new Error("Select a task area first.");
  const frame = await rpc("workflowCapture", { scope });
  const image = new Image();
  image.src = "data:image/png;base64," + frame.image;
  await image.decode();
  return new Promise((resolve) => {
    let start;
    let selection;
    let result = null;
    const canvas = el("canvas", {
      width: frame.width,
      height: frame.height,
      tabindex: 0,
      "aria-label": mode === "point" ? "Click an action location" : "Drag to select a rectangle",
    });
    const hint = el("p", { role: "status" }, "No selection");
    const paint = () => {
      const context = canvas.getContext("2d");
      context.drawImage(image, 0, 0);
      if (!selection) return;
      const { x, y, width, height } = selection;
      context.strokeStyle = "#55e6c3";
      context.lineWidth = Math.max(2, frame.width / 600);
      context.strokeRect(x, y, width, height);
      hint.textContent = `${x}, ${y} · ${width} × ${height} pixels`;
    };
    const point = (event) => {
      const bounds = canvas.getBoundingClientRect();
      return {
        x: Math.max(
          0,
          Math.min(
            frame.width - 1,
            Math.floor(((event.clientX - bounds.left) / bounds.width) * frame.width),
          ),
        ),
        y: Math.max(
          0,
          Math.min(
            frame.height - 1,
            Math.floor(((event.clientY - bounds.top) / bounds.height) * frame.height),
          ),
        ),
      };
    };
    const update = (event) => {
      if (!start) return;
      const end = point(event);
      selection =
        mode === "point"
          ? { ...end, width: 1, height: 1 }
          : {
              x: Math.min(start.x, end.x),
              y: Math.min(start.y, end.y),
              width: Math.abs(end.x - start.x) + 1,
              height: Math.abs(end.y - start.y) + 1,
            };
      paint();
    };
    canvas.addEventListener("pointerdown", (event) => {
      start = point(event);
      canvas.setPointerCapture(event.pointerId);
      update(event);
    });
    canvas.addEventListener("pointermove", update);
    canvas.addEventListener("pointerup", (event) => {
      update(event);
      start = null;
    });
    const accept = button(
      "Use selection",
      () => {
        if (!selection) throw new Error("Select a location on the screenshot first.");
        const { x, y, width, height } = selection;
        const cropped = document.createElement("canvas");
        cropped.width = width;
        cropped.height = height;
        cropped.getContext("2d").drawImage(image, x, y, width, height, 0, 0, width, height);
        result = {
          referenceSize: [frame.width, frame.height],
          image: cropped.toDataURL("image/png").split(",")[1],
          pixels: selection,
          point: {
            x: Math.round((x * 1000) / Math.max(1, frame.width - 1)),
            y: Math.round((y * 1000) / Math.max(1, frame.height - 1)),
          },
          region: {
            x: Math.floor((x * 1000) / frame.width),
            y: Math.floor((y * 1000) / frame.height),
            width: Math.max(1, Math.ceil((width * 1000) / frame.width)),
            height: Math.max(1, Math.ceil((height * 1000) / frame.height)),
          },
        };
        result.region.width = Math.min(result.region.width, 1000 - result.region.x);
        result.region.height = Math.min(result.region.height, 1000 - result.region.y);
        dialog.close();
      },
      "primary",
    );
    const title = mode === "point" ? "Choose action location" : "Select a screenshot region";
    const dialog = el(
      "dialog",
      { class: "workflow-capture", "aria-label": title },
      el("h2", {}, title),
      el("p", {}, "Drag on the image. Escape cancels."),
      el("div", { class: "workflow-canvas" }, canvas),
      hint,
      actions(
        button("Cancel", () => dialog.close()),
        accept,
      ),
    );
    dialog.addEventListener(
      "close",
      () => {
        dialog.remove();
        resolve(result);
      },
      { once: true },
    );
    document.body.append(dialog);
    paint();
    dialog.showModal();
  });
};
