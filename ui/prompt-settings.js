import { actions, button, ctx, el, field, guarded, note, rpc } from "./dom.js";

let pending;
export const savedPrompts = async () => {
  await pending;
  return (await rpc("settings")).prompts;
};

export const promptSettings = async () => {
  let library = await savedPrompts();
  const list = el("div", { class: "stack" });
  const editor = el("div");
  const panel = el("fieldset", { class: "prompt-library" });
  const edit = (index = null) => {
    note("");
    const original = library[index];
    const name = el("input", { value: original?.name ?? "", required: true });
    const template = el("textarea", { rows: 4, value: original?.text ?? "", required: true });
    const error = el("p", { role: "alert", hidden: true });
    const commit = async (prompt) => {
      if (panel.disabled) return;
      panel.disabled = true;
      error.hidden = true;
      const request = rpc("editPrompt", { index, original, prompt }).then((updated) => {
        ctx.settings.prompts = updated;
        library = updated;
      });
      pending = request.catch(() => {});
      try {
        await request;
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
          await commit({ name: name.value, text: template.value });
        }),
      },
      el("h2", {}, original ? "Edit prompt" : "New prompt"),
      field("Name", name),
      field("Template", template),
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
      ...library.map((p, index) => button(p.name, () => edit(index), "prompt-name")),
    );
    if (!library.length) list.append(el("p", {}, "No saved prompts yet."));
  };
  render();
  panel.append(
    el("legend", {}, "Saved prompts"),
    list,
    actions(button("Add prompt", () => edit())),
    editor,
  );
  return panel;
};
