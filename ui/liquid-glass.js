"use strict";
// LiteDock Liquid Glass: the scripted half of the material (style.css holds the tokens and the look).
//
// 1. Edge refraction. Floating chrome (dialogs, toasts, the update banner, the scenes card, the keyboard
//    section bar) bends what is behind it along its curved rim, like a lens, while its middle stays clear.
//    Each element gets an SVG filter whose displacement map is drawn once on a canvas for that element's size
//    and corner radius, cached, and used as backdrop-filter: url(#…) blur() saturate(). Maps are only redrawn
//    when an element changes size (ResizeObserver), never per frame. Only Chromium engines (WebView2, Edge,
//    Chrome) render SVG filters in backdrop-filter; everywhere else the plain blur + specular rim is used.
// 2. Pointer sheen. While the pointer moves over a button, tab or switch, a soft highlight follows it
//    (--px / --py, at most one update per frame, only while the pointer moves). Nothing runs while idle.
// 3. Range sliders. --val carries the slider's fill for the Liquid Glass track (kept in step with typing,
//    dragging and values set from script).
//
// Refraction and sheen run only with data-glass="liquid" (theme.js turns that off with Solid, Windows'
// Transparency effects off, or reduced transparency); the sheen also stops with reduced motion.
(() => {
  const root = document.documentElement;
  const SVGNS = "http://www.w3.org/2000/svg";
  const REFRACT = ".banner, .kb-tabs, .viewseg, .toast, dialog, .sidebar"; // menus join once they have opened (menu.js)
  const SHEEN = "button:not(.viewseg > button, .set-tabs > button, .seg > button, .kb-tabs > button), .theme-mode, .fx, .set-tile";

  const liquid = () => root.getAttribute("data-glass") === "liquid";
  const reducedMotion = () => root.getAttribute("data-motion") === "reduce";

  // Chromium renders SVG filters in backdrop-filter; WebKit and Gecko parse them but draw nothing (or drop the
  // whole backdrop), so they keep the CSS blur only.
  const ua = navigator.userAgent || "";
  const brands = (navigator.userAgentData && navigator.userAgentData.brands) || [];
  const chromium = brands.some((b) => /Chromium/i.test(b.brand)) || (/\bChrom(e|ium)\//.test(ua) && !/\bFirefox\//.test(ua));
  const supports = typeof CSS !== "undefined" && CSS.supports && (CSS.supports("backdrop-filter", "url(#a) blur(1px)") || CSS.supports("-webkit-backdrop-filter", "url(#a) blur(1px)"));
  const canRefract = chromium && supports && typeof ResizeObserver === "function";

  // ---------------------------------------------------------------- displacement maps
  // R and G hold the x / y offset (128 = none). Inside the bezel (the outer `bezel` px of the rounded
  // rectangle) pixels are pulled in from further inside, more strongly towards the edge, like the curved rim
  // of a thick glass slab; the interior is left alone so text behind it stays readable.
  function drawMap(w, h, r, bezel) {
    const c = document.createElement("canvas");
    c.width = w;
    c.height = h;
    const ctx = c.getContext("2d");
    const img = ctx.createImageData(w, h);
    const px = new Uint32Array(img.data.buffer);
    // little-endian RGBA: 0xAABBGGRR → R=128, G=128, B=128, A=255
    px.fill(0xff808080);
    const hw = w / 2, hh = h / 2;
    const ax = hw - r, ay = hh - r;
    const band = Math.min(bezel, hw, hh);
    for (let y = 0; y < h; y++) {
      const py = Math.abs(y + 0.5 - hh);
      const qy = py - ay;
      // Rows fully inside the band-free middle can skip straight to the side bands.
      const inner = hh - py > band;
      for (let x = 0; x < w; x++) {
        const pxx = Math.abs(x + 0.5 - hw);
        if (inner && hw - pxx > band) { x = Math.max(x, Math.floor(w - band) - 1); continue; }
        const qx = pxx - ax;
        let d, nx, ny;
        if (qx > 0 && qy > 0) {
          const l = Math.hypot(qx, qy);
          d = l - r;
          nx = qx / l;
          ny = qy / l;
        } else if (qx > qy) {
          d = qx - r;
          nx = 1;
          ny = 0;
        } else {
          d = qy - r;
          nx = 0;
          ny = 1;
        }
        const t = -d; // distance in from the edge
        if (t < 0 || t >= band) continue;
        // Lens profile: strongest at the rim, easing to nothing at the inner end of the bezel.
        const f = Math.pow(1 - t / band, 1.7);
        const sx = x + 0.5 < hw ? -1 : 1;
        const sy = y + 0.5 < hh ? -1 : 1;
        // Sample inwards: the offset points against the outward normal.
        const dx = -nx * sx * f, dy = -ny * sy * f;
        const R = Math.round(128 + dx * 127), G = Math.round(128 + dy * 127);
        px[y * w + x] = 0xff800000 | (G << 8) | R;
      }
    }
    ctx.putImageData(img, 0, 0);
    return c.toDataURL("image/png");
  }

  let defs = null;
  function svgDefs() {
    if (defs) return defs;
    const svg = document.createElementNS(SVGNS, "svg");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("width", "0");
    svg.setAttribute("height", "0");
    svg.style.cssText = "position:absolute;width:0;height:0;overflow:hidden;pointer-events:none";
    defs = document.createElementNS(SVGNS, "defs");
    svg.append(defs);
    document.body.append(svg);
    return defs;
  }

  const filters = new Map(); // key → { id, node, refs }
  let seq = 0;
  // Lens strength: the theme's --glass-refract-scale (px) times the Glass strength setting (--glass-k on
  // <html>, 0–1; 0.5 = as designed, so the factor runs 0–2). Applied to every filter at once.
  let strengthF = 1;
  const readStrength = () => {
    const k = parseFloat(getComputedStyle(root).getPropertyValue("--glass-k"));
    return Number.isFinite(k) ? Math.max(0, Math.min(1, k)) * 2 : 1;
  };
  function applyStrength() {
    const f = readStrength();
    if (Math.abs(f - strengthF) < 0.001) return;
    strengthF = f;
    for (const g of filters.values()) g.dm.setAttribute("scale", Math.round(g.base * strengthF));
  }
  function acquire(w, h, r, bezel, base) {
    const key = `${w}x${h}r${r}b${bezel}s${base}`;
    let f = filters.get(key);
    if (!f) {
      const id = `lg-refract-${++seq}`;
      const node = document.createElementNS(SVGNS, "filter");
      node.setAttribute("id", id);
      for (const [k, v] of [["x", 0], ["y", 0], ["width", w], ["height", h], ["filterUnits", "userSpaceOnUse"], ["primitiveUnits", "userSpaceOnUse"], ["color-interpolation-filters", "sRGB"]]) node.setAttribute(k, v);
      const im = document.createElementNS(SVGNS, "feImage");
      for (const [k, v] of [["x", 0], ["y", 0], ["width", w], ["height", h], ["preserveAspectRatio", "none"], ["result", "lgmap"]]) im.setAttribute(k, v);
      im.setAttribute("href", drawMap(w, h, r, bezel));
      const dm = document.createElementNS(SVGNS, "feDisplacementMap");
      for (const [k, v] of [["in", "SourceGraphic"], ["in2", "lgmap"], ["scale", Math.round(base * strengthF)], ["xChannelSelector", "R"], ["yChannelSelector", "G"]]) dm.setAttribute(k, v);
      node.append(im, dm);
      svgDefs().append(node);
      f = { id, node, dm, base, refs: 0, key };
      filters.set(key, f);
    }
    filters.delete(key);
    filters.set(key, f); // most recently used last
    f.refs++;
    return f;
  }
  // Unused filters stay cached for a while: redrawn controls (the keyboard section bar is rebuilt on every
  // change) come back at the same size and reuse theirs instead of drawing a new map. Only the oldest unused
  // ones are dropped, once more than KEEP are cached.
  const KEEP = 24;
  function release(f) {
    if (!f) return;
    f.refs = Math.max(0, f.refs - 1);
    if (f.refs > 0 || filters.size <= KEEP) return;
    for (const [k, g] of filters) {
      if (filters.size <= KEEP) break;
      if (g.refs === 0) { g.node.remove(); filters.delete(k); }
    }
  }

  // Number tokens from style.css (unitless), read on demand.
  const num = (el, name, d) => {
    const v = parseFloat(getComputedStyle(el).getPropertyValue(name));
    return Number.isFinite(v) ? v : d;
  };

  const tracked = new Map(); // element → current filter
  function update(el) {
    const cur = tracked.get(el);
    const w = el.offsetWidth, h = el.offsetHeight;
    if (!el.isConnected || !liquid() || w < 8 || h < 8) {
      if (cur) { release(cur); tracked.set(el, null); el.style.removeProperty("--lg-filter"); }
      return;
    }
    const cs = getComputedStyle(el);
    const r = Math.min(parseFloat(cs.borderTopLeftRadius) || 0, w / 2, h / 2);
    const bezel = Math.round(Math.min(num(el, "--glass-bezel", 14), w / 2, h / 2));
    const scale = Math.round(num(el, "--glass-refract-scale", 24));
    // No lens where the theme turns it off (OLED: black panels over black, nothing to bend).
    if (scale <= 0) {
      if (cur) { release(cur); tracked.set(el, null); el.style.removeProperty("--lg-filter"); }
      return;
    }
    const next = acquire(w, h, Math.round(r), bezel, scale);
    if (cur) release(cur);
    tracked.set(el, next);
    el.style.setProperty("--lg-filter", `url(#${next.id})`);
  }

  const ro = canRefract ? new ResizeObserver((entries) => { for (const e of entries) update(e.target); }) : null;
  function track(el) {
    if (!ro || tracked.has(el)) return;
    tracked.set(el, null);
    el.classList.add("lg-refract");
    ro.observe(el);
  }
  function untrack(el) {
    if (!tracked.has(el)) return;
    ro.unobserve(el);
    release(tracked.get(el));
    tracked.delete(el);
    el.style.removeProperty("--lg-filter");
  }
  function refreshAll() { for (const el of tracked.keys()) update(el); }

  // ---------------------------------------------------------------- range fill
  function syncRange(el) {
    const min = parseFloat(el.min) || 0;
    const max = el.max === "" ? 100 : parseFloat(el.max);
    const v = parseFloat(el.value);
    const p = max > min && Number.isFinite(v) ? ((v - min) / (max - min)) * 100 : 0;
    el.style.setProperty("--val", Math.max(0, Math.min(100, p)) + "%");
  }
  // Values set from script (el.value = …) don't fire "input": follow them through the value setter.
  const desc = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
  if (desc && desc.set && desc.get) {
    Object.defineProperty(HTMLInputElement.prototype, "value", {
      configurable: true,
      enumerable: desc.enumerable,
      get() { return desc.get.call(this); },
      set(v) { desc.set.call(this, v); if (this.type === "range") syncRange(this); },
    });
  }
  document.addEventListener("input", (e) => { if (e.target instanceof HTMLInputElement && e.target.type === "range") syncRange(e.target); }, true);

  // ---------------------------------------------------------------- scanning
  function scan(node) {
    if (!(node instanceof Element)) return;
    if (ro) {
      if (node.matches(REFRACT)) track(node);
      for (const el of node.querySelectorAll(REFRACT)) track(el);
    }
    if (node.matches('input[type="range"]')) syncRange(node);
    for (const el of node.querySelectorAll('input[type="range"]')) syncRange(el);
  }
  // DOM changes only (no polling): new keyboard sections, re-rendered lists, removed controls.
  const mo = new MutationObserver((records) => {
    for (const r of records) {
      for (const n of r.addedNodes) scan(n);
      for (const n of r.removedNodes) {
        if (!(n instanceof Element) || !ro) continue;
        for (const el of [...tracked.keys()]) if (!el.isConnected && (el === n || n.contains(el))) untrack(el);
      }
    }
  });

  // ---------------------------------------------------------------- pointer sheen
  let hot = null, raf = 0, lastX = 0, lastY = 0;
  function cool() {
    if (raf) { cancelAnimationFrame(raf); raf = 0; }
    if (hot) { hot.classList.remove("lg-hot"); hot.style.removeProperty("--px"); hot.style.removeProperty("--py"); hot = null; }
  }
  function paint() {
    raf = 0;
    if (!hot || !hot.isConnected) { cool(); return; }
    const b = hot.getBoundingClientRect();
    hot.style.setProperty("--px", Math.round(lastX - b.left) + "px");
    hot.style.setProperty("--py", Math.round(lastY - b.top) + "px");
  }
  function onMove(e) {
    if (e.pointerType === "touch" || !liquid() || reducedMotion()) { if (hot) cool(); return; }
    const t = e.target instanceof Element ? e.target.closest(SHEEN) : null;
    const on = t && !t.disabled ? t : null;
    if (on !== hot) {
      cool();
      if (!on) return;
      hot = on;
      hot.classList.add("lg-hot");
    }
    lastX = e.clientX;
    lastY = e.clientY;
    if (!raf) raf = requestAnimationFrame(paint);
  }
  document.addEventListener("pointermove", onMove, { passive: true });
  document.addEventListener("pointerover", onMove, { passive: true });
  root.addEventListener("pointerleave", cool, { passive: true });
  window.addEventListener("blur", cool);

  // ---------------------------------------------------------------- start
  function start() {
    if (canRefract) root.setAttribute("data-refract", "on");
    scan(document.body);
    mo.observe(document.body, { childList: true, subtree: true });
    // Material or theme switched: rebuild (liquid on) or drop (liquid off) the filters; the bezel and
    // strength tokens differ between themes.
    strengthF = readStrength();
    new MutationObserver(() => { refreshAll(); if (!liquid()) cool(); }).observe(root, { attributes: true, attributeFilter: ["data-glass", "data-theme"] });
    // Glass strength lives in <html>'s style (--glass-k): follow it without rebuilding any maps.
    new MutationObserver(applyStrength).observe(root, { attributes: true, attributeFilter: ["style"] });
  }
  if (document.body) start();
  else document.addEventListener("DOMContentLoaded", start, { once: true });

  window.LiteDockGlass = { canRefract, track, untrack, refresh: refreshAll, syncRange, drawMap, filters: () => filters.size, inUse: () => [...filters.values()].filter((f) => f.refs > 0).length };
})();
