import { card, el, field, input, rpc } from "./dom.js";

export const workflowSettings = async (draft) => {
  const location = await rpc("workflowExportFolder").then(
    (folder) => `Current export folder: ${folder}`,
    (error) => String(error),
  );
  return card(
    "Workflow exports",
    field(
      "Export folder",
      input(
        draft.workflowExportDir,
        (value) => {
          draft.workflowExportDir = value.trim() || null;
        },
        { placeholder: "Use the system Downloads folder" },
      ),
    ),
    el("p", {}, "Leave empty to use Downloads. Apply settings to change the export location."),
    el("p", { class: "wf-export-path" }, location),
    el("p", {}, "Exports include the graph, inputs, and images. Existing files are kept."),
  );
};
