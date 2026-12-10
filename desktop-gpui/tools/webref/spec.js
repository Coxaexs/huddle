return await page.evaluate(() => {
  const out = [];
  for (const el of document.querySelectorAll("body *")) {
    const r = el.getBoundingClientRect();
    if (r.width < 1 || r.height < 1 || r.bottom < 0 || r.top > innerHeight || r.right < 0 || r.left > innerWidth) continue;
    const c = getComputedStyle(el);
    if (c.visibility === "hidden" || c.display === "none" || +c.opacity === 0) continue;
    const text = [...el.childNodes].filter(n => n.nodeType === 3).map(n => n.nodeValue.trim()).join(" ").slice(0, 40);
    const painted = c.backgroundColor !== "rgba(0, 0, 0, 0)" || c.borderTopWidth !== "0px" || c.borderLeftWidth !== "0px" || c.borderBottomWidth !== "0px" || c.borderRightWidth !== "0px" || c.boxShadow !== "none" || text || el.tagName === "svg" || el.tagName === "IMG" || el.tagName === "INPUT";
    if (!painted) continue;
    if (el.closest("svg") && el.tagName !== "svg") continue;
    out.push({ tag: el.tagName, cls: (el.getAttribute("class") || "").slice(0, 60), box: [r.x, r.y, r.width, r.height].map(v => Math.round(v * 10) / 10),
      bg: c.backgroundColor, fg: c.color, font: `${c.fontSize}/${c.lineHeight} ${c.fontWeight} ${c.fontFamily.split(",")[0]}`, rad: c.borderRadius,
      bd: `${c.borderTopWidth} ${c.borderRightWidth} ${c.borderBottomWidth} ${c.borderLeftWidth} ${c.borderTopColor}|${c.borderBottomColor}|${c.borderLeftColor}`, sh: c.boxShadow === "none" ? "" : c.boxShadow.slice(0, 80), op: c.opacity, text, ph: el.placeholder || "", ls: c.letterSpacing });
  }
  return out;
});
