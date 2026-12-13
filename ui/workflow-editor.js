import { ctx, el, note, rpc } from "./dom.js";
import { graphCanvas } from "./workflow-canvas.js";
import { confirmDelete, renameDialog } from "./workflow-dialogs.js";
import {
  addNode,
  arrange,
  connect,
  findNode,
  normalize,
  removeNode,
} from "./workflow-graph-model.js";
import { inspector } from "./workflow-inspector.js";
import { inputBar, inputsDialog, textOperation } from "./workflow-inputs.js";
import { nodePalette } from "./workflow-palette.js";
import { clearPreviews } from "./workflow-node.js";
import { createSession } from "./workflow-session.js";
import { targetDialog } from "./workflow-target.js";
import { toolbar } from "./workflow-toolbar.js";
import { exportWorkflow } from "./workflow-transfer.js";

export const editorView = async (initial, back) => {
  const defaults = await rpc("workflowDefaults");
  const original = JSON.stringify(initial);
  normalize(initial, defaults);
  if (original !== JSON.stringify(initial)) await rpc("workflowSave", initial);
  const element = el("section", { class: "wf-editor" });
  const workbench = el("div", { class: "wf-workbench" });
  const activity = el("div", { class: "wf-activity", role: "status" }, "Ready");
  let graph;
  let controls;
  let inputs;
  let properties;
  let selection = null;
  let edge = null;
  let starting = false;
  let intent = 0;
  let disposed = false;
  let idleStatus;
  const locked = () => starting || !!ctx.status.job;
  const session = createSession(
    initial,
    () => {
      if (disposed) return;
      graph.render();
      inputs?.update(locked());
      updateControls();
    },
    (text, error) => controls?.saved(text, error),
  );
  const updateControls = () => {
    controls.update({
      running: ["workflow", "workflow test"].includes(ctx.status.job),
      locked: locked(),
      starting,
      status: ctx.status,
      canUndo: session.canUndo,
      canRedo: session.canRedo,
    });
    inputs?.update(locked());
  };
  const edit = (change) => {
    if (!locked()) session.edit(change);
  };
  const showProperties = () => {
    properties?.element.remove();
    properties = null;
    const node = findNode(session.plan, selection);
    if (!node && !edge) return;
    properties = inspector(session.plan, node, edge, {
      changed: () => {
        if (!locked()) session.commit();
      },
      locked,
      close: () => {
        selection = null;
        edge = null;
        showProperties();
      },
      remove: (id) => {
        edit((plan) => removeNode(plan, id));
        selection = null;
        showProperties();
      },
      disconnect: (id, port) => {
        edit((plan) => connect(plan, id, port, null));
        edge = null;
        showProperties();
      },
      test: async (condition) => {
        if (locked()) return;
        idleStatus = null;
        const request = ++intent;
        starting = true;
        updateControls();
        try {
          await session.flush();
          const frame = await rpc("workflowCapture", { scope: session.plan.scope });
          if (request !== intent) return;
          const plan = {
            ...session.plan,
            conditions: [condition],
            steps: [],
            interrupts: [],
            entry: "",
          };
          await rpc("workflowTest", { plan, image: frame.image });
          if (request !== intent) await rpc("stop");
        } finally {
          starting = false;
          ctx.status = await rpc("status");
          updateControls();
        }
      },
    });
    workbench.append(properties.element);
  };
  const history = (direction) => {
    if (locked()) return;
    session.history(direction);
    showProperties();
  };
  const add = (position = graph.center(), pending = null) => {
    if (locked()) return;
    graph.cancel();
    nodePalette((type) => {
      edit((plan) => {
        const node = addNode(plan, type, position, defaults);
        selection = node.id;
        edge = null;
        if (pending) connect(plan, pending.from, pending.key, node.id);
      });
      graph.select(selection);
    });
  };
  graph = graphCanvas({
    plan: () => session.plan,
    locked,
    changed: () => {
      if (!locked()) session.commit();
    },
    add,
    history,
    move: (id, position) =>
      edit((plan) => {
        findNode(plan, id).position = position;
      }),
    select: (id, connection) => {
      selection = id;
      edge = connection;
      showProperties();
    },
    connect: (from, port, to) => {
      edit((plan) => connect(plan, from, port, to));
      showProperties();
    },
    remove: ({ id, edge }) => {
      edit((plan) => (edge ? connect(plan, edge.from, edge.key, null) : removeNode(plan, id)));
      selection = null;
      showProperties();
    },
  });
  const save = async () => {
    document.activeElement?.blur();
    session.commit();
    await session.flush();
    controls.saved("Saved");
  };
  controls = toolbar(() => session.plan, {
    save,
    back: async () => {
      await session.close();
      back();
    },
    add: () => add(),
    inputs: () =>
      inputsDialog(session.plan, async (values) => {
        edit((plan) => {
          for (const node of plan.steps) {
            if (!node.textInput || values.some((item) => item.id === node.textInput)) continue;
            const operation = textOperation(node);
            if (operation) {
              operation.text = plan.inputs.find((item) => item.id === node.textInput)?.value ?? "";
            }
            node.textInput = null;
          }
          for (const condition of plan.conditions) {
            const id = condition.textInput;
            if (!id || values.some((item) => item.id === id)) continue;
            condition.detector.text = plan.inputs.find((item) => item.id === id)?.value ?? "";
            condition.textInput = null;
          }
          plan.inputs = values;
        });
        await session.flush();
        showProperties();
      }),
    history,
    target: () =>
      targetDialog(session.plan, async (values) => {
        edit((plan) => Object.assign(plan, values));
        await session.flush();
      }),
    rename: () =>
      renameDialog(session.plan.name, async (name) => {
        edit((plan) => {
          plan.name = name;
        });
        await session.flush();
      }),
    export: async () => {
      await session.flush();
      await exportWorkflow(session.plan);
    },
    arrange: () => {
      edit(arrange);
      graph.fit();
    },
    remove: () =>
      confirmDelete(session.plan.name, async () => {
        await session.close();
        await rpc("workflowDelete", { id: session.plan.id });
        back();
      }),
    toggle: async () => {
      if (starting || ["workflow", "workflow test"].includes(ctx.status.job)) {
        intent++;
        starting = false;
        await rpc("stop");
      } else {
        note("");
        const request = ++intent;
        starting = true;
        updateControls();
        try {
          await session.flush();
          if (request !== intent) return;
          idleStatus = null;
          await rpc("workflowRun", { id: session.plan.id });
          if (request !== intent) await rpc("stop");
        } finally {
          starting = false;
          ctx.status = await rpc("status");
          updateControls();
        }
      }
      ctx.status = await rpc("status");
      updateControls();
    },
  });
  workbench.append(graph.element);
  inputs = inputBar(
    () => session.plan,
    () => {
      if (!locked()) session.commit();
    },
  );
  controls.element.append(inputs.element);
  element.append(controls.element, workbench, activity);
  updateControls();
  element.addEventListener("keydown", (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
      event.preventDefault();
      if (!locked()) save().catch(note);
    }
  });
  return {
    element,
    refresh: async () => {
      const key = ctx.status.job ? null : JSON.stringify(ctx.status);
      if (key && key === idleStatus) return;
      const report = await rpc("workflowStatus");
      idleStatus = key;
      if (disposed) return;
      updateControls();
      const same = report.workflow === session.plan.id;
      graph.activity(same && ctx.status.job === "workflow" ? report : null);
      properties?.update(same ? report : null);
      const status = ctx.status;
      activity.classList.toggle("error", status.phase === "failed");
      activity.textContent = status.job
        ? `${same ? report.step || "Starting…" : status.job} · ${report.actions} actions`
        : status.phase === "failed"
          ? status.message
          : same && report.frames
            ? `${status.message || "Ready"} · ${report.actions} actions · ` +
              `Capture ${report.captureMs.toFixed(1)} ms · ` +
              `Detection ${report.detectionMs.toFixed(1)} ms`
            : "Ready · Add nodes, connect a path from Start, then Run.";
    },
    dispose: () => {
      disposed = true;
      graph.dispose();
      clearPreviews();
      session.detach();
      session.flush().catch(note);
    },
  };
};
