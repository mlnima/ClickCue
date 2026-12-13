import { actions, button, el, field, note, select } from "./dom.js";
import { promptDialog } from "./prompt-dialog.js";
import { editPrompt, samePrompt, sameSensitivity, savedPrompts } from "./prompt-store.js";
import { editSensitivity } from "./sensitivity.js";

const draft = { text: "", sensitivity: {} };
let selected = null;

export const currentTask = () => ({
  prompt: draft.text,
  sensitivity: structuredClone(draft.sensitivity),
});

export const promptMenu = async (input, changed) => {
  let library = await savedPrompts();
  if (selected) {
    const index = library.findIndex((prompt) => samePrompt(prompt, selected.original));
    selected = index < 0 ? null : { index, original: library[index] };
  }
  input.value = draft.text;
  const panel = el("fieldset", { class: "prompt-menu", "aria-label": "Prompts" });
  const sensitivityButton = button(
    "Sensitivity",
    () =>
      editSensitivity(draft.sensitivity, (value) => {
        draft.sensitivity = value;
        render();
        changed();
      }),
    "quiet",
    "settings",
  );
  sensitivityButton.setAttribute("aria-haspopup", "dialog");
  let saving = false;
  const save = async (name) => {
    if (saving) return;
    saving = true;
    panel.disabled = true;
    sensitivityButton.disabled = true;
    const prompt = { name, text: draft.text, sensitivity: structuredClone(draft.sensitivity) };
    const index = selected?.index ?? null;
    try {
      library = await editPrompt(index, selected?.original ?? null, prompt);
      const savedIndex = index ?? library.length - 1;
      selected = { index: savedIndex, original: library[savedIndex] };
      render();
      note("Prompt saved.");
    } finally {
      saving = false;
      panel.disabled = false;
      sensitivityButton.disabled = false;
    }
  };
  const saveNew = () => {
    const name = el("input", { value: "", required: true, autocomplete: "off" });
    promptDialog({
      title: "Save as new prompt",
      content: field("Name", name),
      submitLabel: "Save prompt",
      submit: () => save(name.value),
    });
  };
  const render = () => {
    const templates = select(
      selected?.index ?? "",
      library.map((prompt, index) => [index, prompt.name]),
      (value) => {
        selected =
          value === ""
            ? null
            : {
                index: Number(value),
                original: library[Number(value)],
              };
        if (selected) {
          draft.text = selected.original.text;
          draft.sensitivity = structuredClone(selected.original.sensitivity ?? {});
          input.value = draft.text;
        }
        render();
        changed();
        input.focus();
      },
      "no prompt selected",
    );
    const dirty =
      selected &&
      (draft.text !== selected.original.text ||
        !sameSensitivity(draft.sensitivity, selected.original.sensitivity));
    const update = dirty ? button("Update prompt", () => save(selected.original.name)) : null;
    if (update) update.disabled = !draft.text.trim();
    panel.replaceChildren(
      field("Saved prompt", templates),
      actions(
        !selected && draft.text.trim() ? button("Save as new prompt", saveNew) : null,
        update,
      ),
    );
  };
  input.addEventListener("input", () => {
    draft.text = input.value;
    render();
    changed();
  });
  render();
  return { element: panel, sensitivityButton };
};
