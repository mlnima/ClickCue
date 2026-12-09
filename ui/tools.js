import {
  actions,
  button,
  card,
  ctx,
  el,
  field,
  icon,
  input,
  numeric,
  persist,
  row,
  rpc,
  select,
} from "./dom.js";

const interval = (plan) => {
  const units = [
    ["Hours", 3600000, 168],
    ["Minutes", 60000, 59],
    ["Seconds", 1000, 59],
    ["Milliseconds", 1, 999],
  ];
  const values = units.map(([, unit], i) => {
    const total = Math.floor(plan.intervalMs / unit);
    return i ? total % (units[i - 1][1] / unit) : total;
  });
  const rhythm = el("div", { class: "timing-track", "aria-hidden": "true" });
  const plot = () => {
    const period = Math.min(96, Math.max(12, 12 * Math.log10(1 + plan.intervalMs)));
    rhythm.style.setProperty("--period", period + "px");
  };
  plot();
  const inputs = units.map(([label, , max], i) =>
    field(
      label,
      numeric(
        values[i],
        (v) => {
          values[i] = v ?? 0;
          plan.intervalMs = values.reduce((total, x, j) => total + x * units[j][1], 0);
          plot();
        },
        { max },
      ),
    ),
  );
  return el(
    "section",
    { class: "interval" },
    el("h2", {}, icon("timer"), "Interval"),
    el("div", { class: "digits" }, inputs),
    rhythm,
  );
};

const repeat = (plan) => {
  const count = numeric(
    plan.repeat,
    (v) => {
      plan.repeat = v;
    },
    { min: 1, placeholder: "Count" },
  );
  count.disabled = plan.repeat === null;
  const mode = select(
    plan.repeat === null ? "until" : "count",
    [
      ["until", "Until stopped"],
      ["count", "Fixed count"],
    ],
    (v) => {
      count.disabled = v !== "count";
      if (v === "count") {
        plan.repeat = Number(count.value) || 1;
        count.value = plan.repeat;
      } else plan.repeat = null;
    },
  );
  return card("Repeat", row(field("Run mode", mode), field("Repetitions", count)));
};

export const pick = async (id, mode) => {
  if (!id) throw new Error("Select the display to pick on.");
  await persist();
  await rpc("pick", { id: Number(id), mode });
};

const cursor = (plan) => {
  const displays = ctx.targets.filter((t) => t.scope.type === "monitor");
  let display = displays.length === 1 ? String(displays[0].scope.id) : "";
  const editor = el("div");
  const draw = () => {
    editor.replaceChildren();
    if (!plan.point) return;
    editor.append(
      row(
        field(
          "X",
          numeric(
            plan.point.x,
            (n) => {
              plan.point.x = n;
            },
            { min: -2147483648 },
          ),
        ),
        field(
          "Y",
          numeric(
            plan.point.y,
            (n) => {
              plan.point.y = n;
            },
            { min: -2147483648 },
          ),
        ),
      ),
      row(
        field(
          "Display",
          select(
            display,
            displays.map((t) => [t.scope.id, t.name]),
            (v) => {
              display = v;
            },
          ),
        ),
        button("Pick on screen", () => pick(display, "point"), "", "target"),
      ),
    );
  };
  draw();
  return card(
    "Cursor position",
    field(
      "Position",
      select(
        plan.point ? "fixed" : "current",
        [
          ["current", "Current cursor location"],
          ["fixed", "Fixed screen point"],
        ],
        (v) => {
          plan.point = v === "fixed" ? plan.point || { x: 0, y: 0 } : null;
          draw();
        },
      ),
    ),
    editor,
  );
};

export const tool = (kind) => {
  const isClick = kind === "click";
  const plan = ctx.settings[kind];
  const body = isClick
    ? [
        field(
          "Mouse button",
          select(
            plan.button,
            ["Left", "Right", "Middle"].map((v) => [v, v]),
            (v) => {
              plan.button = v;
            },
          ),
        ),
        field(
          "Click type",
          select(
            String(plan.clicks),
            [
              [1, "Single"],
              [2, "Double"],
              [3, "Triple"],
            ],
            (v) => {
              plan.clicks = Number(v);
            },
          ),
        ),
      ]
    : [
        field(
          "Key or physical scan code",
          input(plan.key, (v) => {
            plan.key = v;
          }),
          "Examples include Space, w and scan:17.",
        ),
      ];
  body.push(
    field(
      "Hold duration (ms)",
      numeric(
        plan.holdMs,
        (v) => {
          plan.holdMs = v;
        },
        { max: 60000 },
      ),
    ),
  );
  const start = button(
    isClick ? "Start clicking" : "Start pressing",
    async () => {
      await persist();
      await rpc("start", { kind });
    },
    "primary",
    "play",
  );
  start.append(el("kbd", {}, ctx.settings.bindings[kind]));
  const content = el(
    "div",
    { class: "stack" },
    interval(plan),
    el(
      "div",
      { class: "columns" },
      card(isClick ? "Mouse action" : "Key action", ...body),
      el("div", { class: "stack" }, repeat(plan), isClick ? cursor(plan) : null),
    ),
    actions(start),
  );
  content.addEventListener("change", () => {
    if (!content.querySelector(":invalid"))
      persist().catch((e) => {
        import("./dom.js").then(({ note }) => note(e));
      });
  });
  return content;
};
