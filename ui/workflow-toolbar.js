import { areaName, button, ctx, el, icon } from "./dom.js";

export const toolbar = (plan, handlers) => {
  const saved = el("span", { class: "wf-save-state", role: "status" }, "All changes saved");
  const name = button(plan().name, handlers.rename, "wf-name");
  name.setAttribute("aria-label", "Rename workflow");
  const target = button("", handlers.target, "wf-target", "target");
  target.setAttribute("aria-label", "Choose target");
  const run = button("Run", handlers.toggle, "primary wf-run", "play");
  const menu = el(
    "details",
    { class: "wf-menu" },
    el("summary", { "aria-label": "Workflow menu" }, "···"),
  );
  const command = (label, action, css = "") =>
    button(
      label,
      async () => {
        menu.open = false;
        await action();
      },
      css,
    );
  menu.append(
    command("Rename", handlers.rename),
    command("Export workflow", handlers.export),
    command("Arrange nodes", handlers.arrange),
    command("Delete workflow", handlers.remove, "stop"),
  );
  const undo = button("↶", () => handlers.history("undo"), "wf-icon-button");
  undo.setAttribute("aria-label", "Undo");
  undo.title = "Undo · Ctrl+Z";
  const redo = button("↷", () => handlers.history("redo"), "wf-icon-button");
  redo.setAttribute("aria-label", "Redo");
  redo.title = "Redo · Ctrl+Shift+Z";
  const add = button("Add node", handlers.add, "wf-add");
  const inputs = button("Inputs", handlers.inputs);
  const save = button("Save", handlers.save);
  save.title = "Save workflow · Ctrl+S";
  const load = button("Load", handlers.back);
  load.title = "Save changes and choose a saved workflow";
  const element = el(
    "div",
    { class: "wf-toolbar" },
    el(
      "div",
      { class: "wf-toolbar-main" },
      button("‹ Workflows", handlers.back, "wf-back"),
      el("div", { class: "wf-document" }, name, saved),
      target,
      run,
      menu,
    ),
    el(
      "div",
      { class: "wf-toolbar-tools" },
      add,
      inputs,
      undo,
      redo,
      save,
      load,
      el("span", { class: "wf-toolbar-tip" }, "Outputs → inputs. Connect back to repeat."),
    ),
  );
  return {
    element,
    saved: (text, error = false) => {
      saved.textContent = text;
      saved.classList.toggle("error", error);
    },
    update: ({ running, locked, starting, status, canUndo, canRedo }) => {
      name.textContent = plan().name;
      target.replaceChildren(
        icon("target"),
        el("span", {}, plan().scope ? areaName(plan().scope) : "Choose target"),
      );
      target.title = areaName(plan().scope);
      const active = running || starting;
      const label = status.phase === "stopping" && active ? "Stopping…" : active ? "Stop" : "Run";
      run.replaceChildren(icon(active ? "stop" : "play"), el("span", {}, label));
      run.setAttribute("aria-label", label);
      if (ctx.settings.bindings.workflow) run.append(el("kbd", {}, ctx.settings.bindings.workflow));
      run.classList.toggle("stop", active);
      run.disabled = status.phase === "stopping" || (locked && !active);
      for (const control of [
        name,
        target,
        add,
        inputs,
        save,
        load,
        ...menu.querySelectorAll("button"),
      ])
        control.disabled = locked;
      undo.disabled = locked || !canUndo;
      redo.disabled = locked || !canRedo;
    },
  };
};
