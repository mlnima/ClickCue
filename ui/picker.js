import { rpc } from "./dom.js";
const hint = document.getElementById("hint");
const box = document.getElementById("selection");
let start;
const run = async () => {
  const data = await rpc("pickerInfo");
  document.getElementById("image").src = "data:image/jpeg;base64," + data.image;
  hint.textContent =
    data.mode === "point" ? "Click a point · Esc to cancel" : "Drag a region · Esc to cancel";
  document.onpointerdown = (e) => {
    if (e.button !== 0) return;
    start = [e.clientX, e.clientY];
    document.body.setPointerCapture(e.pointerId);
  };
  document.onpointermove = (e) => {
    if (!start || data.mode === "point") return;
    box.hidden = false;
    Object.assign(box.style, {
      left: Math.min(start[0], e.clientX) + "px",
      top: Math.min(start[1], e.clientY) + "px",
      width: Math.abs(e.clientX - start[0]) + "px",
      height: Math.abs(e.clientY - start[1]) + "px",
    });
  };
  document.onpointerup = async (e) => {
    if (!start) return;
    const clamp = (x) => Math.min(1, Math.max(0, x));
    try {
      await rpc("select", {
        x: clamp(start[0] / innerWidth),
        y: clamp(start[1] / innerHeight),
        x2: clamp(e.clientX / innerWidth),
        y2: clamp(e.clientY / innerHeight),
      });
    } catch (error) {
      hint.textContent = String(error);
    }
    start = null;
  };
};
document.onkeydown = (e) => {
  if (e.key === "Escape") rpc("cancelPicker");
};
run().catch((e) => {
  hint.textContent = String(e);
});
