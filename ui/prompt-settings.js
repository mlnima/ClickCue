import { actions, button, el, field, guarded, note } from "./dom.js";
import { editPrompt, importPrompts, savedPrompts } from "./prompt-store.js";
import { exportPromptJson, importPromptJson } from "./prompt-transfer.js";
import { editSensitivity } from "./sensitivity.js";

export const promptSettings = async () => {
  let library = await savedPrompts();
  const list = el("div", { class: "stack" });
  const editor = el("div");
  const panel = el("fieldset", { class: "prompt-library" });
  const edit = (index = null, imported) => {
    note("");
    const original = library[index];
    const value = imported ?? original;
    let sensitivity = structuredClone(value?.sensitivity ?? {});
    const name = el("input", { value: value?.name ?? "", required: true });
    const template = el("textarea", { rows: 4, value: value?.text ?? "", required: true });
    const error = el("p", { role: "alert", hidden: true });
    const commit = async (prompt) => {
      if (panel.disabled) return;
      panel.disabled = true;
      error.hidden = true;
      try {
        library = await editPrompt(index, original, prompt);
        render();
        editor.replaceChildren();
        if (panel.isConnected) note(prompt ? "Prompt saved." : "Prompt removed.");
      } catch (e) {
        error.textContent = String(e);
        error.hidden = false;
      } finally {
        panel.disabled = false;
      }
    };
    const form = el(
      "form",
      {
        class: "stack",
        onsubmit: guarded(async (event) => {
          event.preventDefault();
          await commit({ name: name.value, text: template.value, sensitivity });
        }),
      },
      el("h2", {}, original ? "Edit prompt" : "New prompt"),
      field("Name", name),
      field("Template", template),
      actions(
        button("Sensitivity", () =>
          editSensitivity(sensitivity, (next) => {
            sensitivity = next;
          }),
        ),
        button("Import JSON", () =>
          importPromptJson(true, ([prompt]) => {
            name.value = prompt.name;
            template.value = prompt.text;
            sensitivity = prompt.sensitivity;
          }),
        ),
      ),
      error,
      actions(
        el("button", { type: "submit", class: "primary" }, "Save prompt"),
        button("Cancel", () => editor.replaceChildren()),
        original ? button("Remove prompt", () => commit(null)) : null,
      ),
    );
    editor.replaceChildren(form);
    name.focus();
  };
  const render = () => {
    list.replaceChildren(
      ...library.map((p, index) =>
        el(
          "div",
          { class: "prompt-entry" },
          button(p.name, () => edit(index), "prompt-name"),
          actions(
            button("Sensitivity", () =>
              editSensitivity(p.sensitivity, async (sensitivity) => {
                library = await editPrompt(index, p, { ...p, sensitivity });
                render();
                note("Prompt sensitivity saved.");
              }),
            ),
            button("Import JSON", () => importPromptJson(true, ([prompt]) => edit(index, prompt))),
            button("Export JSON", () => exportPromptJson([p])),
          ),
        ),
      ),
    );
    if (!library.length) list.append(el("p", {}, "No saved prompts yet."));
  };
  render();
  panel.append(
    el("legend", {}, "Saved prompts"),
    list,
    actions(
      button("Add prompt", () => edit()),
      button("Import prompts", () =>
        importPromptJson(false, async (_, text) => {
          library = await importPrompts(text);
          render();
          note("Prompts imported.");
        }),
      ),
      button("Export all prompts", async () => exportPromptJson(await savedPrompts())),
    ),
    editor,
  );
  return panel;
};
