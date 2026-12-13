import { actions, button, field, input, numeric, row, select } from "./dom.js";
import { capture } from "./workflow-capture.js";
import { typingFields } from "./workflow-inputs.js";

export const operationDefaults = {
  hold: { type: "hold", point: { x: 500, y: 500 }, ms: 20 },
  move: { type: "move", point: { x: 500, y: 500 } },
  fill: { type: "fill", point: { x: 500, y: 500 }, text: "" },
  key: { type: "key", key: "", ms: 30 },
  scroll: { type: "scroll", point: { x: 500, y: 500 }, dy: 1 },
  drag: { type: "drag", from: { x: 250, y: 500 }, to: { x: 750, y: 500 }, ms: 300 },
  relative: { type: "relative", dx: 0, dy: 0 },
};

export const actionFields = (plan, node, changed, refresh) => {
  const kind = node.kind;
  const op = kind.operation;
  const fields = [
    field(
      "Action",
      select(
        op.type,
        [
          ["hold", "Click / hold left mouse"],
          ["move", "Move pointer"],
          ["fill", "Click and type"],
          ["key", "Press / hold key"],
          ["scroll", "Scroll"],
          ["drag", "Drag"],
          ["relative", "Relative mouse motion"],
        ],
        (value) => {
          if (!value) return;
          kind.operation = structuredClone(operationDefaults[value]);
          if (value !== "fill") node.textInput = null;
          if (["key", "relative"].includes(value)) kind.target = null;
          changed();
          refresh();
        },
      ),
    ),
  ];
  if (op.point || op.from) {
    fields.push(
      field(
        "Locate using condition",
        select(
          kind.target,
          plan.conditions
            .filter((c) => !c.absent)
            .map((c) => [c.id, c.name || "Unnamed condition"]),
          (value) => {
            kind.target = value || null;
            changed();
            refresh();
          },
          "Use fixed position",
        ),
      ),
    );
  }
  const location = (key, label) => {
    const point = op[key];
    return row(
      field(
        label + " X (%)",
        numeric(
          point.x / 10,
          (v) => {
            point.x = v === null ? null : Math.round(v * 10);
            changed();
          },
          { max: 100, step: 0.1 },
        ),
      ),
      field(
        label + " Y (%)",
        numeric(
          point.y / 10,
          (v) => {
            point.y = v === null ? null : Math.round(v * 10);
            changed();
          },
          { max: 100, step: 0.1 },
        ),
      ),
      button("Pick " + label.toLowerCase(), async () => {
        const selected = await capture(plan.scope, "point");
        if (selected) {
          op[key] = selected.point;
          changed();
          refresh();
        }
      }),
    );
  };
  if (!kind.target && op.point) fields.push(location("point", "Position"));
  if (!kind.target && op.from) fields.push(location("from", "Start"));
  if (op.to) fields.push(location("to", "End"));
  for (const [key, label, attrs] of [
    ["ms", "Hold / movement duration (ms)", { max: 60000 }],
    ["dx", "Horizontal motion", { min: -32767, max: 32767 }],
    ["dy", op.type === "scroll" ? "Scroll amount" : "Vertical motion", { min: -32767, max: 32767 }],
  ]) {
    if (key in op)
      fields.push(
        field(
          label,
          numeric(
            op[key],
            (v) => {
              op[key] = v;
              changed();
            },
            attrs,
          ),
        ),
      );
  }
  if (op.type === "key")
    fields.push(
      field(
        "Key",
        input(
          op.key,
          (v) => {
            op.key = v;
            changed();
          },
          { placeholder: "Enter, Space, a…" },
        ),
      ),
    );
  if (op.type === "fill") fields.push(typingFields(plan, node, changed, refresh));
  if (kind.target)
    fields.push(
      field(
        "Target timeout (ms)",
        numeric(
          kind.timeoutMs,
          (v) => {
            kind.timeoutMs = v;
            changed();
          },
          { min: 1 },
        ),
      ),
    );
  return actions(...fields);
};
