import { el, note, rpc } from "./dom.js";

export const exportWorkflow = async (plan) => {
  const result = await rpc("workflowExport", { id: plan.id });
  note(`Exported to ${result.path}`);
  return result.path;
};

export const importControl = (imported, failed) => {
  const input = el("input", {
    type: "file",
    accept: ".json,.clickcue.json,application/json",
    hidden: true,
    "aria-label": "Import workflow file",
  });
  input.addEventListener("change", async () => {
    try {
      const file = input.files[0];
      if (!file) return;
      if (file.size > 100_000_000) throw new Error("Workflow file exceeds 100 MB.");
      const plan = await rpc("workflowImport", JSON.parse(await file.text()));
      await imported(plan);
    } catch (error) {
      failed(error);
    } finally {
      input.value = "";
    }
  });
  return input;
};
