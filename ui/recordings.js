import { actions, button, card, ctx, el, field, rpc, select } from "./dom.js";

export const recordings = async () => {
  let kind = "input";
  const editor = el("textarea", {
    class: "code",
    rows: 11,
    spellcheck: "false",
    "aria-label": "Recorded actions",
    placeholder: "Recorded actions appear here.",
  });
  const load = async () => {
    const data = await rpc("recording", { kind });
    editor.value = data ? JSON.stringify(data, null, 2) : "";
  };
  await load();
  const start = button("Record input", () => rpc("start", { kind: "record" }), "", "record");
  start.append(el("kbd", {}, ctx.settings.bindings.record));
  return el(
    "div",
    { class: "stack" },
    card(
      "Input recorder",
      el(
        "p",
        {},
        "Start recording, switch to your target, then press the Stop shortcut to finish.",
      ),
      actions(
        start,
        button("Play input", () => rpc("start", { kind: "replay" }), "primary", "play"),
      ),
    ),
    card(
      "Edit recording",
      field(
        "Recording",
        select(
          kind,
          [
            ["input", "Mouse and keyboard"],
            ["agent", "Decision agent"],
          ],
          async (v) => {
            if (!v) return;
            kind = v;
            await load();
          },
        ),
      ),
      editor,
      actions(
        button("Save recording", async () => {
          await rpc("saveRecording", { kind, data: JSON.parse(editor.value) });
        }),
        button("Reload", load),
        button("Replay", () =>
          rpc("start", { kind: kind === "agent" ? "decisionReplay" : "replay" }),
        ),
      ),
    ),
  );
};
