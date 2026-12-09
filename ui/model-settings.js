import { actions, button, card, ctx, el, field, input, row, rpc, select } from "./dom.js";
import { textField, numField } from "./settings-fields.js";

export const modelSettings = async (draft, redraw, apply) => {
  const installed = await rpc("modelFiles");
  const active = draft.models.find((m) => m.url === draft.selectedModel);
  const device = el("div", { class: "row" });
  if (active?.format === "gguf") {
    const renderDevices = async (detect) => {
      let devices = [];
      let error;
      try {
        const saved = ctx.settings.models.find((m) => m.url === active.url);
        if (active.runner !== (saved?.runner ?? ""))
          throw new Error("Apply the runner change to detect its devices.");
        devices = await rpc("modelDevices", { url: active.url, detect });
      } catch (e) {
        error = String(e);
      }
      const options = [["cpu", "CPU"], ...devices.map((d) => [d.id, d.name + " (" + d.id + ")"])];
      const id = draft.modelDevice;
      if (id && !options.some(([key]) => key === id)) options.push([id, id + " (unavailable)"]);
      device.replaceChildren(
        field(
          "Inference device",
          select(id, options, (v) => (draft.modelDevice = v || null), "Automatic"),
        ),
        button("Detect GPUs", () => renderDevices(true)),
        ...(error ? [el("small", { role: "alert" }, error)] : []),
      );
    };
    await renderDevices(false);
  }
  const list = draft.models.map((m) => {
    const name = m.url.split("/").filter(Boolean).slice(-2).join("/");
    const remove = async () => {
      draft.models = draft.models.filter((r) => r !== m);
      if (draft.selectedModel === m.url) draft.selectedModel = null;
      await redraw();
    };
    return el(
      "div",
      { class: "model" },
      el("strong", {}, name),
      el("small", {}, m.format.toUpperCase() + (installed.includes(m.url) ? " · Downloaded" : "")),
      textField(
        m.format === "gguf" ? "Inference executable override" : "Native System One executable",
        m,
        "runner",
        { placeholder: m.format === "gguf" ? "Managed llama-server" : "Absolute executable path" },
      ),
      actions(
        button("Remove repository", remove),
        installed.includes(m.url)
          ? button("Delete downloaded files", async () => {
              await apply();
              await rpc("deleteModel", { url: m.url });
            })
          : null,
      ),
    );
  });
  const url = input("", () => {}, { placeholder: "https://huggingface.co/owner/model" });
  let format = "";
  return el(
    "div",
    { class: "stack" },
    card(
      "Decision model",
      field(
        "Active repository",
        select(
          draft.selectedModel,
          draft.models.map((m) => [m.url, m.url.split("/").pop()]),
          async (v) => {
            draft.selectedModel = v || null;
            await redraw();
          },
        ),
      ),
      device,
      numField("Context window (tokens)", draft, "context", { min: 512, max: 128000 }),
      actions(
        button("Download selected model", async () => {
          await apply();
          await rpc("start", { kind: "download" });
        }),
      ),
    ),
    card(
      "Model repositories",
      list,
      row(
        field("Repository URL", url),
        field(
          "Format",
          select(
            "",
            [
              ["gguf", "GGUF"],
              ["onnx", "ONNX"],
              ["mlx", "MLX"],
            ],
            (v) => {
              format = v;
            },
          ),
        ),
      ),
      button("Add repository", async () => {
        if (!format || !url.value.trim())
          throw new Error("Enter a repository URL and choose its format.");
        const address = url.value.trim().replace(/\/+$/, "");
        if (draft.models.some((m) => m.url === address))
          throw new Error("Repository already exists.");
        draft.models.push({ url: address, format, runner: "" });
        await redraw();
      }),
    ),
  );
};
