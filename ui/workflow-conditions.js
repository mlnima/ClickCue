import { actions, button, check, el, field, guarded, input, numeric, rpc, select } from "./dom.js";
import { capture } from "./workflow-capture.js";
import { referenceImage } from "./workflow-node.js";

export const conditionEditor = (plan, condition, changed) => {
  const body = el("div", { class: "wf-condition" });
  const detector = condition.detector;
  const image = detector.type === "image";
  const refresh = () => {
    body.replaceChildren();
    if (image) {
      const preview = el("div", { class: "wf-reference" });
      if (detector.template)
        referenceImage(detector.template)
          .then((src) => preview.replaceChildren(el("img", { src, alt: "Reference image" })))
          .catch((error) => {
            preview.textContent = String(error);
          });
      else preview.append(el("span", {}, "Choose the image this node should find"));
      const upload = el("input", {
        type: "file",
        accept: "image/png,image/jpeg",
        hidden: true,
        "aria-label": "Reference image file",
      });
      const setImage = async (data, size = null) => {
        detector.template = await rpc("workflowImage", { image: data });
        condition.referenceSize = size;
        changed();
        refresh();
      };
      upload.addEventListener(
        "change",
        guarded(async () => {
          const file = upload.files[0];
          if (!file) return;
          if (file.size > 18_000_000) throw new Error("Choose an image smaller than 18 MB.");
          const reader = new FileReader();
          const data = await new Promise((resolve, reject) => {
            reader.onload = () => resolve(reader.result);
            reader.onerror = reject;
            reader.readAsDataURL(file);
          });
          await setImage(data.split(",")[1]);
        }),
      );
      body.append(
        preview,
        actions(
          upload,
          button(detector.template ? "Replace image" : "Choose image", () => upload.click()),
          button("Capture", async () => {
            const selection = await capture(plan.scope, "template");
            if (selection) await setImage(selection.image, selection.referenceSize);
          }),
        ),
      );
    } else {
      if (plan.inputs.length) {
        body.append(
          field(
            "Search using input",
            select(
              condition.textInput,
              plan.inputs.map((item) => [item.id, item.label]),
              (value) => {
                condition.textInput = value || null;
                changed();
                refresh();
              },
              "Use fixed text",
            ),
          ),
        );
      }
      if (!condition.textInput)
        body.append(
          field(
            "Text to find",
            input(
              detector.text,
              (value) => {
                detector.text = value;
                changed();
              },
              { placeholder: "A word or phrase on the screen" },
            ),
          ),
        );
      body.append(
        check("Exact word or line", detector.exact, (value) => {
          detector.exact = value;
          changed();
        }),
      );
    }
    const region = condition.region;
    body.append(
      el(
        "div",
        { class: "wf-search-region" },
        el("span", {}, "Search area"),
        button(region ? "Selected region" : "Whole target", async () => {
          const selection = await capture(plan.scope, "region");
          if (selection) {
            condition.region = selection.region;
            changed();
            refresh();
          }
        }),
        region
          ? button("Reset", () => {
              condition.region = null;
              changed();
              refresh();
            })
          : null,
      ),
    );
    const advanced = el("details", {}, el("summary", {}, "Match options"));
    if (image)
      advanced.append(
        field(
          "Similarity (%)",
          numeric(
            detector.threshold * 100,
            (value) => {
              detector.threshold = value === null ? null : value / 100;
              changed();
            },
            { min: 0, max: 100, step: 0.1 },
          ),
        ),
        field(
          "Image scales (%)",
          input(detector.scales.map((v) => v * 100).join(", "), (value) => {
            detector.scales = value.split(",").map((n) => Number(n.trim()) / 100);
            changed();
          }),
          "Use more than one scale if the image can appear at different sizes.",
        ),
      );
    else
      advanced.append(
        check("Case sensitive", detector.caseSensitive, (value) => {
          detector.caseSensitive = value;
          changed();
        }),
      );
    advanced.append(
      field(
        "Match must persist (ms)",
        numeric(condition.stableMs, (value) => {
          condition.stableMs = value;
          changed();
        }),
      ),
      check("Invert match", condition.absent, (value) => {
        condition.absent = value;
        changed();
      }),
    );
    body.append(advanced);
  };
  refresh();
  return body;
};
