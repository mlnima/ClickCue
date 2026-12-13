import { button, check, el, field, input, select } from "./dom.js";
import { dialog } from "./workflow-dialogs.js";

export const textOperation = (node) => {
  const operation = node?.kind?.operation;
  return operation?.type === "fill" ? operation : null;
};

export const inputBar = (plan, changed) => {
  const element = el("div", { class: "wf-input-bar", "aria-label": "Workflow inputs" });
  let signature;
  const update = (locked) => {
    const inputs = plan().inputs ?? [];
    const next = JSON.stringify(inputs.map(({ id, label, required }) => [id, label, required]));
    if (signature !== next) {
      signature = next;
      element.replaceChildren(
        ...inputs.map((item) =>
          field(
            item.label + (item.required ? " *" : ""),
            el("input", {
              value: item.value,
              "aria-label": item.label,
              "data-workflow-input": item.id,
              placeholder: `Enter ${item.label}`,
              required: item.required,
              maxlength: 4096,
              oninput: (event) => {
                const current = plan().inputs.find((value) => value.id === item.id);
                current.value = event.target.value;
                changed();
              },
            }),
          ),
        ),
      );
    }
    element.hidden = inputs.length === 0;
    for (const control of element.querySelectorAll("input")) {
      const item = inputs.find((value) => value.id === control.dataset.workflowInput);
      if (control !== document.activeElement) control.value = item.value;
      control.disabled = locked;
    }
  };
  return { element, update };
};

export const inputsDialog = (plan, apply) => {
  const draft = structuredClone(plan.inputs ?? []);
  const body = el("div", { class: "wf-input-editor" });
  const render = () => {
    body.replaceChildren(
      el(
        "p",
        {},
        "Inputs appear above the canvas. Select one as the text source in a typing node.",
      ),
      ...draft.map((item) =>
        el(
          "div",
          { class: "wf-input-definition" },
          field(
            "Input label",
            input(
              item.label,
              (value) => {
                item.label = value;
              },
              {
                placeholder: "Name this input",
                maxlength: 160,
              },
            ),
          ),
          check("Required before running", item.required, (value) => {
            item.required = value;
          }),
          button(
            "Remove input",
            () => {
              draft.splice(draft.indexOf(item), 1);
              render();
            },
            "stop",
          ),
        ),
      ),
      button("Add input", () => {
        draft.push({ id: crypto.randomUUID(), label: "", value: "", required: true });
        render();
        body
          .querySelectorAll("input[type=text], input:not([type])")
          .item(draft.length - 1)
          ?.focus();
      }),
    );
  };
  render();
  const modal = dialog("Workflow inputs", body, [
    button("Cancel", () => modal.close()),
    button(
      "Apply inputs",
      async () => {
        const names = draft.map((item) => item.label.trim().toLowerCase());
        if (names.some((name) => !name)) throw new Error("Give each input a label.");
        if (new Set(names).size !== names.length)
          throw new Error("Use a different label for each input.");
        await apply(draft);
        modal.close();
      },
      "primary",
    ),
  ]);
};

export const typingFields = (plan, node, changed, refresh) => {
  const operation = textOperation(node);
  if (!operation) return null;
  const source = select(
    node.textInput ?? "literal",
    [["literal", "Text entered here"], ...(plan.inputs ?? []).map((item) => [item.id, item.label])],
    (value) => {
      if (!value) return;
      node.textInput = value === "literal" ? null : value;
      changed();
      refresh();
    },
  );
  source.setAttribute("aria-label", "Text source");
  const value = node.textInput
    ? null
    : field(
        "Text to type",
        input(
          operation.text,
          (text) => {
            operation.text = text;
            changed();
          },
          { maxlength: 4096 },
        ),
      );
  return el(
    "div",
    { class: "wf-typing-fields" },
    field("Text source", source),
    value,
    node.textInput
      ? el("p", {}, "Edit this input above the canvas or directly on the node.")
      : null,
    check("Replace existing text", node.replaceText ?? false, (value) => {
      node.replaceText = value;
      changed();
    }),
  );
};

export const inlineText = (plan, node, callbacks) => {
  const operation = textOperation(node);
  if (!operation) return null;
  const item = plan.inputs?.find((input) => input.id === node.textInput);
  const label = item?.label ?? "Text to type";
  const control = input(
    item?.value ?? operation.text,
    (value) => {
      if (item) item.value = value;
      else operation.text = value;
      callbacks.changed();
    },
    {
      "aria-label": `${label} (node)`,
      maxlength: 4096,
      placeholder: `Enter ${label.toLowerCase()}`,
      disabled: callbacks.locked(),
    },
  );
  control.addEventListener("click", (event) => event.stopPropagation());
  return field(label, control);
};
