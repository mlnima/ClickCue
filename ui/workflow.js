import { el, note } from "./dom.js";
import { editorView } from "./workflow-editor.js";
import { libraryView } from "./workflow-library.js";
import { activeSession } from "./workflow-session.js";

export const workflow = async () => {
  const root = el("div", { class: "workflow" });
  let editor;
  const library = async () => {
    editor?.dispose();
    editor = null;
    root.replaceChildren(await libraryView(open));
  };
  const open = async (plan) => {
    editor?.dispose();
    editor = await editorView(plan, () => library().catch(note));
    root.replaceChildren(editor.element);
  };
  const active = activeSession();
  if (active) {
    await active.flush();
    await open(structuredClone(active.plan));
  } else await library();
  return {
    element: root,
    refresh: async () => editor?.refresh(),
    targets: async () => editor?.refresh(),
    dispose: () => editor?.dispose(),
  };
};
