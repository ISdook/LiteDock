// LiteDock motion: the scripted half of the animation system.
//
// Timing and easing come from the tokens at the top of style.css (--dur-*, --ease-*, --rise…), so CSS and
// script always move the same way. Only transform and opacity are animated. Every helper is interruptible:
// starting a new animation on an element cancels the one already running, and nothing is left behind
// (no timers or listeners) once it finishes. With reduced motion on (data-motion="reduce", set by theme.js),
// movement is dropped and only a short fade remains.
//
// Things the hand steers (the pill under a tab, the drop under the pointer, menus growing out of a button) are
// moved by springs instead of fixed timings: they keep their speed when the target changes half-way, so nothing
// ever restarts or snaps. One shared frame loop runs them and stops by itself when everything has settled.
(() => {
  const root = document.documentElement;
  const canAnimate = typeof Element !== "undefined" && typeof Element.prototype.animate === "function";

  // ---- tokens (read once, re-read when reduced motion is switched)
  let cache = null;
  function tokens() {
    if (cache) return cache;
    const s = getComputedStyle(root);
    const ms = (n, d) => { const v = parseFloat(s.getPropertyValue(n)); return Number.isFinite(v) ? v : d; };
    const str = (n, d) => s.getPropertyValue(n).trim() || d;
    cache = {
      instant: ms("--dur-instant", 80), fast: ms("--dur-fast", 140), standard: ms("--dur-standard", 220),
      emphasis: ms("--dur-emphasis", 300), exit: ms("--dur-exit", 160), exitEmphasis: ms("--dur-exit-emphasis", 200),
      out: str("--ease-out", "ease-out"), in: str("--ease-in", "ease-in"), std: str("--ease-standard", "ease"),
      rise: ms("--rise", 8), riseSm: ms("--rise-sm", 4), riseView: ms("--rise-view", 6), view: ms("--dur-view", 240), scaleIn: ms("--scale-in", 0.97), stagger: ms("--stagger", 18), settle: str("--ease-settle", "ease-out"),
    };
    return cache;
  }
  new MutationObserver(() => { cache = null; }).observe(root, { attributes: true, attributeFilter: ["data-motion"] });

  const reduced = () => root.getAttribute("data-motion") === "reduce";
  const booting = () => root.hasAttribute("data-booting");
  const live = (el) => canAnimate && el && el.isConnected && !booting();

  // ---- springs
  // springs({x: 0, …}, draw) holds a set of values, each pulled to its target: to({x: 40}, f, z) with f the
  // stiffness (rad/s: 10 slow … 30 quick) and z the damping (1 = no overshoot, .6 = lively).
  // draw(values, speeds) runs once per frame while anything moves.
  const moving = new Set();
  let loop = 0, lastT = 0;
  function tick(now) {
    const dt = Math.min(0.048, Math.max(0.001, (now - lastT) / 1000));
    lastT = now;
    for (const m of [...moving]) if (m.step(dt)) moving.delete(m);
    loop = moving.size ? requestAnimationFrame(tick) : 0;
  }
  function springs(init, draw, eps = 0.04) {
    const c = {}, out = {}, vel = {};
    for (const k in init) c[k] = { x: init[k], v: 0, to: init[k], f: 20, z: 0.7 };
    const show = () => { for (const k in c) { out[k] = c[k].x; vel[k] = c[k].v; } draw(out, vel); };
    const m = {
      step(dt) {
        let rest = true;
        const n = Math.ceil(dt / 0.004), h = dt / n;
        for (const k in c) {
          const s = c[k], e = Math.abs(s.to) <= 1 && Math.abs(s.x) <= 1.5 ? eps / 10 : eps;
          for (let i = 0; i < n; i++) { s.v += (s.f * s.f * (s.to - s.x) - 2 * s.z * s.f * s.v) * h; s.x += s.v * h; }
          if (Math.abs(s.to - s.x) < e && Math.abs(s.v) < e * 12) { s.x = s.to; s.v = 0; } else rest = false;
        }
        show();
        if (rest) { const f = m.onrest; m.onrest = null; f?.(); }
        return rest && !m.busy();
      },
      to(vals, f = 20, z = 0.7) {
        for (const k in vals) Object.assign(c[k], { to: vals[k], f, z });
        if (reduced() || booting()) return m.jump(vals);
        if (!moving.has(m)) moving.add(m);
        if (!loop) { lastT = performance.now(); loop = requestAnimationFrame(tick); }
        return m;
      },
      jump(vals) { for (const k in vals) Object.assign(c[k], { x: vals[k], to: vals[k], v: 0 }); show(); if (!m.busy()) { const f = m.onrest; m.onrest = null; f?.(); } return m; },
      get: (k) => c[k].x,
      target: (k) => c[k].to,
      busy: () => Object.values(c).some((s) => s.x !== s.to || s.v !== 0),
      stop() { moving.delete(m); m.onrest = null; },
      onrest: null,
    };
    return m;
  }

  // ---- enter / exit
  const KINDS = {
    rise: (t) => [{ opacity: 0, transform: `translateY(${t.rise}px)` }, { opacity: 1, transform: "none" }],
    riseSm: (t) => [{ opacity: 0, transform: `translateY(${t.riseSm}px)` }, { opacity: 1, transform: "none" }],
    pop: (t) => [{ opacity: 0, transform: `scale(${t.scaleIn})` }, { opacity: 1, transform: "none" }],
    view: (t) => [{ opacity: 0, transform: `translateY(${t.riseView}px)` }, { opacity: 1, transform: "none" }],
    fade: () => [{ opacity: 0 }, { opacity: 1 }],
    // sideways: the next view or page comes in from the right, the previous one from the left
    next: (t) => [{ opacity: 0, transform: `translateX(${t.riseView * 1.6}px)` }, { opacity: 1, transform: "none" }],
    prev: (t) => [{ opacity: 0, transform: `translateX(${t.riseView * -1.6}px)` }, { opacity: 1, transform: "none" }],
  };
  const opacityOnly = (frames) => frames.map((f) => ({ opacity: f.opacity ?? 1 }));

  // Drops every scripted animation on el, so it shows exactly as its CSS says (fully visible, no offset).
  // This matters for exits: they hold their last frame (opacity 0) with fill "forwards" so the element
  // stays invisible until the caller hides it. A held exit outlives its own `finish` (el._motion is
  // cleared by then), so without this an element shown again later would fade in and then, the moment
  // its enter animation ended, drop back to the held exit frame and vanish. CSS animations and
  // transitions (dialogs, Settings panes) are left alone.
  function clear(el) {
    if (!el) return;
    el._motion?.cancel();
    el._motion = null;
    if (typeof el.getAnimations !== "function") return;
    for (const a of el.getAnimations()) {
      if (typeof CSSAnimation === "function" && a instanceof CSSAnimation) continue;
      if (typeof CSSTransition === "function" && a instanceof CSSTransition) continue;
      a.cancel();
    }
  }

  // Plays `frames` on el, replacing whatever was playing or held there. Returns the Animation (or null).
  function play(el, frames, { duration, easing, delay = 0, fill = "backwards" } = {}) {
    if (!live(el)) { clear(el); return null; }
    clear(el);
    const a = el.animate(reduced() ? opacityOnly(frames) : frames, { duration, easing, delay, fill });
    el._motion = a;
    const done = () => { if (el._motion === a) el._motion = null; };
    a.onfinish = done;
    a.oncancel = done;
    return a;
  }

  // Bring an element in. kind: rise | riseSm | pop | view | fade. speed: fast | standard | view | emphasis.
  function enter(el, { kind = "rise", speed = "standard", delay = 0 } = {}) {
    const t = tokens();
    return play(el, KINDS[kind](t), { duration: t[speed] ?? t.standard, easing: speed === "view" ? t.settle : t.out, delay });
  }

  // Take an element out. Resolves true when the exit finished, false if something interrupted it
  // (callers then leave the element alone). Never leaves a pending promise: a timer backs up the event.
  function exit(el, { kind = "riseSm", speed = "exit" } = {}) {
    if (!live(el)) return Promise.resolve(true);
    const t = tokens();
    const frames = KINDS[kind](t).slice().reverse();
    const a = play(el, frames, { duration: t[speed] ?? t.exit, easing: t.in, fill: "forwards" });
    if (!a) return Promise.resolve(true);
    return new Promise((resolve) => {
      let settled = false;
      const end = (ok) => { if (!settled) { settled = true; clearTimeout(timer); resolve(ok); } };
      const timer = setTimeout(() => end(a.playState === "finished"), (t[speed] ?? t.exit) + 120);
      a.addEventListener("finish", () => end(true), { once: true });
      a.addEventListener("cancel", () => end(false), { once: true });
    });
  }

  // Reveal list items one after another. Only the first `cap` move (the rest are usually off-screen).
  function stagger(els, { kind = "riseSm", speed = "standard", cap = 14 } = {}) {
    const t = tokens();
    let i = 0;
    for (const el of els) {
      if (i >= cap) break;
      enter(el, { kind, speed, delay: i * t.stagger });
      i++;
    }
  }

  // Crossfade a DOM change (theme switch, view switch) with View Transitions where the WebView has them.
  // Rapid calls are safe: a new transition finishes the one before it.
  function swap(update) {
    if (!document.startViewTransition || reduced() || booting()) { update(); return; }
    try { document.startViewTransition(update); } catch { update(); }
  }

  // ---- sliding indicator for segmented controls and tab lists
  // One pill per container sits under the selected button. A spring carries it to the new one: it stretches
  // with its speed and turns clear while it moves (--m, 0…1, read by glass.css), then settles.
  // `data-ind` names a control that is redrawn from scratch (keyboard view) so the pill slides from where
  // the old one was.
  //
  // The pill only reacts to changes made by the page (a different button selected, or the control
  // resized). It never reacts to its own writes: the observer skips records about the pill, and the pill's
  // class is only touched when it really changes. (Before 0.5.3 every placement rewrote the pill's class,
  // which queued another placement on the next frame, forever. Each one cancelled the slide that had just
  // started and restarted it from where the pill was drawn, which in WebView2 is still the old tab, so the
  // pill stayed on the first item and the loop never let the window go idle.)
  const lastBox = new Map();
  function indicator(box) {
    const ind = document.createElement("span");
    ind.className = "m-ind m-off"; // no fade-in: it is placed before the next paint
    ind.setAttribute("aria-hidden", "true");
    box.prepend(ind);
    box.classList.add("has-ind");
    const key = box.dataset.ind || box.id || null;
    let shown = false; // the pill is on screen at `pos`
    let pos = null; // where the pill rests (the end of a slide)
    let onEl = null; // the button it sits under
    const pill = springs({ x: 0, y: 0, w: 0, h: 0 }, (p, v) => {
      const sx = Math.min(26, Math.abs(v.x) * 0.022), sy = Math.min(16, Math.abs(v.y) * 0.02);
      const w = Math.max(0, p.w + sx - sy * 0.35), h = Math.max(0, p.h + sy - sx * 0.12);
      ind.style.width = w + "px";
      ind.style.height = h + "px";
      ind.style.transform = `translate(${p.x - (w - p.w) / 2}px, ${p.y - (h - p.h) / 2}px)`;
      ind.style.setProperty("--m", Math.min(1, (Math.abs(v.x) + Math.abs(v.y)) / 700).toFixed(2));
    });
    const selected = () => [...box.children].find((c) => c !== ind && (c.classList.contains("on") || c.classList.contains("active") || c.getAttribute("aria-selected") === "true"));
    const setOff = (off) => { if (ind.classList.contains("m-off") !== off) ind.classList.toggle("m-off", off); };
    const differs = (a, b) => !a || !b || Math.abs(a.x - b.x) > 0.5 || Math.abs(a.y - b.y) > 0.5 || Math.abs(a.w - b.w) > 0.5 || Math.abs(a.h - b.h) > 0.5;
    // reason: "select" (a different button was chosen) or "layout" (size changed, shown again, first draw).
    const place = (reason) => {
      // A control whose children are replaced wholesale (page tabs) drops the pill too: put it back first.
      if (ind.parentNode !== box) box.prepend(ind);
      const on = selected();
      if (!on) { setOff(true); shown = false; onEl = null; return; }
      // Hidden with its view or dialog: nothing to draw now. The pill is placed (without sliding) once it shows.
      if (!box.offsetWidth) { shown = false; return; }
      const to = { x: on.offsetLeft, y: on.offsetTop, w: on.offsetWidth, h: on.offsetHeight };
      const changed = on !== onEl;
      // Same button, same spot: nothing to do (a slide in progress keeps going).
      if (!changed && shown && !differs(pos, to)) return;
      setOff(false);
      let slide = changed && reason === "select" && shown;
      if (!onEl && box.dataset.ind && lastBox.has(key)) { pill.jump(lastBox.get(key)); slide = true; } // a redrawn control: go on from the old pill
      if (slide) { pill.to({ x: to.x, w: to.w }, 19, 0.66); pill.to({ y: to.y, h: to.h }, 22, 0.68); }
      else pill.jump(to);
      pos = to;
      onEl = on;
      shown = true;
      if (key) lastBox.set(key, to);
    };
    let frame = 0;
    let pending = null;
    const schedule = (reason) => {
      if (pending !== "select") pending = reason; // a selection change wins over a plain resize
      if (frame) return;
      frame = requestAnimationFrame(() => { frame = 0; const r = pending; pending = null; place(r); });
    };
    // Selection changes (class or aria-selected on a button) slide the pill; size changes just move it.
    const mo = new MutationObserver((records) => {
      if (records.some((r) => r.target !== ind && !(r.type === "childList" && [...r.addedNodes, ...r.removedNodes].every((n) => n === ind)))) schedule("select");
    });
    mo.observe(box, { attributes: true, subtree: true, attributeFilter: ["class", "aria-selected"], childList: true });
    const ro = typeof ResizeObserver === "function" ? new ResizeObserver(() => schedule("layout")) : null;
    ro?.observe(box);
    box._ind = { place, disconnect: () => { pill.stop(); mo.disconnect(); ro?.disconnect(); if (frame) cancelAnimationFrame(frame); frame = 0; } };
    place("layout");
  }

  // ---- the drop under the pointer
  // Each list with data-lens="<rows>" has one clear glass drop that flows from row to row with the pointer,
  // stretches with its speed and squashes a little when pressed. It fades out when the pointer leaves.
  const lenses = new WeakMap();
  let lensOn = null;
  function lensOf(group) {
    let l = lenses.get(group);
    if (!l) {
      const el = document.createElement("span");
      el.className = "m-lens";
      el.setAttribute("aria-hidden", "true");
      l = { el, item: null };
      l.m = springs({ x: 0, y: 0, w: 0, h: 0, o: 0, p: 0 }, (s, v) => {
        const sx = Math.min(26, Math.abs(v.x) * 0.02), sy = Math.min(16, Math.abs(v.y) * 0.018);
        const w = Math.max(0, (s.w + sx - sy * 0.5) * (1 - 0.045 * s.p)), h = Math.max(0, (s.h + sy - sx * 0.15) * (1 - 0.11 * s.p));
        el.style.width = w + "px";
        el.style.height = h + "px";
        el.style.transform = `translate(${s.x + (s.w - w) / 2}px, ${s.y + (s.h - h) / 2}px)`;
        el.style.opacity = Math.max(0, Math.min(1, s.o)).toFixed(3);
      });
      lenses.set(group, l);
    }
    if (l.el.parentNode !== group) group.prepend(l.el);
    return l;
  }
  function lens(group, item) {
    if (lensOn && lensOn !== group) { const o = lenses.get(lensOn); o.item = null; o.m.to({ o: 0, p: 0 }, 16, 1); }
    lensOn = group;
    if (!group) return;
    const l = lensOf(group);
    if (!item) { l.item = null; l.m.to({ o: 0, p: 0 }, 16, 1); return; }
    if (l.item === item) return;
    const g = group.getBoundingClientRect(), r = item.getBoundingClientRect();
    if (!g.width || !r.width) return;
    const z = g.width / group.offsetWidth || 1; // a group drawn scaled (a dialog swelling in)
    const to = { x: (r.left - g.left) / z + group.scrollLeft - group.clientLeft, y: (r.top - g.top) / z + group.scrollTop - group.clientTop, w: r.width / z, h: r.height / z };
    if (l.m.get("o") < 0.08) { l.m.jump({ ...to, o: l.m.get("o") }); l.m.to({ o: 1 }, 22, 1); }
    else { l.m.to({ x: to.x, y: to.y }, 24, 0.74); l.m.to({ w: to.w, h: to.h }, 22, 0.62); l.m.to({ o: 1 }, 22, 1); }
    l.item = item;
  }
  const dropLens = (group) => { if (lensOn === group) lens(null); }; // a list that is going away
  const lensAt = (t) => {
    const group = t instanceof Element && !document.body.classList.contains("dragging") ? t.closest("[data-lens]") : null;
    const item = group ? t.closest(group.dataset.lens) : null;
    return [group, item && group.contains(item) && !item.disabled && item.getAttribute("aria-disabled") !== "true" ? item : null];
  };
  document.addEventListener("pointerover", (e) => { if (e.pointerType !== "touch") { const [g, i] = lensAt(e.target); if (g || lensOn) lens(g, i); } }, { passive: true });
  root.addEventListener("pointerleave", () => lens(null), { passive: true });
  document.addEventListener("pointerdown", (e) => { const [g, i] = lensAt(e.target); if (i && lenses.get(g)?.item === i) lenses.get(g).m.to({ p: 1 }, 30, 0.6); }, { passive: true });
  for (const ev of ["pointerup", "pointercancel"]) document.addEventListener(ev, () => { if (lensOn) lenses.get(lensOn).m.to({ p: 0 }, 17, 0.42); }, { passive: true });

  // ---- switches can be dragged as well as clicked
  document.addEventListener("pointerdown", (e) => {
    const sw = e.target instanceof Element && e.target.closest("input.switch");
    if (!sw || sw.disabled || e.button !== 0) return;
    const x0 = e.clientX;
    let dragged = false;
    const move = (ev) => {
      if (Math.abs(ev.clientX - x0) > 6) dragged = true;
      if (!dragged) return;
      const r = sw.getBoundingClientRect(), on = ev.clientX > r.left + r.width / 2;
      if (on !== sw.checked) { sw.checked = on; sw.dispatchEvent(new Event("change", { bubbles: true })); }
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", up);
      // the click that ends a drag must not flip the switch once more
      if (dragged) { const eat = (ev) => { ev.preventDefault(); ev.stopPropagation(); }; window.addEventListener("click", eat, { capture: true, once: true }); setTimeout(() => window.removeEventListener("click", eat, true), 0); }
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", up);
  }, { passive: true });

  const IND = ".seg, .viewseg, .set-tabs, .kb-tabs, .tabs";
  const attached = new Set();
  function attach(scope = document) {
    // Controls that were redrawn away stop being watched, so nothing keeps them alive.
    for (const box of attached) if (!box.isConnected) { box._ind.disconnect(); attached.delete(box); }
    const boxes = [...(scope.querySelectorAll?.(IND) || [])];
    if (scope.matches?.(IND)) boxes.unshift(scope);
    for (const box of boxes) if (!box._ind) { indicator(box); attached.add(box); }
  }

  // ---- dialogs: exit animation before they really close
  // close() (and Esc) first plays the .closing animation from style.css, then closes. Opening the dialog
  // again while it is closing cancels the exit, so quick close/open never gets stuck half-way.
  if (typeof HTMLDialogElement === "function") {
    const P = HTMLDialogElement.prototype;
    const nativeClose = P.close;
    const nativeModal = P.showModal;
    const nativeShow = P.show;
    const stopClosing = (d) => {
      if (!d._closing) return false;
      clearTimeout(d._closeT);
      d._closing = false;
      d.classList.remove("closing");
      return true;
    };
    P.close = function (value) {
      if (!this.open) return nativeClose.call(this, value);
      if (this._closing) return;
      if (!canAnimate || booting()) return nativeClose.call(this, value);
      this._closing = true;
      this.classList.add("closing");
      this._closeT = setTimeout(() => {
        if (!this._closing) return;
        stopClosing(this);
        nativeClose.call(this, value);
      }, tokens().exitEmphasis);
    };
    // A dialog swells out of the button that opened it (the last press), or out of its own middle.
    let pressX = 0, pressY = 0, pressT = -1e9;
    document.addEventListener("pointerdown", (e) => { pressX = e.clientX; pressY = e.clientY; pressT = performance.now(); }, { capture: true, passive: true });
    P.showModal = function () {
      if (stopClosing(this) && this.open) return;
      if (this.open) return;
      nativeModal.call(this);
      const near = performance.now() - pressT < 1500;
      this.style.transformOrigin = near ? `${pressX - this.offsetLeft}px ${pressY - this.offsetTop}px` : "";
    };
    P.show = function () {
      if (stopClosing(this) && this.open) return;
      if (this.open) return;
      return nativeShow.call(this);
    };
    // Esc: let the dialog's own listeners run first (Settings uses Esc to clear its search), then animate.
    document.addEventListener("cancel", (e) => {
      const d = e.target;
      if (!(d instanceof HTMLDialogElement)) return;
      d.addEventListener("cancel", (ev) => {
        if (ev.defaultPrevented || !ev.cancelable) return;
        ev.preventDefault();
        d.close();
      }, { once: true });
    }, true);
  }

  // ---- first paint
  // index.html starts with data-booting (no transitions while the first screen is built). app.js calls
  // ready() once it has drawn; a timer makes sure motion comes on even if start-up fails part-way.
  let readyT = setTimeout(ready, 4000);
  function ready() {
    clearTimeout(readyT);
    if (!booting()) return;
    requestAnimationFrame(() => requestAnimationFrame(() => root.removeAttribute("data-booting")));
  }

  window.LiteDockMotion = { tokens, reduced, enter, exit, stagger, swap, attach, ready, play, clear, springs, lens, dropLens };
})();
