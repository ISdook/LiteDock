"use strict";
// LiteDock menus: right-click menus, button menus and drop-down lists, all drawn as one drop of glass.
//
// A menu starts as a small drop under the pointer (or as the button it belongs to), swells into a pane, and
// its rows rise in one after another; closing drains it back to where it came from. The moving is done by the
// springs in motion.js, the look is in glass.css (.gmenu). Nothing runs while no menu is open.
//
//   LiteDockMenu.open(items, { x, y })              at the pointer
//   LiteDockMenu.open(items, { anchor, place })     from a button; place: "above" | "below" (both centred)
//   LiteDockMenu.context(selector, (el) => items)   right-click menu for matching elements
//
// items: { label, run, key, danger, disabled, keep, check, radio, sub, icon, swatch } | { sep } | { head } | { range }
//   check   true / false, or a function read again after every click in the menu (with keep, which leaves it open)
//   sub     a list of items, or a function returning one (opens to the side on hover)
//   key     shortcut text shown on the right        range  { label, min, max, value, unit, on }
//
// Every <select> in the app opens as one of these menus too; its value and change event work as before.
(() => {
  const Motion = window.LiteDockMotion;
  const SEED = 26; // the drop a menu starts from
  const EDGE = 10; // room kept to the window's edges
  const ICON = {
    check: '<path d="M3.2 8.4l3 2.9 6.6-6.6"/>',
    chev: '<path d="M6 3.5L10.5 8 6 12.5"/>',
  };
  const svg = (d) => `<svg class="ico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
  const el = (cls, text) => { const e = document.createElement("div"); e.className = cls; if (text != null) e.textContent = text; return e; };
  const val = (v) => (typeof v === "function" ? v() : v);

  let menu = null; // the open menu: { layer, panels, anchor, back }
  let lastClosed = { anchor: null, t: -1e9 };
  let uid = 0;

  // ---------------------------------------------------------------- one pane
  function buildPanel(items, minW) {
    const node = el("gmenu");
    node.setAttribute("role", "menu");
    node.tabIndex = -1;
    if (minW) node.style.minWidth = minW + "px";
    const glass = el("gm-glass");
    const rows = el("gm-rows");
    rows.dataset.lens = ".gm-row";
    const p = { node, glass, rows, items: [], active: -1, child: null };
    const list = items.filter(Boolean);
    const marks = list.some((it) => it.check !== undefined);
    list.forEach((it) => {
      if (it.sep) { const s = el("gm-sep"); s.setAttribute("role", "separator"); rows.append(s); return; }
      if (it.head) { rows.append(el("gm-head" + (marks ? " marks" : ""), it.head)); return; }
      const r = el("gm-row" + (it.danger ? " danger" : "") + (it.range ? " range" : ""));
      r.id = "gm-" + ++uid;
      if (it.range) {
        const g = it.range, unit = g.unit ?? "%";
        const inp = document.createElement("input");
        inp.type = "range"; inp.min = g.min ?? 0; inp.max = g.max ?? 100; inp.step = g.step ?? 1; inp.value = val(g.value);
        inp.setAttribute("aria-label", g.label);
        const out = el("gm-key", inp.value + unit);
        inp.addEventListener("input", () => { out.textContent = inp.value + unit; g.on(Number(inp.value)); });
        const top = el("gm-line");
        top.append(el("gm-label", g.label), out);
        r.append(top, inp);
        p.items.push({ it, r, sync: () => {} });
        rows.append(r);
        return;
      }
      r.setAttribute("role", it.check === undefined ? "menuitem" : it.radio ? "menuitemradio" : "menuitemcheckbox");
      if (it.disabled) r.setAttribute("aria-disabled", "true");
      if (marks) { const m = el("gm-mark"); m.innerHTML = svg(ICON.check); r.append(m); }
      if (it.swatch) { const s = el("gm-swatch"); s.style.background = it.swatch; r.append(s); }
      if (it.icon) { const s = el("gm-icon"); s.append(it.icon); r.append(s); }
      r.append(el("gm-label", it.label));
      if (it.key) r.append(el("gm-key", it.key));
      if (it.sub) { const c = el("gm-chev"); c.innerHTML = svg(ICON.chev); r.append(c); r.setAttribute("aria-haspopup", "menu"); r.setAttribute("aria-expanded", "false"); }
      const entry = { it, r, sync: () => { if (it.check !== undefined) r.setAttribute("aria-checked", String(!!val(it.check))); } };
      entry.sync();
      p.items.push(entry);
      const i = p.items.length - 1;
      r.addEventListener("pointerenter", () => hover(p, i));
      r.addEventListener("click", () => pick(p, i));
      rows.append(r);
    });
    node.append(glass, rows);
    node.addEventListener("contextmenu", (e) => { e.preventDefault(); e.stopPropagation(); });
    return p;
  }

  // Swell out of `seed` ({ x, y, w, h, r } in window pixels) into the pane's resting place.
  function swell(p, seed) {
    const b = p.rect, r = parseFloat(getComputedStyle(p.node).borderTopLeftRadius) || 18;
    p.seed = { x: seed.x - b.x, y: seed.y - b.y, w: seed.w, h: seed.h, r: seed.r };
    p.m = Motion.springs({ ...p.seed, o: 0 }, (s) => {
      const w = Math.max(8, s.w), h = Math.max(8, s.h), rr = Math.max(4, Math.min(s.r, w / 2, h / 2));
      const g = p.glass.style;
      g.left = s.x + "px"; g.top = s.y + "px"; g.width = w + "px"; g.height = h + "px"; g.borderRadius = rr + "px";
      g.opacity = Math.min(1, s.o).toFixed(3);
      p.rows.style.clipPath = `inset(${s.y}px ${b.w - s.x - w}px ${b.h - s.y - h}px ${s.x}px round ${rr}px)`;
    });
    p.m.onrest = () => {
      p.rows.style.clipPath = "";
      window.LiteDockGlass?.track?.(p.glass); // bend the edges once the pane has its final size
    };
    p.m.jump({ ...p.seed, o: 0 });
    p.m.to({ x: 0, y: 0, w: b.w, h: b.h, r }, 19, 0.68).to({ o: 1 }, 40, 1);
    const kids = [...p.rows.children].filter((k) => !k.classList.contains("m-lens")).slice(0, 18);
    kids.forEach((k, n) => {
      k.animate(Motion.reduced() ? [{ opacity: 0 }, { opacity: 1 }] : [{ opacity: 0, transform: `translateY(${6 + 3.5 * n}px)` }, { opacity: 1, transform: "none" }],
        { duration: Motion.reduced() ? 90 : 300, delay: Motion.reduced() ? 0 : 50 + n * 12, easing: "cubic-bezier(.22, 1, .36, 1)", fill: "backwards" });
    });
  }

  // Drain back into the seed, then remove.
  function drain(p) {
    if (p.child) closeChild(p);
    p.node.classList.add("closing");
    window.LiteDockGlass?.untrack?.(p.glass);
    Motion.dropLens(p.rows);
    return new Promise((done) => {
      const end = () => { clearTimeout(t); p.m.stop(); p.node.remove(); done(); };
      const t = setTimeout(end, 600); // backstop: a hidden window runs no frames
      p.rows.style.opacity = "0";
      const s = p.seed;
      p.m.onrest = end;
      p.m.to({ x: s.x, y: s.y, w: s.w, h: s.h, r: s.r }, 26, 1).to({ o: 0 }, 17, 1);
    });
  }

  const centre = (x, y) => ({ x: x - SEED / 2, y: y - SEED / 2, w: SEED, h: SEED, r: SEED / 2 });
  const clamp = (v, a, b) => Math.max(a, Math.min(Math.max(a, b), v));

  function mount(p, layer) {
    layer.append(p.node);
    p.node.style.maxHeight = innerHeight - EDGE * 2 + "px";
    return { w: p.node.offsetWidth, h: p.node.offsetHeight };
  }
  function put(p, x, y, size) {
    p.rect = { x: Math.round(x), y: Math.round(y), w: size.w, h: size.h };
    p.node.style.left = p.rect.x + "px";
    p.node.style.top = p.rect.y + "px";
  }

  // ---------------------------------------------------------------- open / close
  function open(items, at = {}) {
    const anchor = at.anchor || null;
    // The press that closed this button's menu also clicks the button: that means "close", not "open again".
    if (anchor && anchor === lastClosed.anchor && performance.now() - lastClosed.t < 500) { lastClosed.anchor = null; return null; }
    close();
    const layer = el("gm-layer");
    // Above everything, open dialogs included. Outside a modal dialog nothing can be clicked, so the menu
    // lives inside the top one.
    const dlg = [...document.querySelectorAll("dialog[open]")].pop();
    (dlg || document.body).append(layer);
    if (layer.showPopover) { layer.setAttribute("popover", "manual"); layer.showPopover(); }
    const p = buildPanel(items, at.minWidth);
    const s = mount(p, layer);
    let seed;
    if (anchor) {
      const r = anchor.getBoundingClientRect();
      const x = at.align === "start" ? r.left : r.left + r.width / 2 - s.w / 2;
      let above = at.place === "above";
      const gap = 8;
      if (above ? r.top - gap - s.h < EDGE && innerHeight - r.bottom > r.top : r.bottom + gap + s.h > innerHeight - EDGE && r.top > innerHeight - r.bottom) above = !above;
      const room = (above ? r.top : innerHeight - r.bottom) - gap - EDGE;
      if (s.h > room) { s.h = Math.max(90, room); p.node.style.maxHeight = s.h + "px"; }
      put(p, clamp(x, EDGE, innerWidth - EDGE - s.w), above ? r.top - gap - s.h : r.bottom + gap, s);
      seed = { x: r.left, y: r.top, w: r.width, h: r.height, r: Math.min(r.height / 2, parseFloat(getComputedStyle(anchor).borderTopLeftRadius) || 8) };
      anchor.setAttribute("aria-expanded", "true");
      anchor.classList.add("menu-open");
    } else {
      const x = at.x ?? innerWidth / 2, y = at.y ?? innerHeight / 2;
      put(p, x + s.w > innerWidth - EDGE ? clamp(x - s.w, EDGE, innerWidth) : x, clamp(y, EDGE, innerHeight - EDGE - s.h), s);
      seed = centre(x, y);
    }
    menu = { layer, panels: [p], anchor, back: document.activeElement, onclose: at.onclose };
    swell(p, seed);
    p.node.focus({ preventScroll: true });
    const on = p.items.findIndex((e) => e.it.radio && val(e.it.check));
    if (at.select && on >= 0) {
      p.items[on].r.scrollIntoView({ block: "center" });
      setActive(p, on);
    }
    return p.node;
  }

  function close({ refocus = false } = {}) {
    const m = menu;
    if (!m) return;
    menu = null;
    clearTimeout(subT);
    lastClosed = { anchor: m.anchor, t: performance.now() };
    m.anchor?.setAttribute("aria-expanded", "false");
    m.anchor?.classList.remove("menu-open");
    if (refocus || m.layer.contains(document.activeElement)) m.back?.focus?.({ preventScroll: true });
    m.onclose?.();
    drain(m.panels[0]).then(() => m.layer.remove());
  }

  let subT = 0;
  function openChild(p, i, focus) {
    const e = p.items[i];
    if (p.child?.index === i) { if (focus) setActive(p.child.panel, 0); return; }
    if (p.child) closeChild(p);
    const c = buildPanel(val(e.it.sub));
    const s = mount(c, menu.layer);
    const r = e.r.getBoundingClientRect();
    const right = p.rect.x + p.rect.w - 5, left = p.rect.x - s.w + 5;
    const toLeft = right + s.w > innerWidth - EDGE && left >= EDGE;
    put(c, toLeft ? left : clamp(right, EDGE, innerWidth - EDGE - s.w), clamp(r.top - 7, EDGE, innerHeight - EDGE - s.h), s);
    menu.panels.push(c);
    p.child = { index: i, panel: c };
    e.r.setAttribute("aria-expanded", "true");
    swell(c, centre(toLeft ? r.left + 14 : r.right - 14, r.top + r.height / 2));
    if (focus) setActive(c, c.items.findIndex((x) => !x.it.disabled));
  }
  function closeChild(p) {
    const c = p.child;
    if (!c) return;
    p.child = null;
    p.items[c.index].r.setAttribute("aria-expanded", "false");
    if (menu) menu.panels = menu.panels.filter((x) => x !== c.panel);
    drain(c.panel);
  }

  // ---------------------------------------------------------------- pointer and keys
  function setActive(p, i, scroll = true) {
    if (p.active === i) return;
    p.items[p.active]?.r.classList.remove("on");
    p.active = i;
    const e = p.items[i];
    if (!e) { p.node.removeAttribute("aria-activedescendant"); return; }
    e.r.classList.add("on");
    p.node.setAttribute("aria-activedescendant", e.r.id);
    if (scroll) { e.r.scrollIntoView({ block: "nearest" }); Motion.lens(p.rows, e.it.disabled ? null : e.r); }
  }
  function hover(p, i) {
    if (!menu || p.node.classList.contains("closing")) return;
    setActive(p, i, false);
    clearTimeout(subT);
    const e = p.items[i];
    if (p.child && p.child.index !== i) subT = setTimeout(() => { closeChild(p); if (e.it.sub && !e.it.disabled) openChild(p, i); }, 140);
    else if (e.it.sub && !e.it.disabled) subT = setTimeout(() => { if (menu) openChild(p, i); }, 110);
  }
  function pick(p, i, byKey = false) {
    const e = p.items[i];
    if (!menu || !e || e.it.disabled || e.it.range) return;
    if (e.it.sub) { clearTimeout(subT); openChild(p, i, byKey); return; }
    if (e.it.keep) {
      e.it.run?.();
      for (const q of menu?.panels || []) q.items.forEach((x) => x.sync());
      return;
    }
    close({ refocus: true });
    e.it.run?.();
  }

  let typed = "", typedAt = 0;
  document.addEventListener("keydown", (ev) => {
    if (!menu) return;
    const p = menu.panels[menu.panels.length - 1];
    const usable = (i) => p.items[i] && !p.items[i].it.disabled;
    const step = (d) => { const n = p.items.length; let i = p.active < 0 && d < 0 ? 0 : p.active; for (let k = 0; k < n; k++) { i = (i + d + n) % n; if (usable(i)) return setActive(p, i); } };
    const cur = p.items[p.active];
    const inRange = ev.target instanceof HTMLInputElement && menu.layer.contains(ev.target);
    let used = true;
    if (ev.key === "Escape") { if (menu.panels.length > 1) closeChild(menu.panels[menu.panels.length - 2]); else close({ refocus: true }); }
    else if (ev.key === "Tab") close({ refocus: true });
    else if (inRange && /^Arrow|^Home|^End|^Page/.test(ev.key)) used = false;
    else if (ev.key === "ArrowDown") step(1);
    else if (ev.key === "ArrowUp") step(-1);
    else if (ev.key === "Home") { setActive(p, -1); step(1); }
    else if (ev.key === "End") { setActive(p, 0); step(-1); }
    else if (ev.key === "ArrowRight") { if (cur?.it.sub && !cur.it.disabled) openChild(p, p.active, true); else if (cur?.it.range) cur.r.querySelector("input").focus(); }
    else if (ev.key === "ArrowLeft") { if (menu.panels.length > 1) closeChild(menu.panels[menu.panels.length - 2]); }
    else if (ev.key === "Enter" || ev.key === " ") { if (cur) pick(p, p.active, true); }
    else if (ev.key.length === 1 && !ev.ctrlKey && !ev.metaKey && !ev.altKey) {
      // Type to jump to a row
      const now = performance.now();
      typed = now - typedAt < 700 ? typed + ev.key.toLowerCase() : ev.key.toLowerCase();
      typedAt = now;
      const n = p.items.length, from = typed.length > 1 ? Math.max(0, p.active) : p.active + 1;
      for (let k = 0; k < n; k++) { const i = (from + k) % n; if (usable(i) && String(p.items[i].it.label || "").toLowerCase().startsWith(typed)) { setActive(p, i); break; } }
    } else if (/^(Shift|Control|Alt|Meta|F\d+)$/.test(ev.key) || ev.ctrlKey || ev.metaKey) { if (ev.ctrlKey && !/^Control$/.test(ev.key)) close(); used = false; }
    if (used) { ev.preventDefault(); ev.stopImmediatePropagation(); }
  }, true);
  document.addEventListener("pointerdown", (e) => { if (menu && !(e.target instanceof Element && e.target.closest(".gmenu"))) close(); }, true);
  window.addEventListener("wheel", (e) => { if (menu && !(e.target instanceof Element && e.target.closest(".gmenu"))) close(); }, { capture: true, passive: true });
  window.addEventListener("blur", () => close());
  window.addEventListener("resize", () => close());

  // ---------------------------------------------------------------- right-click menus
  const contexts = [];
  const editable = (t) => t.closest("textarea, .log-view, input:not([type=checkbox]):not([type=radio]):not([type=range]):not([type=color])");
  document.addEventListener("contextmenu", (e) => {
    const t = e.target;
    if (!(t instanceof Element) || editable(t)) return; // text keeps Windows' cut / copy / paste menu
    e.preventDefault();
    if (document.querySelector("dialog[open]")) return;
    for (const c of contexts) {
      const on = t.closest(c.selector);
      const items = on && c.build(on, e);
      if (!items) continue;
      // The Menu key and Shift+F10 come without a pointer: open next to the focused row.
      const r = on.getBoundingClientRect();
      const inside = e.clientX || e.clientY;
      on.classList.add("menu-for");
      open(items, { x: inside ? e.clientX : r.left + r.width / 2, y: inside ? e.clientY : r.top + r.height / 2, onclose: () => document.querySelectorAll(".menu-for").forEach((x) => x.classList.remove("menu-for")) });
      return;
    }
  });
  const context = (selector, build) => contexts.push({ selector, build });

  // ---------------------------------------------------------------- drop-down lists
  function openSelect(sel) {
    const items = [];
    const add = (o) => items.push({
      label: o.textContent, radio: true, check: o.selected, disabled: o.disabled,
      run: () => {
        if (o.selected) return;
        sel.value = o.value;
        if (!o.selected) o.selected = true; // two options with the same value
        sel.dispatchEvent(new Event("input", { bubbles: true }));
        sel.dispatchEvent(new Event("change", { bubbles: true }));
      },
    });
    for (const c of sel.children) {
      if (c instanceof HTMLOptGroupElement) { items.push({ head: c.label }); [...c.children].forEach(add); }
      else if (c instanceof HTMLOptionElement && !c.hidden) add(c);
    }
    if (items.length) open(items, { anchor: sel, place: "below", align: "start", minWidth: sel.offsetWidth, select: true });
  }
  const isList = (t) => t instanceof HTMLSelectElement && !t.multiple && t.size <= 1 && !t.disabled;
  document.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || !isList(e.target)) return;
    e.preventDefault(); // keeps the plain Windows list closed
    e.target.focus({ preventScroll: true });
    openSelect(e.target);
  });
  document.addEventListener("keydown", (e) => {
    if (menu || !isList(e.target)) return;
    if (e.key === "Enter" || e.key === " " || e.key === "F4" || (e.altKey && /^Arrow(Up|Down)$/.test(e.key))) { e.preventDefault(); openSelect(e.target); }
  });

  window.LiteDockMenu = { open, close, context, isOpen: () => !!menu };
})();
