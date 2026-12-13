import { actions, button, el } from "./dom.js";

export const promptDialog = ({ title, content, submit, submitLabel = "Save" }) => {
  const opener = document.activeElement;
  const error = el("p", { role: "alert", hidden: true });
  const panel = el("fieldset", { class: "dialog-fields" });
  const modal = el("dialog", { class: "prompt-dialog", "aria-label": title });
  let busy = false;
  const form = el("form", {
    class: "stack",
    onsubmit: async (event) => {
      event.preventDefault();
      if (busy || !submit) return;
      busy = true;
      panel.disabled = true;
      error.hidden = true;
      try {
        await submit();
        modal.close();
      } catch (e) {
        error.textContent = String(e);
        error.hidden = false;
      } finally {
        busy = false;
        panel.disabled = false;
      }
    },
  });
  panel.append(
    content,
    error,
    actions(
      button(submit ? "Cancel" : "Close", () => modal.close()),
      submit ? el("button", { type: "submit", class: "primary" }, submitLabel) : null,
    ),
  );
  form.append(panel);
  modal.append(el("h2", {}, title), form);
  modal.addEventListener("cancel", (event) => {
    if (busy) event.preventDefault();
  });
  modal.addEventListener("close", () => {
    modal.remove();
    if (opener?.isConnected) opener.focus();
  });
  document.body.append(modal);
  modal.showModal();
  return modal;
};
