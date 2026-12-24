// Shared by tools/ui-shots/centering.mjs (Chromium, stand-in backend) and tools/win-shots/centering-win.mjs
// (the real app in WebView2 on Windows, with Windows' own fonts).
// Runs in the page: finds short numeric texts, their box, and how far the digits' ink is from its centre.
export const MEASURE = (wrap = false) => {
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
  // collect first: wrapping digits replaces text nodes, which would end a live walk
  const nodes = [];
  for (let n; (n = walker.nextNode()); ) nodes.push(n);
  for (const n of nodes) {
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
      // an icon floated over the padding (position: absolute) takes no room from the number
      let floated = false;
      for (let a = c; a && a !== box; a = a.parentElement) if (getComputedStyle(a).position === "absolute") { floated = true; break; }
      if (floated) continue;
      const cr = c.getBoundingClientRect();
      if (!cr.width) continue;
      if (cr.right <= inkLeft + 1) left = Math.max(left, cr.right + parseFloat(bs.columnGap || bs.gap || 0) / 2);
      else if (cr.left >= inkRight - 1) right = Math.min(right, cr.left - parseFloat(bs.columnGap || bs.gap || 0) / 2);
    }
    const textAlign = cs.textAlign;
    const dx = (inkLeft + inkRight) / 2 - (left + right) / 2;
    const dy = (inkTop + inkBottom) / 2 - (bt + bb) / 2;
    const id = (e) => e.id ? `#${e.id}` : `${e.tagName.toLowerCase()}${e.className && typeof e.className === "string" ? "." + e.className.trim().split(/\s+/).slice(0, 2).join(".") : ""}`;
    // for the pixel check: mark the number and wrap its digits, so pictures with only the digits (or only the
    // text) hidden show exactly where they are drawn
    const idx = out.length;
    if (wrap) {
      el.setAttribute("data-ldn", idx);
      for (const tn of [...el.childNodes].filter((c) => c.nodeType === 3 && /\d/.test(c.textContent))) {
        const frag = document.createDocumentFragment();
        for (const part of tn.textContent.split(/(\d+)/)) {
          if (!part) continue;
          if (/^\d+$/.test(part)) { const sp = document.createElement("span"); sp.setAttribute("data-ldd", ""); sp.textContent = part; frag.append(sp); }
          else frag.append(document.createTextNode(part));
        }
        tn.replaceWith(frag);
      }
    }
    out.push({
      idx, area: { left, right, top: bt, bottom: bb },
      text: full, el: id(el), box: id(box) + (box.parentElement ? ` in ${id(box.parentElement)}` : ""),
      dx: Math.round(dx * 100) / 100, dy: Math.round(dy * 100) / 100,
      tabular: cs.fontVariantNumeric.includes("tabular-nums"),
      rect: { x: br.left, y: br.top, w: br.width, h: br.height }, textAlign,
      why: { font: cv.font, fs: cs.fontSize, lh: cs.lineHeight, fA: +fA.toFixed(2), fD: +fD.toFixed(2), inkA: +m.actualBoundingBoxAscent.toFixed(2), inkD: +m.actualBoundingBoxDescent.toFixed(2), textTop: +(lr.top - bt).toFixed(2), textBottom: +(bb - lr.bottom).toFixed(2), boxH: +(bb - bt).toFixed(2), pad: `${bs.paddingTop} ${bs.paddingBottom}`, display: bs.display, dpr: devicePixelRatio },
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
    const at = `${o.combo}:${o.dy}`;
    if (!prev || worst > prev.worst) byEl.set(k, { ...o, worst, combos: (prev?.combos || 0) + 1, at: [...(prev?.at || []), at] });
    else { prev.combos++; prev.at.push(at); }
  }
  return [...byEl.entries()].map(([k, v]) => `${k}: dx ${v.dx}px, dy ${v.dy}px (worst at ${v.combo}; off in ${v.combos} checks: ${v.at.slice(0, 8).join(" ")}) ${JSON.stringify({ est: v.est, ...(v.why || {}) })}`).sort();
}

// Puts numbers back the way the app drew them after MEASURE(true).
export const UNWRAP = () => {
  for (const sp of document.querySelectorAll("span[data-ldd]")) { const p = sp.parentNode; sp.replaceWith(document.createTextNode(sp.textContent)); p.normalize(); }
  for (const e of document.querySelectorAll("[data-ldn]")) e.removeAttribute("data-ldn");
};

// Styles for the three pictures: as drawn, digits hidden, whole number text hidden (text shadow off in all
// three so only the glyphs differ; text-fill-color leaves icons drawn with currentColor alone).
export const PIXEL_CSS = `
:root.ld-px *, :root.ld-px *::before, :root.ld-px *::after { text-shadow: none !important; caret-color: transparent !important; }
:root.ld-hd span[data-ldd] { -webkit-text-fill-color: transparent !important; }
:root.ld-ht [data-ldn], :root.ld-ht [data-ldn] * { -webkit-text-fill-color: transparent !important; }`;

// Runs in the page: compares the three pictures inside each number's box and finds the drawn digits' top and
// bottom and the drawn text's left and right, in device pixels with edge pixels counted by how much ink they
// hold. Returns dx/dy in CSS px (ink centre minus the centre of the space the number should sit in).
export const PIXELS = async ([a64, d64, t64, entries]) => {
  const load = async (b64) => {
    const bin = Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
    const bmp = await createImageBitmap(new Blob([bin], { type: "image/png" }));
    const c = new OffscreenCanvas(bmp.width, bmp.height), g = c.getContext("2d");
    g.drawImage(bmp, 0, 0);
    return g.getImageData(0, 0, bmp.width, bmp.height);
  };
  const [A, D, T] = [await load(a64), await load(d64), await load(t64)];
  const W = A.width, H = A.height, s = W / innerWidth;
  const edges = (prof) => {
    const peak = Math.max(...prof);
    if (peak < 40) return null;
    const v = prof.map((x) => Math.min(1, x / (peak * 0.6)));
    let f = v.findIndex((x) => x > 0.08), l = v.length - 1 - [...v].reverse().findIndex((x) => x > 0.08);
    return { lo: f + 1 - v[f], hi: l + v[l], peak };
  };
  return entries.map((e) => {
    const x0 = Math.max(0, Math.floor(e.area.left * s)), x1 = Math.min(W, Math.ceil(e.area.right * s));
    const y0 = Math.max(0, Math.floor(e.area.top * s)), y1 = Math.min(H, Math.ceil(e.area.bottom * s));
    if (x1 <= x0 || y1 <= y0) return { idx: e.idx }; // scrolled out of the window: nothing drawn to measure
    const rows = new Array(y1 - y0).fill(0), cols = new Array(x1 - x0).fill(0);
    for (let y = y0; y < y1; y++) for (let x = x0; x < x1; x++) {
      const i = (y * W + x) * 4;
      const dd = Math.max(Math.abs(A.data[i] - D.data[i]), Math.abs(A.data[i + 1] - D.data[i + 1]), Math.abs(A.data[i + 2] - D.data[i + 2]));
      const dt = Math.max(Math.abs(A.data[i] - T.data[i]), Math.abs(A.data[i + 1] - T.data[i + 1]), Math.abs(A.data[i + 2] - T.data[i + 2]));
      if (dd > rows[y - y0]) rows[y - y0] = dd;
      if (dt > cols[x - x0]) cols[x - x0] = dt;
    }
    const v = edges(rows), h = edges(cols);
    const r2 = (n) => Math.round(n * 100) / 100;
    const out = { idx: e.idx };
    if (v) { const top = (y0 + v.lo) / s, bot = (y0 + v.hi) / s; out.pdy = r2((top + bot) / 2 - (e.area.top + e.area.bottom) / 2); out.ink = { top: r2(top - e.area.top), bottom: r2(e.area.bottom - bot) }; }
    if (h) { const l = (x0 + h.lo) / s, r = (x0 + h.hi) / s; out.pdx = r2((l + r) / 2 - (e.area.left + e.area.right) / 2); }
    return out;
  });
};
