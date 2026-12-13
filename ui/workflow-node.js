import { button, el, rpc } from "./dom.js";
import { conditionFor, destination, nodeType, palette, ports } from "./workflow-graph-model.js";
import { inlineText } from "./workflow-inputs.js";

const images = new Map();
export const clearPreviews = () => images.clear();
export const referenceImage = async (id) => {
  if (!images.has(id)) {
    if (images.size >= 64) images.delete(images.keys().next().value);
    images.set(
      id,
      rpc("workflowImageRead", { id }).then((result) => "data:image/png;base64," + result.image),
    );
  }
  try {
    return await images.get(id);
  } catch (error) {
    images.delete(id);
    throw error;
  }
};
export const nodeSummary = (node) => {
  const kind = node.kind;
  if (!kind) return "Always watching · interrupts the current step";
  if (kind.type === "start") return "Run starts here. Connect a node to Begin.";
  if (kind.type === "delay") return `Wait ${node.delayMs} ms`;
  if (kind.type === "finish") return "Workflow complete";
  if (kind.type === "check")
    return kind.operation?.type === "fill"
      ? "Match → click and type"
      : kind.operation
        ? "Match → click the image"
        : "Check once → choose a branch";
  if (kind.type === "wait") return `Wait up to ${kind.timeoutMs} ms for a match`;
  if (kind.operation.type === "key") return kind.operation.key || "Choose a key";
  if (kind.operation.type === "fill") return kind.operation.text || "Enter text to type";
  return kind.target ? "Use the matched position" : "Use a chosen position";
};

export const renderNode = (plan, node, callbacks) => {
  const type = nodeType(plan, node);
  const label = palette.find((item) => item[0] === type)?.[1] ?? type;
  const condition = conditionFor(plan, node);
  const title = el(
    "div",
    { class: "wf-node-title", "data-drag": node.id },
    el("span", { class: "wf-node-kind" }, !node.kind ? "WATCH" : label.toUpperCase()),
    el("strong", {}, node.name),
  );
  const body = el("div", { class: "wf-node-body" });
  if (condition && node.kind?.type !== "action") {
    if (condition.detector.type === "image") {
      const preview = el("div", { class: "wf-node-preview" });
      if (condition.detector.template) {
        referenceImage(condition.detector.template)
          .then((src) => preview.replaceChildren(el("img", { src, alt: node.name + " reference" })))
          .catch(() => {
            preview.textContent = "Image unavailable";
          });
      } else preview.append(el("span", {}, "+ Add an image"));
      body.append(preview);
    } else {
      const source = plan.inputs.find((item) => item.id === condition.textInput);
      body.append(
        el(
          "div",
          { class: "wf-node-text" },
          source?.label || condition.detector.text || "Add the text to find…",
        ),
      );
    }
  }
  body.append(el("p", { class: "wf-node-summary" }, nodeSummary(node)));
  const typing = inlineText(plan, node, callbacks);
  if (typing) body.append(typing);
  const outputs = el("div", { class: "wf-node-outputs" });
  for (const port of ports(node)) {
    const output = button(el("span", {}, port.label), () => callbacks.port(node.id, port.key));
    output.className = `wf-port wf-output ${port.tone}`;
    output.dataset.output = node.id;
    output.dataset.port = port.key;
    output.setAttribute("aria-label", `${node.name}: ${port.label} output`);
    output.title = "Drag to another node, or click this port then an input";
    output.classList.toggle("connected", !!destination(node, port.key));
    output.append(el("i", { "aria-hidden": true }));
    outputs.append(output);
  }
  const element = el(
    "article",
    {
      class: `wf-node wf-kind-${type}`,
      "data-node": node.id,
      tabindex: 0,
      "aria-label": node.name + " node",
    },
    title,
    body,
    outputs,
  );
  if (node.kind) {
    const input = button("", () => callbacks.input(node.id));
    input.className = "wf-input";
    input.dataset.input = node.id;
    input.setAttribute("aria-label", node.name + ": input");
    input.title =
      node.kind.type === "start" ? "Connect here to repeat the workflow" : "Connect an output here";
    element.prepend(input);
  }
  element.addEventListener("click", (event) => {
    if (!event.target.closest("button")) callbacks.select(node.id);
  });
  element.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && event.target === element) callbacks.select(node.id);
  });
  return element;
};
