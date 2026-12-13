import { rpc } from "./dom.js";

let active;
export const activeSession = () => active;
export const runWorkflowDraft = async () => {
  document.activeElement?.blur();
  if (!active?.plan) throw new Error("Open a workflow first.");
  await active.flush();
  await rpc("workflowRun", { id: active.plan.id });
};

export const createSession = (initial, changed, status) => {
  let plan = initial;
  let previous = JSON.stringify(plan);
  let timer;
  let queue = Promise.resolve();
  let revision = 0;
  let saved = 0;
  const past = [];
  const future = [];
  const flush = async () => {
    clearTimeout(timer);
    if (saved === revision) return queue;
    const version = revision;
    const snapshot = structuredClone(plan);
    status("Saving…");
    queue = queue
      .catch(() => {})
      .then(async () => {
        await rpc("workflowSave", snapshot);
        saved = version;
        if (saved === revision) status("All changes saved");
      });
    return queue;
  };
  const schedule = () => {
    revision++;
    clearTimeout(timer);
    status("Unsaved changes");
    timer = setTimeout(() => flush().catch((error) => status(String(error), true)), 450);
    changed();
  };
  const commit = () => {
    const next = JSON.stringify(plan);
    if (next === previous) return;
    past.push(previous);
    if (past.length > 50) past.shift();
    future.length = 0;
    previous = next;
    schedule();
  };
  const history = (direction) => {
    const source = direction === "undo" ? past : future;
    const destination = direction === "undo" ? future : past;
    const next = source.pop();
    if (!next) return;
    destination.push(JSON.stringify(plan));
    plan = JSON.parse(next);
    previous = next;
    schedule();
  };
  const session = {
    get plan() {
      return plan;
    },
    get canUndo() {
      return past.length > 0;
    },
    get canRedo() {
      return future.length > 0;
    },
    commit,
    flush,
    history,
    edit: (change) => {
      change(plan);
      commit();
    },
    detach: () => {
      changed = () => {};
      status = () => {};
      past.length = 0;
      future.length = 0;
    },
    close: async () => {
      await flush();
      if (active === session) active = null;
    },
  };
  active = session;
  return session;
};
