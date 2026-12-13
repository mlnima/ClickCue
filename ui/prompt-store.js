import { ctx, rpc } from "./dom.js";

let pending = Promise.resolve();

export const savedPrompts = async () => {
  await pending;
  const library = (await rpc("settings")).prompts;
  ctx.settings.prompts = library;
  return library;
};

const write = (method, args) => {
  const request = pending.then(async () => {
    const library = await rpc(method, args);
    ctx.settings.prompts = library;
    return library;
  });
  pending = request.catch(() => {});
  return request;
};

export const editPrompt = (index, original, prompt) =>
  write("editPrompt", { index, original, prompt });

export const importPrompts = (text) => write("importPrompts", { text });

export const sameSensitivity = (left = {}, right = {}) => {
  const keys = new Set([...Object.keys(left), ...Object.keys(right)]);
  return [...keys].every((key) => left[key] === right[key]);
};

export const samePrompt = (left, right) =>
  left?.name === right?.name &&
  left?.text === right?.text &&
  sameSensitivity(left?.sensitivity, right?.sensitivity);
