import { actions, button, el, field, guarded, rpc } from "./dom.js";
import { promptDialog } from "./prompt-dialog.js";

export const exportPromptJson = (prompts) => {
  const text = JSON.stringify({ version: 1, prompts }, null, 2);
  const output = el("textarea", {
    class: "code",
    rows: 12,
    readonly: true,
    value: text,
    "aria-label": "Prompt JSON",
  });
  const status = el("p", { role: "status" });
  const download = () => {
    const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
    const link = el("a", {
      href: url,
      download: prompts.length === 1 ? "prompt.json" : "prompts.json",
    });
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 60000);
  };
  return promptDialog({
    title: prompts.length === 1 ? "Export prompt" : "Export all prompts",
    content: el(
      "div",
      { class: "stack" },
      output,
      actions(
        button("Download JSON", download),
        button("Copy JSON", async () => {
          await navigator.clipboard.writeText(text);
          status.textContent = "JSON copied.";
        }),
      ),
      status,
    ),
  });
};

export const importPromptJson = (single, receive) => {
  const text = el("textarea", {
    class: "code",
    rows: 10,
    required: true,
    placeholder: "Paste exported prompt JSON here, or choose a JSON file above.",
  });
  const file = el("input", { type: "file", accept: ".json,application/json" });
  const error = el("p", { role: "alert", hidden: true });
  file.addEventListener(
    "change",
    guarded(async () => {
      error.hidden = true;
      const selected = file.files?.[0];
      if (!selected) return;
      try {
        if (selected.size > 16 * 1024 * 1024) throw new Error("Prompt JSON exceeds 16 MB.");
        text.value = await selected.text();
      } catch (e) {
        error.textContent = String(e);
        error.hidden = false;
      }
    }),
  );
  return promptDialog({
    title: single ? "Import prompt" : "Import prompts",
    content: el(
      "div",
      { class: "stack" },
      field("JSON file", file),
      field("JSON", text),
      error,
      el(
        "p",
        {},
        single
          ? "Load one prompt into the editor. Save it to keep the imported values."
          : "Imported prompts are added to your library. Duplicate names receive a number.",
      ),
    ),
    submitLabel: "Import JSON",
    submit: async () => {
      const prompts = await rpc("parsePrompts", { text: text.value });
      if (single && prompts.length !== 1) throw new Error("Choose JSON containing one prompt.");
      await receive(prompts, text.value);
    },
  });
};
