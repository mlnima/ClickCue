import { rpc } from "./dom.js";
import { activityPanel } from "./overlay-view.js";

const panel = activityPanel();
document.body.replaceChildren(panel.element);
document.addEventListener("contextmenu", (event) => event.preventDefault());
const refresh = async () => {
  let delay = 1000;
  try {
    const data = await rpc("overlaySnapshot");
    panel.render(data);
    delay = data.status.job ? 250 : 750;
  } catch {
    panel.disconnected();
  } finally {
    setTimeout(refresh, delay);
  }
};
refresh();
