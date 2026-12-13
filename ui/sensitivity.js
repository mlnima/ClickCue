import { button, el, rpc } from "./dom.js";
import { promptDialog } from "./prompt-dialog.js";

let definitions;
const percent = (value) => Number((value * 100).toFixed(8));

const sensitivityField = (definition, draft) => {
  const { key, label, help } = definition;
  const fallback = percent(definition.default);
  const range = el("input", {
    type: "range",
    min: 0,
    max: 100,
    step: "any",
    "aria-label": label,
  });
  const number = el("input", {
    type: "number",
    min: 0,
    max: 100,
    step: "any",
    placeholder: String(fallback),
    "aria-label": `${label} value`,
  });
  const row = el("div", { class: "sensitivity-field" });
  const origin = el("small");
  const sync = () => {
    const unset = draft[key] === undefined;
    const current = unset ? fallback : percent(draft[key]);
    number.value = unset ? "" : percent(draft[key]);
    range.value = current;
    origin.textContent = unset ? "Using default" : "Custom value";
    range.setAttribute("aria-valuetext", unset ? `${current} (default)` : String(current));
  };
  range.addEventListener("input", () => {
    draft[key] = Number(range.value) / 100;
    sync();
  });
  number.addEventListener("input", () => {
    if (!number.validity.valid) return;
    if (number.value === "") delete draft[key];
    else draft[key] = number.valueAsNumber / 100;
    const caretValue = number.value;
    sync();
    number.value = caretValue;
  });
  row.append(
    el("div", { class: "sensitivity-label" }, el("strong", {}, label), origin),
    el("div", { class: "sensitivity-inputs" }, range, number),
    el("small", {}, `${help} Default: ${fallback}.`),
    button(
      "Use default",
      () => {
        delete draft[key];
        sync();
      },
      "quiet",
    ),
  );
  sync();
  return row;
};

export const editSensitivity = async (value, save) => {
  definitions ??= await rpc("sensitivityFields");
  const draft = structuredClone(value ?? {});
  const content = el(
    "div",
    { class: "stack" },
    el(
      "p",
      {},
      "Drag a slider or enter a value from 0 to 100. Blank fields use the labelled defaults.",
    ),
  );
  for (const group of new Set(definitions.map((field) => field.group))) {
    content.append(
      el(
        "section",
        { class: "stack", "aria-label": group },
        el("h3", {}, group),
        ...definitions
          .filter((field) => field.group === group)
          .map((field) => sensitivityField(field, draft)),
      ),
    );
  }
  return promptDialog({
    title: "Sensitivity",
    content,
    submitLabel: "Apply values",
    submit: () => save(draft),
  });
};
