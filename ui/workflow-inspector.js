import { actions, button, el, field, input, numeric, select } from "./dom.js";
import { actionFields, operationDefaults } from "./workflow-actions.js";
import { conditionEditor } from "./workflow-conditions.js";
import { conditionFor, destination, findNode, ports } from "./workflow-graph-model.js";
import { typingFields } from "./workflow-inputs.js";

export const inspector = (plan, node, edge, options) => {
  const element = el("section", { class: "wf-properties", "aria-label": "Node settings" });
  const fields = el("fieldset", { class: "wf-property-fields", disabled: options.locked() });
  const result = el("p", { class: "wf-match-result", role: "status" });
  const header = el(
    "div",
    { class: "wf-property-heading" },
    el("h2", {}, node?.name ?? "Connection"),
    button("×", options.close, "wf-icon-button"),
  );
  header.lastChild.setAttribute("aria-label", "Close node settings");
  const connectionFields = () => {
    const list = el("div", { class: "wf-connections" });
    for (const port of ports(node)) {
      const target = findNode(plan, destination(node, port.key));
      list.append(
        el(
          "div",
          {},
          el("span", { class: port.tone }, port.label),
          el("span", {}, target?.name ?? "Not connected"),
          target
            ? button("×", () => options.disconnect(node.id, port.key), "wf-icon-button")
            : null,
        ),
      );
    }
    return list;
  };
  const refresh = () => {
    fields.replaceChildren();
    if (!node) {
      fields.append(
        el("p", {}, `${findNode(plan, edge.from)?.name} → ${findNode(plan, edge.to)?.name}`),
        button("Remove connection", () => options.disconnect(edge.from, edge.key), "stop"),
      );
      return;
    }
    const condition = conditionFor(plan, node);
    fields.append(
      field(
        "Node name",
        input(
          node.name,
          (value) => {
            node.name = value;
            if (condition && node.kind?.type !== "action") condition.name = value;
            options.changed();
            header.firstChild.textContent = value;
          },
          { "aria-label": "Node name", maxlength: 160 },
        ),
      ),
    );
    if (node.kind?.type === "start")
      fields.append(
        el(
          "p",
          {},
          "Connect Begin to your first node. Connect any output back to this Start node to repeat.",
        ),
      );
    else if (node.kind?.type === "finish")
      fields.append(el("p", {}, "Reaching this node ends the run."));
    else if (node.kind?.type === "action")
      fields.append(actionFields(plan, node, options.changed, refresh));
    else if (condition) {
      fields.append(conditionEditor(plan, condition, options.changed));
      if (node.kind) {
        const mode = select(
          node.kind.type,
          [
            ["check", "Check now"],
            ["wait", "Wait for a match"],
          ],
          (type) => {
            if (!type) return;
            const previous = node.kind;
            node.kind =
              type === "check"
                ? {
                    type,
                    condition: condition.id,
                    onMiss: previous.onTimeout,
                    operation: previous.operation,
                  }
                : {
                    type,
                    condition: condition.id,
                    onTimeout: previous.onMiss,
                    timeoutMs: 10000,
                    operation: previous.operation,
                  };
            options.changed();
            refresh();
          },
        );
        mode.setAttribute("aria-label", "Check mode");
        fields.append(field("Check mode", mode));
        if (node.kind.type === "wait")
          fields.append(
            field(
              "Timeout (ms)",
              numeric(
                node.kind.timeoutMs,
                (value) => {
                  node.kind.timeoutMs = value;
                  options.changed();
                },
                { min: 1 },
              ),
            ),
          );
        const onMatch = select(
          node.kind.operation?.type ?? "none",
          [
            ["none", "Continue to Match"],
            ["hold", "Click the match"],
            ["fill", "Click and type"],
          ],
          (type) => {
            if (!type) return;
            node.kind.operation = type === "none" ? null : structuredClone(operationDefaults[type]);
            if (type !== "fill") node.textInput = null;
            options.changed();
            refresh();
          },
        );
        onMatch.setAttribute("aria-label", "On match");
        fields.append(field("On match", onMatch));
        if (node.kind.operation?.type === "fill")
          fields.append(typingFields(plan, node, options.changed, refresh));
        if (node.kind.operation?.type === "hold")
          fields.append(
            field(
              "Click duration (ms)",
              numeric(
                node.kind.operation.ms,
                (value) => {
                  node.kind.operation.ms = value;
                  options.changed();
                },
                { max: 60000 },
              ),
            ),
          );
      } else {
        fields.append(
          el(
            "p",
            {},
            "This node watches during every action and delay. A match interrupts the current step.",
          ),
          field(
            "Priority",
            numeric(
              plan.interrupts.indexOf(node) + 1,
              (value) => {
                if (!Number.isInteger(value) || value < 1 || value > plan.interrupts.length) return;
                plan.interrupts.splice(plan.interrupts.indexOf(node), 1);
                plan.interrupts.splice(value - 1, 0, node);
                options.changed();
              },
              { min: 1, max: plan.interrupts.length },
            ),
          ),
        );
      }
      fields.append(
        actions(
          button("Test this match", () => options.test(condition)),
          result,
        ),
      );
    }
    if (node.kind && !["start", "finish"].includes(node.kind.type))
      fields.append(
        field(
          node.kind.type === "delay" ? "Wait (ms)" : "Delay before node (ms)",
          numeric(node.delayMs, (value) => {
            node.delayMs = value;
            options.changed();
          }),
        ),
      );
    fields.append(connectionFields());
    if (node.id !== plan.entry)
      fields.append(button("Delete node", () => options.remove(node.id), "wf-delete-node"));
  };
  element.append(header, fields);
  refresh();
  return {
    element,
    update: (report) => {
      fields.disabled = options.locked();
      const condition = node ? conditionFor(plan, node) : null;
      const hit = report?.detections.find((item) => item.id === condition?.id);
      if (hit)
        result.textContent =
          `${hit.matched === null ? "Processing" : hit.matched ? "Matched" : "No match"}` +
          ` · ${hit.elapsedMs.toFixed(2)} ms`;
    },
  };
};
