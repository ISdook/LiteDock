// Shared by tools/ui-shots/centering.mjs (Chromium, stand-in backend) and tools/win-shots/centering-win.mjs
// (the real app in WebView2 on Windows, with Windows' own fonts).
// Runs in the page: finds short numeric texts, their box, and how far the digits' ink is from its centre.
export const MEASURE = () => {
  const cv = document.createElement("canvas").getContext("2d");
  const out = [];
  const visible = (el) => { const r = el.getBoundingClientRect(); const cs = getComputedStyle(el); return r.width > 0 && r.height > 0 && cs.visibility !== "hidden" && cs.display !== "none" && Number(cs.opacity) > 0.05 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth; };
  const boxy = (el) => {
    const cs = getComputedStyle(el);
    const bg = cs.backgroundColor !== "rgba(0, 0, 0, 0)" && cs.backgroundColor !== "transparent";
    const img = cs.backgroundImage !== "none";
    const border = parseFloat(cs.borderTopWidth) > 0 && cs.borderTopStyle !== "none" && !/rgba\(\d+, \d+, \d+, 0\)/.test(cs.borderTopColor);
    const shadow = cs.boxShadow !== "none";
    return bg || img || border || shadow || el.tagName === "BUTTON";
  };
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const seen = new Set();
  for (let n; (n = walker.nextNode()); ) {
    const t = n.textContent.trim();
    if (!t || !/\d/.test(t)) continue;
    const el = n.parentElement;
    if (!el || seen.has(el) || el.closest("script,style,pre,.log-view,svg,.hint,p,li")) continue;
    const full = el.textContent.trim();
    if (full.length > 12) continue; // a number on its own (or "1 / 3", "80%", "v0.5.5"), not a sentence
    if (!visible(el)) continue;
    // the box it should sit centred in: itself or the nearest small ancestor that is drawn as a box
    let box = null;
    for (let a = el, i = 0; a && i < 4; a = a.parentElement, i++) {
      const r = a.getBoundingClientRect();
      if (r.width > 260 || r.height > 90) break;
      if (boxy(a)) { box = a; break; }
    }
    if (!box) continue;
    // a label pinned to a corner of its box on purpose (key numbers on the deck) isn't meant to be centred
    if (box !== el && getComputedStyle(el).position === "absolute") continue;
    // the box must hold just this number (plus maybe an icon), or centring doesn't apply
    const others = (box.textContent || "").replace(full, "").trim();
    if (others.length > 3) continue;
    seen.add(el);
    const cs = getComputedStyle(el);
    cv.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    // vertical: the digits' own ink (letters like "y" or "g" in "Every 6 h" would pull the centre down)
    const digits = full.replace(/[^0-9]/g, "") || full;
    const m = cv.measureText(digits);
    const range = document.createRange();
    range.selectNodeContents(el);
    const rects = [...range.getClientRects()];
    if (!rects.length) continue;
    const lr = rects.reduce((a, b) => ({ left: Math.min(a.left, b.left), right: Math.max(a.right, b.right), top: Math.min(a.top, b.top), bottom: Math.max(a.bottom, b.bottom) }));
    // vertical: baseline = line top + half-leading + font ascent; ink = baseline - inkAscent .. baseline + inkDescent
    const lineBox = lr.bottom - lr.top;
    const fA = m.fontBoundingBoxAscent, fD = m.fontBoundingBoxDescent;
    const baseline = lr.top + (lineBox - (fA + fD)) / 2 + fA;
    const inkTop = baseline - m.actualBoundingBoxAscent, inkBottom = baseline + m.actualBoundingBoxDescent;
    // horizontal: the text's advance box (that is what CSS centres; digit side bearings are tiny)
    const inkLeft = lr.left, inkRight = lr.right;
    const br = box.getBoundingClientRect(), bs = getComputedStyle(box);
    const bl = br.left + parseFloat(bs.borderLeftWidth), brr = br.right - parseFloat(bs.borderRightWidth);
    const bt = br.top + parseFloat(bs.borderTopWidth), bb = br.bottom - parseFloat(bs.borderBottomWidth);
    // an icon in the box shares the space: centre the number in what's left beside it
    let left = bl, right = brr;
    for (const c of box.querySelectorAll("svg, img, i, .dot")) {
      if (c.contains(el)) continue;
      const cr = c.getBoundingClientRect();
      if (!cr.width) continue;
      if (cr.right <= inkLeft + 1) left = Math.max(left, cr.right + parseFloat(bs.columnGap || bs.gap || 0) / 2);
      else if (cr.left >= inkRight - 1) right = Math.min(right, cr.left - parseFloat(bs.columnGap || bs.gap || 0) / 2);
    }
    const textAlign = cs.textAlign;
    const dx = (inkLeft + inkRight) / 2 - (left + right) / 2;
    const dy = (inkTop + inkBottom) / 2 - (bt + bb) / 2;
    const id = (e) => e.id ? `#${e.id}` : `${e.tagName.toLowerCase()}${e.className && typeof e.className === "string" ? "." + e.className.trim().split(/\s+/).slice(0, 2).join(".") : ""}`;
    out.push({
      text: full, el: id(el), box: id(box) + (box.parentElement ? ` in ${id(box.parentElement)}` : ""),
      dx: Math.round(dx * 100) / 100, dy: Math.round(dy * 100) / 100,
      tabular: cs.fontVariantNumeric.includes("tabular-nums"),
      rect: { x: br.left, y: br.top, w: br.width, h: br.height }, textAlign,
      why: { font: cv.font, fs: cs.fontSize, lh: cs.lineHeight, fA: +fA.toFixed(2), fD: +fD.toFixed(2), inkA: +m.actualBoundingBoxAscent.toFixed(2), inkD: +m.actualBoundingBoxDescent.toFixed(2), textTop: +(lr.top - bt).toFixed(2), textBottom: +(bb - lr.bottom).toFixed(2), boxH: +(bb - bt).toFixed(2), pad: `${bs.paddingTop} ${bs.paddingBottom}`, display: bs.display, dpr: devicePixelRatio, digitDn: getComputedStyle(document.documentElement).getPropertyValue("--digit-dn") },
    });
  }
  return out;
};


export function summarise(offCentre) {
  const byEl = new Map();
  for (const o of offCentre) {
    const k = `${o.screen} | ${o.box} | ${o.el} | "${o.text.replace(/\d/g, "#")}"`;
    const prev = byEl.get(k);
    const worst = Math.max(Math.abs(o.dx), Math.abs(o.dy));
    if (!prev || worst > prev.worst) byEl.set(k, { ...o, worst, combos: (prev?.combos || 0) + 1 });
    else prev.combos++;
  }
  return [...byEl.entries()].map(([k, v]) => `${k}: dx ${v.dx}px, dy ${v.dy}px (worst at ${v.combo}; off in ${v.combos} checks) ${JSON.stringify(v.why || {})}`).sort();
}
