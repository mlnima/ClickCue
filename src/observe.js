(() => {
  const w = innerWidth;
  const h = innerHeight;
  const norm = (v, size) => Math.round((v * 1000) / Math.max(1, size - 1));
  const selector =
    "a[href],button,input,textarea,select,summary,[role=button],[contenteditable=true]";
  const targets = [];
  for (const el of document.querySelectorAll(selector)) {
    if (targets.length >= 40) break;
    const rect = el.getBoundingClientRect();
    const x = Math.floor((Math.max(0, rect.left) + Math.min(w, rect.right)) / 2);
    const y = Math.floor((Math.max(0, rect.top) + Math.min(h, rect.bottom)) / 2);
    if (!rect.width || !rect.height || !el.contains(document.elementFromPoint(x, y))) continue;
    if (el.disabled || el.type === "password") continue;
    const label = el.labels?.[0]?.innerText || el.getAttribute("aria-label") || el.innerText;
    targets.push({
      label: (label || el.placeholder || el.name || el.title || el.tagName).trim().slice(0, 100),
      field:
        !el.readOnly &&
        (el.matches("textarea,[contenteditable=true]") ||
          (el.matches("input") && /^(text|email|url|tel|search|number)$/.test(el.type))),
      value: (el.isContentEditable ? el.innerText : el.value || "").slice(0, 256),
      options:
        el instanceof HTMLSelectElement && !el.multiple
          ? Array.from(el.options)
              .filter((o) => !o.disabled && !o.closest("optgroup[disabled]"))
              .slice(0, 400)
              .map((o) => ({ label: o.label.slice(0, 100), value: o.value.slice(0, 256) }))
          : undefined,
      point: { x: norm(x, w), y: norm(y, h) },
    });
  }
  return {
    url: location.href,
    title: document.title,
    text: (document.body?.innerText || "").slice(0, 6000),
    targets,
    width: w,
    height: h,
    canScrollUp: scrollY > 0,
    canScrollDown: scrollY + h + 1 < (document.scrollingElement?.scrollHeight || h),
  };
})();
