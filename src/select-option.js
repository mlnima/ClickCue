(x, y, value) => {
  const field = document.elementFromPoint(x, y)?.closest("select");
  if (!field || field.disabled || field.multiple) return false;
  const option = [...field.options].find((item) => item.value === value);
  if (!option || option.disabled || option.closest("optgroup[disabled]")) return false;
  field.value = value;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  field.dispatchEvent(new Event("change", { bubbles: true }));
  return field.value === value;
};
