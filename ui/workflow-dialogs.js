import { actions, button, el, field, input } from "./dom.js";

export const dialog = (title, body, buttons = []) => {
  const modal = el(
    "dialog",
    { class: "wf-dialog", "aria-label": title },
    el(
      "div",
      { class: "wf-dialog-heading" },
      el("h2", {}, title),
      button("×", () => modal.close(), "wf-icon-button"),
    ),
    body,
  );
  modal.querySelector(".wf-icon-button").setAttribute("aria-label", "Close dialog");
  if (buttons.length) modal.append(actions(...buttons));
  modal.addEventListener("close", () => modal.remove(), { once: true });
  document.body.append(modal);
  modal.showModal();
  return modal;
};

export const renameDialog = (name, save) => {
  let value = name;
  const control = input(
    name,
    (next) => {
      value = next;
    },
    { maxlength: 160, "aria-label": "Workflow name" },
  );
  const modal = dialog("Rename workflow", field("Workflow name", control), [
    button("Cancel", () => modal.close()),
    button(
      "Rename",
      async () => {
        if (!value.trim()) throw new Error("Enter a workflow name.");
        await save(value.trim());
        modal.close();
      },
      "primary",
    ),
  ]);
  control.select();
};

export const confirmDelete = (name, remove) => {
  const modal = dialog("Delete workflow", el("p", {}, `Delete “${name}” from your library?`), [
    button("Cancel", () => modal.close()),
    button(
      "Delete workflow",
      async () => {
        await remove();
        modal.close();
      },
      "stop",
    ),
  ]);
};
