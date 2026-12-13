import { operationDefaults } from "./workflow-actions.js";

export const nodes = (plan) => [...plan.steps, ...plan.interrupts];
export const findNode = (plan, id) => nodes(plan).find((node) => node.id === id);
export const conditionFor = (plan, node) =>
  plan.conditions.find(
    (c) => c.id === (node.condition ?? node.kind?.condition ?? node.kind?.target),
  );
export const nodeType = (plan, node) => {
  if (!node.kind) return "watch";
  if (["check", "wait"].includes(node.kind.type))
    return conditionFor(plan, node)?.detector.type ?? "image";
  return node.kind.type === "action" ? node.kind.operation.type : node.kind.type;
};

export const ports = (node) => {
  if (!node.kind) return [{ key: "next", label: "Detected", tone: "watch" }];
  if (node.kind.type === "finish") return [];
  if (node.kind.type === "check")
    return [
      { key: "next", label: "Match", tone: "yes" },
      { key: "miss", label: "No match", tone: "no" },
    ];
  if (node.kind.type === "wait")
    return [
      { key: "next", label: "Match", tone: "yes" },
      { key: "timeout", label: "Timeout", tone: "no" },
    ];
  return [{ key: "next", label: node.kind.type === "start" ? "Begin" : "Next", tone: "flow" }];
};
export const destination = (node, key) =>
  key === "miss" ? node.kind.onMiss : key === "timeout" ? node.kind.onTimeout : node.next;
export const connect = (plan, from, port, to) => {
  const source = findNode(plan, from);
  const target = to ? plan.steps.find((node) => node.id === to) : null;
  if (!source || (to && !target)) return;
  if (port === "miss") source.kind.onMiss = to;
  else if (port === "timeout") source.kind.onTimeout = to;
  else source.next = to ?? (source.kind ? null : "");
  if (port === "next" && source.kind?.condition && target?.kind.type === "action") {
    const operation = target.kind.operation;
    if (!target.kind.target && (operation.point || operation.from))
      target.kind.target = source.kind.condition;
  }
};
export const edges = (plan) =>
  nodes(plan).flatMap((node) =>
    ports(node).flatMap((port) => {
      const to = destination(node, port.key);
      return to ? [{ from: node.id, to, ...port }] : [];
    }),
  );

export const palette = [
  ["image", "Image match", "Find an image; follow Match or No match", "Detect"],
  ["text", "Text match", "Find a word or phrase on the screen", "Detect"],
  ["hold", "Click", "Click a position or an image match", "Act"],
  ["fill", "Type text", "Click a field and type your text", "Act"],
  ["key", "Press key", "Tap or hold a keyboard key", "Act"],
  ["move", "Move pointer", "Move to a chosen position", "Act"],
  ["scroll", "Scroll", "Scroll at a chosen position", "Act"],
  ["drag", "Drag", "Drag between two positions", "Act"],
  ["relative", "Relative movement", "Move the mouse by an offset", "Act"],
  ["delay", "Delay", "Wait, then continue to the next node", "Flow"],
  ["finish", "Finish", "End the workflow", "Flow"],
  ["watch", "Watch for image", "Interrupt any node when this image appears", "Watch"],
  ["watchText", "Watch for text", "Interrupt any node when this text appears", "Watch"],
];

export const addNode = (plan, type, position, defaults) => {
  const base = palette.find((item) => item[0] === type)?.[1] ?? "Start";
  const names = new Set(nodes(plan).map((node) => node.name));
  let name = base;
  for (let n = 2; names.has(name); n++) name = `${base} ${n}`;
  const node = { ...structuredClone(defaults.step), id: crypto.randomUUID(), name, position };
  if (["image", "text", "watch", "watchText"].includes(type)) {
    const condition = { ...structuredClone(defaults.condition), id: crypto.randomUUID(), name };
    if (["text", "watchText"].includes(type))
      condition.detector = { type: "text", text: "", exact: false, caseSensitive: false };
    plan.conditions.push(condition);
    if (type.startsWith("watch")) {
      const watch = { id: node.id, name, condition: condition.id, next: "", position };
      plan.interrupts.push(watch);
      return watch;
    }
    node.kind = { type: "check", condition: condition.id, onMiss: null, operation: null };
  } else if (operationDefaults[type]) {
    node.kind = {
      type: "action",
      operation: structuredClone(operationDefaults[type]),
      target: null,
      timeoutMs: 10000,
    };
  } else {
    node.kind = { type };
    if (type === "delay") node.delayMs = 100;
  }
  plan.steps.push(node);
  return node;
};

export const removeNode = (plan, id) => {
  if (id === plan.entry) return;
  for (const edge of edges(plan).filter((edge) => edge.to === id))
    connect(plan, edge.from, edge.key, null);
  const condition = conditionFor(plan, findNode(plan, id) ?? {});
  plan.steps = plan.steps.filter((node) => node.id !== id);
  plan.interrupts = plan.interrupts.filter((node) => node.id !== id);
  if (condition && !nodes(plan).some((node) => conditionFor(plan, node)?.id === condition.id))
    plan.conditions = plan.conditions.filter((item) => item.id !== condition.id);
};

export const arrange = (plan) => {
  const depth = new Map([[plan.entry, 0]]);
  const queue = [plan.entry];
  while (queue.length) {
    const id = queue.shift();
    for (const edge of edges(plan).filter((item) => item.from === id)) {
      if (depth.has(edge.to)) continue;
      depth.set(edge.to, depth.get(id) + 1);
      queue.push(edge.to);
    }
  }
  const rows = new Map();
  for (const node of nodes(plan)) {
    const column = depth.get(node.id) ?? 0;
    const row = rows.get(column) ?? 0;
    node.position = { x: 80 + column * 330, y: 120 + row * 290 };
    rows.set(column, row + 1);
  }
};

export const normalize = (plan, defaults) => {
  plan.inputs ??= [];
  if (!plan.steps.some((node) => node.kind.type === "start")) {
    const first = plan.entry || null;
    const start = addNode(plan, "start", { x: 80, y: 180 }, defaults);
    start.next = first;
    plan.entry = start.id;
  }
  if (nodes(plan).some((node) => !node.position)) arrange(plan);
  return plan;
};
