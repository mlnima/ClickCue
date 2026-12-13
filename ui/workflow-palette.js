import { button, el, input } from "./dom.js";
import { palette } from "./workflow-graph-model.js";
import { dialog } from "./workflow-dialogs.js";

export const nodePalette = (add) => {
  const list = el("div", { class: "wf-palette-list" });
  let modal;
  const render = (search = "") => {
    list.replaceChildren();
    let category;
    for (const [type, name, description, group] of palette) {
      if (!`${name} ${description}`.toLowerCase().includes(search.toLowerCase())) continue;
      if (category !== group) {
        list.append(el("h3", {}, group));
        category = group;
      }
      const item = button(
        el("span", {}, el("strong", {}, name), el("small", {}, description)),
        () => {
          modal.close();
          add(type);
        },
        "wf-palette-item",
      );
      item.dataset.nodeType = type;
      list.append(item);
    }
    if (!list.children.length) list.append(el("p", {}, "No matching nodes."));
  };
  const search = input("", render, { placeholder: "Search nodes…", "aria-label": "Search nodes" });
  search.addEventListener("input", () => render(search.value));
  render();
  modal = dialog("Add a node", el("div", { class: "wf-palette" }, search, list));
  search.focus();
};
