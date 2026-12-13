export const interactions = (graph) => {
  const { element, layer, view, options } = graph;
  let gesture;
  let space = false;
  let ignoreClick = false;
  element.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 && event.button !== 1) return;
    const output = event.target.closest("[data-output]");
    const header = event.target.closest("[data-drag]");
    if (output && !options.locked()) {
      graph.begin(output.dataset.output, output.dataset.port);
      gesture = { kind: "wire", x: event.clientX, y: event.clientY };
    } else if (header && !space && !options.locked()) {
      const node = options
        .plan()
        .steps.concat(options.plan().interrupts)
        .find((node) => node.id === header.dataset.drag);
      gesture = {
        kind: "node",
        id: node.id,
        original: { ...node.position },
        x: event.clientX,
        y: event.clientY,
        position: { ...node.position },
      };
      graph.select(node.id);
    } else if (
      space ||
      event.button === 1 ||
      (!event.target.closest(".wf-node, .wf-wire, button") && !graph.pending())
    ) {
      gesture = {
        kind: "pan",
        original: { x: view.x, y: view.y },
        x: event.clientX,
        y: event.clientY,
      };
    } else return;
    event.preventDefault();
    element.focus();
    element.setPointerCapture(event.pointerId);
  });
  element.addEventListener("pointermove", (event) => {
    if (graph.pending()) {
      graph.pending().point = graph.point(event.clientX, event.clientY);
      graph.draw();
    }
    if (!gesture) return;
    const dx = event.clientX - gesture.x;
    const dy = event.clientY - gesture.y;
    gesture.moved = Math.abs(dx) + Math.abs(dy) > 4;
    if (gesture.kind === "pan") {
      view.x = gesture.original.x + dx;
      view.y = gesture.original.y + dy;
      graph.transform();
    }
    if (gesture.kind === "node") {
      gesture.position = {
        x: Math.max(-99000, Math.min(99000, gesture.original.x + dx / view.zoom)),
        y: Math.max(-99000, Math.min(99000, gesture.original.y + dy / view.zoom)),
      };
      const item = layer.querySelector(`[data-node="${gesture.id}"]`);
      item.style.left = gesture.position.x + "px";
      item.style.top = gesture.position.y + "px";
      graph.draw();
    }
  });
  element.addEventListener("pointerup", (event) => {
    if (!gesture) return;
    const active = gesture;
    gesture = null;
    element.releasePointerCapture(event.pointerId);
    ignoreClick = !!active.moved;
    if (active.kind === "node" && active.moved) options.move(active.id, active.position);
    if (active.kind === "wire" && active.moved) {
      const target = document
        .elementFromPoint(event.clientX, event.clientY)
        ?.closest("[data-input]");
      if (target) graph.finish(target.dataset.input);
      else options.add(graph.point(event.clientX, event.clientY), graph.pending());
    }
  });
  element.addEventListener("pointercancel", () => {
    gesture = null;
    graph.cancel();
  });
  element.addEventListener(
    "click",
    (event) => {
      if (ignoreClick) {
        event.stopImmediatePropagation();
        ignoreClick = false;
      }
    },
    true,
  );
  element.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      const bounds = element.getBoundingClientRect();
      graph.zoom(
        Math.exp(-event.deltaY * 0.0015),
        event.clientX - bounds.left,
        event.clientY - bounds.top,
      );
    },
    { passive: false },
  );
  element.addEventListener("contextmenu", (event) => {
    event.preventDefault();
    if (!options.locked()) options.add(graph.point(event.clientX, event.clientY), null);
  });
  element.addEventListener("keydown", (event) => {
    if (event.target.closest("input, textarea, select")) return;
    if (event.code === "Space") {
      event.preventDefault();
      space = true;
    }
    if (event.key === "Escape") graph.cancel();
    if (options.locked()) return;
    if (["Delete", "Backspace"].includes(event.key)) {
      event.preventDefault();
      options.remove(graph.selected());
    }
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "z") {
      event.preventDefault();
      options.history(event.shiftKey ? "redo" : "undo");
    }
  });
  element.addEventListener("keyup", (event) => {
    if (event.code === "Space") space = false;
  });
  element.addEventListener("blur", () => {
    space = false;
  });
};
