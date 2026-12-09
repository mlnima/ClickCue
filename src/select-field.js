(position) => {
  const field = position
    ? document.elementFromPoint(position.x, position.y)
    : document.activeElement;
  if (field instanceof HTMLTextAreaElement || field instanceof HTMLInputElement) {
    if (field.disabled || field.readOnly || field.type === "password") return false;
    if (
      field instanceof HTMLInputElement &&
      !/^(text|search|email|url|tel|number)$/.test(field.type)
    )
      return false;
    if (!position) field.select();
    return true;
  }
  if (!field?.isContentEditable) return false;
  if (position) return true;
  const range = document.createRange();
  range.selectNodeContents(field);
  const selection = getSelection();
  selection.removeAllRanges();
  selection.addRange(range);
  return true;
};
