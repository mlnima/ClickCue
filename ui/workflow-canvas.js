import { button, el } from "./dom.js";
import { findNode, nodes } from "./workflow-graph-model.js";
import { renderNode } from "./workflow-node.js";
import { curve, drawWires, svgElement } from "./workflow-wires.js";
import { interactions } from "./workflow-gestures.js";

export const graphCanvas = (options) => {
  const element = el("div", { class: "wf-canvas", tabindex: 0, "aria-label": "Workflow canvas" });
  const world = el("div", { class: "wf-world" });
  const wires = svgElement("svg", { class: "wf-wires", "aria-hidden": true });
  const layer = el("div", { class: "wf-nodes" });
  const hint = el(
    "div",
    { class: "wf-canvas-hint" },
    "Drag nodes · Connect the dots · Scroll to zoom",
  );
  const zoomLabel = el("span", { class: "wf-zoom-value" }, "100%");
  const view = { x: 30, y: 30, zoom: 1 };
  let selected = null;
  let selectedEdge = null;
  let pending = null;
  const point = (x, y) => {
    const bounds = element.getBoundingClientRect();
    return { x: (x - bounds.left - view.x) / view.zoom, y: (y - bounds.top - view.y) / view.zoom };
  };
  const portPoint = (id, key) => {
    const selector = key ? `[data-output="${id}"][data-port="${key}"] i` : `[data-input="${id}"]`;
    const port = layer.querySelector(selector);
    if (!port) return null;
    const rect = port.getBoundingClientRect();
    return point(rect.x + rect.width / 2, rect.y + rect.height / 2);
  };
  const draw = () => {
    drawWires(wires, options.plan(), portPoint, selectedEdge, (edge) => {
      selectedEdge = edge;
      selected = null;
      options.select(null, edge);
      draw();
      updateSelection();
      element.focus();
    });
    if (pending) {
      const start = portPoint(pending.from, pending.key);
      if (start)
        wires.append(
          svgElement("path", {
            class: "wf-connecting",
            d: curve(start, pending.point ?? { x: start.x + 80, y: start.y }),
          }),
        );
    }
  };
  const transform = () => {
    world.style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.zoom})`;
    element.style.backgroundSize = `${24 * view.zoom}px ${24 * view.zoom}px`;
    element.style.backgroundPosition = `${view.x}px ${view.y}px`;
    zoomLabel.textContent = Math.round(view.zoom * 100) + "%";
  };
  const updateSelection = () => {
    for (const node of layer.children)
      node.classList.toggle("selected", node.dataset.node === selected);
  };
  const select = (id) => {
    selected = id;
    selectedEdge = null;
    updateSelection();
    draw();
    options.select(id, null);
  };
  const begin = (from, key) => {
    if (options.locked()) return;
    pending = { from, key };
    hint.textContent = "Connect to an input dot. Escape cancels.";
    draw();
  };
  const cancel = () => {
    pending = null;
    hint.textContent = "Drag nodes · Connect the dots · Scroll to zoom";
    draw();
  };
  const finish = (id) => {
    if (!pending || options.locked()) return;
    const { from, key } = pending;
    pending = null;
    options.connect(from, key, id);
    hint.textContent = "Connection added. Connect back to any node to repeat.";
  };
  const render = () => {
    layer.replaceChildren();
    for (const node of nodes(options.plan())) {
      const item = renderNode(options.plan(), node, {
        port: begin,
        input: finish,
        select,
        changed: options.changed,
        locked: options.locked,
      });
      item.style.left = node.position.x + "px";
      item.style.top = node.position.y + "px";
      layer.append(item);
    }
    transform();
    updateSelection();
    draw();
  };
  const zoom = (factor, x = element.clientWidth / 2, y = element.clientHeight / 2) => {
    const next = Math.max(0.2, Math.min(2, view.zoom * factor));
    view.x = x - ((x - view.x) / view.zoom) * next;
    view.y = y - ((y - view.y) / view.zoom) * next;
    view.zoom = next;
    transform();
  };
  const fit = () => {
    const items = nodes(options.plan());
    if (!items.length || !element.clientWidth) return;
    const left = Math.min(...items.map((n) => n.position.x)) - 130;
    const top = Math.min(...items.map((n) => n.position.y)) - 110;
    const right = Math.max(...items.map((n) => n.position.x + 260)) + 70;
    const bottom =
      Math.max(
        ...items.map(
          (n) => n.position.y + (layer.querySelector(`[data-node="${n.id}"]`)?.offsetHeight ?? 220),
        ),
      ) + 65;
    view.zoom = Math.max(
      0.2,
      Math.min(1, element.clientWidth / (right - left), element.clientHeight / (bottom - top)),
    );
    view.x = (element.clientWidth - (right - left) * view.zoom) / 2 - left * view.zoom;
    view.y = (element.clientHeight - (bottom - top) * view.zoom) / 2 - top * view.zoom;
    transform();
  };
  world.append(wires, layer);
  element.append(
    world,
    hint,
    el(
      "div",
      { class: "wf-canvas-tools" },
      button("−", () => zoom(0.8), "wf-icon-button"),
      zoomLabel,
      button("+", () => zoom(1.25), "wf-icon-button"),
      button("Fit", fit),
    ),
  );
  interactions({
    element,
    layer,
    view,
    point,
    draw,
    transform,
    zoom,
    select,
    begin,
    finish,
    options,
    pending: () => pending,
    selected: () => ({ id: selected, edge: selectedEdge }),
    cancel,
  });
  const observer = new ResizeObserver(draw);
  observer.observe(element);
  render();
  return {
    element,
    render,
    cancel,
    fit,
    select,
    center: () =>
      point(
        element.getBoundingClientRect().x + element.clientWidth / 2,
        element.getBoundingClientRect().y + element.clientHeight / 2,
      ),
    activity: (report) => {
      for (const element of layer.children) {
        element.classList.toggle("active", element.dataset.node === report?.node);
        const node = findNode(options.plan(), element.dataset.node);
        element.classList.toggle("watching", !node.kind && options.locked());
        for (const input of element.querySelectorAll("input")) input.disabled = options.locked();
      }
    },
    dispose: () => observer.disconnect(),
  };
};
