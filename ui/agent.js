import { conversation } from "./agent-chat.js";
import { currentTask, promptMenu } from "./agent-prompts.js";
import { composerOptions } from "./composer-options.js";
import {
  actions,
  areaName,
  button,
  check,
  ctx,
  el,
  field,
  guarded,
  icon,
  note,
  numeric,
  persist,
  rpc,
  select,
} from "./dom.js";
import { microphone } from "./microphone.js";
import { pick } from "./tools.js";

const scopeId = (scope) => [scope.type, scope.id, scope.pid].filter((v) => v != null).join("-");
export const runDraft = () => {
  const task = currentTask();
  return task.prompt.trim() && rpc("start", { kind: "agent", ...task });
};

export const agent = async () => {
  const chat = conversation();
  const prompt = el("textarea", {
    rows: 4,
    value: currentTask().prompt,
    placeholder: "Describe your task…",
    "aria-label": "Task prompt",
    required: true,
  });
  const prompts = await promptMenu(prompt, () => controls());

  const area = el("div", { class: "area-controls" });
  let display = "";
  let saving;
  const saveOption = (key, value) => {
    const write = async () => {
      await persist({ ...ctx.settings, [key]: value });
      ctx.settings[key] = value;
    };
    const request = Promise.resolve(saving)
      .catch(() => {})
      .then(write);
    saving = request;
    return request.finally(() => {
      if (saving === request) saving = undefined;
    });
  };
  const targets = () => {
    const monitors = ctx.targets.filter((t) => t.scope.type === "monitor");
    if (monitors.length === 1) display = String(monitors[0].scope.id);
    else if (!monitors.some((t) => String(t.scope.id) === display)) display = "";
    const items = [
      [{ type: "all" }, "All displays"],
      [{ type: "browser" }, "Configured browser"],
      ...ctx.targets.map((t) => [t.scope, t.name]),
    ];
    const stored = ctx.settings.scope;
    if (stored && !items.some(([s]) => scopeId(s) === scopeId(stored))) {
      items.push([stored, areaName(stored)]);
    }
    const scope = select(
      stored ? scopeId(stored) : "",
      items.map(([s, label]) => [scopeId(s), label]),
      async (value) => {
        try {
          await saveOption("scope", items.find(([s]) => scopeId(s) === value)?.[0] ?? null);
        } catch (e) {
          targets();
          throw e;
        }
      },
      "Choose a target",
    );
    const refresh = button("Refresh targets", () => ctx.refresh(), "quiet");
    const region = button("Draw region", () => pick(display, "region"), "quiet", "target");
    const displays = select(
      display,
      monitors.map((t) => [t.scope.id, t.name]),
      (v) => {
        display = v;
      },
      "Choose a display",
    );
    area.replaceChildren(
      field("Task area", scope),
      refresh,
      ...(monitors.length === 1 ? [] : [field("Region display", displays)]),
      region,
    );
  };
  targets();
  const delay = numeric(
    ctx.settings.actionDelayMs,
    guarded(async (value) => {
      try {
        await saveOption("actionDelayMs", value);
      } catch (error) {
        delay.value = ctx.settings.actionDelayMs ?? "";
        throw error;
      }
    }),
    { placeholder: "Optional", max: 604800000 },
  );
  const record = check("Record decisions for replay", ctx.settings.recordDecisions, async (on) => {
    try {
      await saveOption("recordDecisions", on);
    } catch (e) {
      record.querySelector("input").checked = ctx.settings.recordDecisions;
      throw e;
    }
  });
  const retries = numeric(
    ctx.settings.retries,
    guarded(async (value) => {
      try {
        await saveOption("retries", value);
      } catch (error) {
        retries.value = ctx.settings.retries ?? "";
        throw error;
      }
    }),
    { max: 1000 },
  );
  const replay = button(
    "Replay decisions",
    () => rpc("start", { kind: "decisionReplay" }),
    "quiet",
  );
  let submitting = false;
  let stopping = false;
  const running = () => ["agent", "decisionReplay"].includes(ctx.status.job);
  const run = el(
    "button",
    {
      type: "submit",
      class: "primary",
      onclick: guarded(async () => {
        if (run.type === "submit" || stopping) return;
        stopping = true;
        controls();
        try {
          await rpc("stopAgent");
        } finally {
          stopping = false;
          controls();
        }
      }),
    },
    icon("play"),
    "Run task",
  );
  const controls = () => {
    const active = running();
    const type = active ? "button" : "submit";
    if (run.type !== type) {
      run.type = type;
      run.className = active ? "stop" : "primary";
      run.replaceChildren(icon(active ? "stop" : "play"), active ? "Stop task" : "Run task");
    }
    run.disabled =
      submitting || stopping || (!active && (!!ctx.status.job || !prompt.value.trim()));
    replay.disabled = submitting || !!ctx.status.job;
  };
  const refresh = async () => {
    if (!composer.isConnected) return;
    controls();
    await chat.refresh();
  };
  const submit = async (text) => {
    if (submitting || ctx.status.job || !text.trim()) return;
    submitting = true;
    controls();
    try {
      await saving;
      await rpc("start", { kind: "agent", ...currentTask(), prompt: text });
      ctx.status = await rpc("status");
      note("");
      await chat.refresh();
    } finally {
      submitting = false;
      controls();
    }
  };
  const composer = el(
    "form",
    {
      class: "task-composer",
      "aria-label": "Task",
      onsubmit: guarded((event) => {
        event.preventDefault();
        if (run.type !== "submit" || run.disabled) return;
        return submit(prompt.value);
      }),
    },
    prompt,
    composerOptions([
      ["Target", "target", area],
      ["Timing & retries", "timer", field("Action delay (ms)", delay), field("Retries", retries)],
      ["Prompts", "prompt", prompts.element],
      ["Recording", "record", record, replay],
    ]),
    actions(actions(prompts.sensitivityButton, microphone(prompt)), run),
  );
  prompt.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      composer.requestSubmit();
    }
  });
  return {
    element: el("div", { class: "agent-chat" }, chat.element, composer),
    refresh,
    targets,
    shortcut: () => submit(prompt.value),
  };
};
