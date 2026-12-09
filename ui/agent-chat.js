import { button, ctx, el, icon, rpc } from "./dom.js";

const questionView = ({ question, answers }) =>
  el(
    "section",
    { class: "model-question" },
    el("p", {}, question),
    el(
      "ul",
      {},
      answers.map(({ text, selected, probability }) =>
        el(
          "li",
          { class: selected ? "selected-answer" : "" },
          selected ? el("strong", {}, "Selected") : null,
          el("span", {}, text),
          probability === null ? null : el("small", {}, (100 * probability).toFixed(1) + "%"),
        ),
      ),
    ),
  );

const decision = (entry, run) => {
  const summary = el(
    "summary",
    {},
    el("span", { class: "step" }, String(entry.n).padStart(2, "0")),
    entry.choice,
  );
  const row = el("details", { class: "decision" }, summary);
  let questions;
  let loading = false;
  let loadError;
  const update = (current = entry) => {
    entry = current;
    if (row.open) {
      const pixel = entry.result?.parameters?.find((item) => item.verifiedPixel)?.verifiedPixel;
      const location = pixel && `Clicked screenshot pixel (${pixel.x}, ${pixel.y})`;
      const dimensions = pixel && `in the ${pixel.width} × ${pixel.height} view`;
      row.replaceChildren(
        summary,
        ...(questions?.map(questionView) ?? []),
        ...(loading ? [el("p", {}, "Loading model questions…")] : []),
        ...(loadError ? [el("p", { role: "alert" }, loadError)] : []),
        ...(entry.error ? [el("p", { role: "alert" }, entry.error)] : []),
        ...(pixel ? [el("p", {}, `${location} ${dimensions}`)] : []),
        ...(entry.result === null || pixel
          ? []
          : [el("pre", {}, JSON.stringify(entry.result, null, 2))]),
      );
    } else if (row.children.length > 1) {
      row.replaceChildren(summary);
    }
  };
  row.addEventListener("toggle", async () => {
    update();
    if (!row.open || questions || loading) return;
    loading = true;
    loadError = null;
    update();
    try {
      questions = await rpc("chatQuestions", { run, step: entry.n });
    } catch (error) {
      loadError = String(error);
    } finally {
      loading = false;
      update();
    }
  });
  return { row, update };
};

export const conversation = () => {
  let latest;
  let request = 0;
  const rows = [];
  const turn = el("div", { class: "user-message", hidden: true });
  const steps = el("div", { class: "decision-list" });
  const progress = el("p", { class: "task-progress", role: "status", hidden: true });
  const empty = el("p", { class: "chat-empty" }, icon("agent"), "Run a task to see its decisions.");
  const scroll = el(
    "div",
    { class: "chat-scroll", role: "log", "aria-label": "Conversation", tabindex: 0 },
    empty,
    turn,
    steps,
    progress,
  );
  const reset = button("Reset session", async () => {
    reset.disabled = true;
    try {
      await rpc("resetAgent");
      await refresh();
    } finally {
      reset.disabled = !latest?.prompt;
    }
  });
  reset.disabled = true;
  const element = el(
    "section",
    { class: "conversation", "aria-label": "Task activity" },
    el("div", { class: "chat-heading" }, el("h2", {}, "Task activity"), reset),
    scroll,
  );
  const refresh = async () => {
    if (!element.isConnected) return;
    const ticket = ++request;
    const data = await rpc("chat", {
      run: latest?.run,
      revision: latest?.revision,
      after: latest?.completed,
    });
    if (ticket !== request || !element.isConnected) return;
    const atBottom = scroll.scrollHeight - scroll.clientHeight - scroll.scrollTop < 24;
    const newRun = data && latest?.run !== data.run;
    if (data) {
      if (newRun) {
        turn.textContent = data.prompt ?? "";
        rows.length = 0;
        steps.replaceChildren();
      }
      latest = data;
      empty.hidden = data.prompt !== null;
      turn.hidden = data.prompt === null;
      progress.hidden = data.prompt === null;
      reset.disabled = data.prompt === null;
      const additions = document.createDocumentFragment();
      data.entries.forEach((entry, index) => {
        const i = data.start + index;
        if (rows[i]) {
          rows[i].update(entry);
        } else {
          rows[i] = decision(entry, data.run);
          additions.append(rows[i].row);
        }
      });
      steps.append(additions);
    }
    if (!latest?.prompt) return;
    const activeMessage = ctx.status.job === "agent" && ctx.status.message;
    const pending = rows.length > latest.completed;
    const waiting = pending ? "Running the selected action…" : "Waiting for the next decision…";
    const message = latest.outcome || activeMessage || waiting;
    if (progress.textContent !== message) progress.textContent = message;
    if (atBottom || newRun) scroll.scrollTop = scroll.scrollHeight;
  };
  return { element, refresh };
};
