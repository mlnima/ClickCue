import { actions, button, el, input, note, rpc } from "./dom.js";
import { confirmDelete } from "./workflow-dialogs.js";
import { exportWorkflow, importControl } from "./workflow-transfer.js";

export const libraryView = async (open) => {
  let library = await rpc("workflowList");
  const root = el("section", { class: "wf-library" });
  const list = el("div", { class: "wf-library-list" });
  const file = importControl(open, note);
  const render = (query = "") => {
    list.replaceChildren();
    for (const plan of library.filter((item) =>
      item.name.toLowerCase().includes(query.toLowerCase()),
    )) {
      const load = () => open(structuredClone(plan));
      const menu = el(
        "details",
        { class: "wf-library-menu" },
        el("summary", { "aria-label": `${plan.name} options` }, "···"),
        button("Export", () => exportWorkflow(plan)),
        button(
          "Delete",
          () =>
            confirmDelete(plan.name, async () => {
              await rpc("workflowDelete", { id: plan.id });
              library = await rpc("workflowList");
              render();
            }),
          "stop",
        ),
      );
      list.append(
        el(
          "div",
          { class: "wf-library-item" },
          button(
            el(
              "span",
              {},
              el("strong", {}, plan.name),
              el(
                "small",
                {},
                `${plan.steps.length} nodes · ${plan.conditions.length} visual conditions`,
              ),
            ),
            load,
            "wf-library-open",
          ),
          button("Load", load),
          menu,
        ),
      );
    }
    if (!library.length)
      list.append(
        el(
          "div",
          { class: "wf-empty" },
          el("div", { class: "wf-empty-symbol", "aria-hidden": true }, "○ ── ◇ ── ○"),
          el("h2", {}, "Build a flow you can see"),
          el("p", {}, "Start with a node. Add an image or text check. Connect what happens next."),
          el("p", {}, "Use a branch for errors, or connect back to an earlier node to retry."),
        ),
      );
    else if (!list.children.length) list.append(el("p", {}, "No workflows match your search."));
  };
  const search = input("", render, {
    placeholder: "Find a workflow…",
    "aria-label": "Find a workflow",
  });
  search.addEventListener("input", () => render(search.value));
  root.append(
    el(
      "div",
      { class: "wf-library-heading" },
      el(
        "div",
        {},
        el("h2", {}, "Your workflows"),
        el("p", {}, "Open a flow, or build a new one."),
      ),
      actions(
        file,
        button("Import", () => file.click()),
        button(
          "New workflow",
          async () => {
            const plan = (await rpc("workflowDefaults")).workflow;
            const base = plan.name;
            for (let n = 2; library.some((item) => item.name === plan.name); n++)
              plan.name = `${base} ${n}`;
            await rpc("workflowSave", plan);
            await open(plan);
          },
          "primary",
          "play",
        ),
      ),
    ),
    search,
    list,
  );
  render();
  return root;
};
