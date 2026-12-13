import { edges } from "./workflow-graph-model.js";

export const svgElement = (tag, attrs = {}) => {
  const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, value);
  return node;
};
export const curve = (from, to) => {
  if (to.x >= from.x + 30) {
    const bend = Math.max(50, (to.x - from.x) / 2);
    return (
      `M ${from.x} ${from.y} C ${from.x + bend} ${from.y}, ` +
      `${to.x - bend} ${to.y}, ${to.x} ${to.y}`
    );
  }
  const level = Math.min(from.y, to.y) - 70;
  return (
    `M ${from.x} ${from.y} C ${from.x + 85} ${from.y}, ` +
    `${from.x + 85} ${level}, ${from.x} ${level} L ${to.x - 70} ${level} ` +
    `Q ${to.x - 100} ${level}, ${to.x - 100} ${level + 30} ` +
    `C ${to.x - 100} ${to.y}, ${to.x - 50} ${to.y}, ${to.x} ${to.y}`
  );
};

export const drawWires = (svg, plan, portPoint, selected, select) => {
  svg.replaceChildren();
  const definitions = svgElement("defs");
  for (const tone of ["yes", "no", "flow", "watch"]) {
    const marker = svgElement("marker", {
      id: `wf-arrow-${tone}`,
      viewBox: "0 0 10 10",
      refX: 9,
      refY: 5,
      markerWidth: 6,
      markerHeight: 6,
      orient: "auto-start-reverse",
    });
    marker.append(svgElement("path", { d: "M 0 0 L 10 5 L 0 10 z", class: tone }));
    definitions.append(marker);
  }
  svg.append(definitions);
  for (const edge of edges(plan)) {
    const from = portPoint(edge.from, edge.key);
    const to = portPoint(edge.to);
    if (!from || !to) continue;
    const group = svgElement("g", {
      class: `wf-wire ${edge.tone}`,
      "data-edge": `${edge.from}:${edge.key}`,
    });
    const d = curve(from, to);
    const path = svgElement("path", { d, "marker-end": `url(#wf-arrow-${edge.tone})` });
    const hit = svgElement("path", { d, class: "wf-wire-hit" });
    group.classList.toggle("selected", selected?.from === edge.from && selected?.key === edge.key);
    hit.addEventListener("click", (event) => {
      event.stopPropagation();
      select(edge);
    });
    group.append(hit, path);
    svg.append(group);
  }
};
