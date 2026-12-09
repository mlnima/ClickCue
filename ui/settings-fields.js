import { field, input, numeric } from "./dom.js";
export const set = (object, key) => (v) => {
  object[key] = v;
};
export const textField = (label, obj, key, attrs) =>
  field(label, input(obj[key], set(obj, key), attrs));
export const numField = (label, obj, key, attrs) =>
  field(label, numeric(obj[key], set(obj, key), attrs));
