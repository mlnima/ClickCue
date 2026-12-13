import { actions, button, ctx, el, field, numeric, rpc, select } from "./dom.js";
import { capture } from "./workflow-capture.js";
import { dialog } from "./workflow-dialogs.js";

export const targetDialog = (plan, apply) => {
  const draft = structuredClone(plan);
  const body = el("div", { class: "wf-settings" });
  let modal;
  const render = () => {
    const signature = (scope) => JSON.stringify(scope);
    const targets = [
      [{ type: "all" }, "All displays"],
      ...ctx.targets.map((t) => [t.scope, t.name]),
    ];
    if (draft.scope && !targets.some(([scope]) => signature(scope) === signature(draft.scope)))
      targets.push([
        draft.scope,
        draft.scope.type === "region" ? "Selected region" : "Unavailable target",
      ]);
    const target = select(
      draft.scope ? signature(draft.scope) : "",
      targets.map(([scope, name]) => [signature(scope), name]),
      (value) => {
        draft.scope = value ? JSON.parse(value) : null;
      },
      "Choose a target",
    );
    target.setAttribute("aria-label", "Task area");
    const advanced = el(
      "details",
      {},
      el("summary", {}, "Timing and limits"),
      field(
        "Image check interval (ms)",
        numeric(
          draft.scanMs,
          (v) => {
            draft.scanMs = v;
          },
          { min: 1 },
        ),
      ),
      field(
        "Text check interval (ms)",
        numeric(
          draft.ocrMs,
          (v) => {
            draft.ocrMs = v;
          },
          { min: 1 },
        ),
      ),
      field(
        "Action limit",
        numeric(
          draft.maxSteps,
          (v) => {
            draft.maxSteps = v;
          },
          { min: 1, placeholder: "Unlimited" },
        ),
      ),
    );
    body.replaceChildren(
      field("Window or screen", target),
      actions(
        button("Refresh", async () => {
          ctx.targets = await rpc("targets");
          render();
        }),
        button("Select screen region", async () => {
          if (draft.scope?.type !== "monitor") throw new Error("Choose a display first.");
          const selection = await capture(draft.scope, "region");
          if (!selection) return;
          const display = ctx.targets.find((t) => signature(t.scope) === signature(draft.scope));
          draft.scope = {
            type: "region",
            id: draft.scope.id,
            rect: {
              ...selection.pixels,
              x: selection.pixels.x + display.rect.x,
              y: selection.pixels.y + display.rect.y,
            },
          };
          render();
        }),
      ),
      el("p", {}, "Every node observes and acts inside this target."),
      advanced,
    );
  };
  render();
  modal = dialog("Workflow target", body, [
    button("Cancel", () => modal.close()),
    button(
      "Apply",
      async () => {
        await apply({
          scope: draft.scope,
          scanMs: draft.scanMs,
          ocrMs: draft.ocrMs,
          maxSteps: draft.maxSteps,
        });
        modal.close();
      },
      "primary",
    ),
  ]);
};
