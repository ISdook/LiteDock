// LiteDock motion: the scripted half of the animation system.
//
// Timing and easing come from the tokens at the top of style.css (--dur-*, --ease-*, --rise…), so CSS and
// script always move the same way. Only transform and opacity are animated. Every helper is interruptible:
// starting a new animation on an element cancels the one already running, and nothing is left behind
// (no timers or listeners) once it finishes. With reduced motion on (data-motion="reduce", set by theme.js),
// movement is dropped and only a short fade remains.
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
      rise: ms("--rise", 8), riseSm: ms("--rise-sm", 4), riseView: ms("--rise-view", 6), view: ms("--dur-view", 240), scaleIn: ms("--scale-in", 0.97), stagger: ms("--stagger", 18),
    };
    return cache;
  }
  new MutationObserver(() => { cache = null; }).observe(root, { attributes: true, attributeFilter: ["data-motion"] });

  const reduced = () => root.getAttribute("data-motion") === "reduce";
  const booting = () => root.hasAttribute("data-booting");
  const live = (el) => canAnimate && el && el.isConnected && !booting();

  // ---- enter / exit
  const KINDS = {
    rise: (t) => [{ opacity: 0, transform: `translateY(${t.rise}px)` }, { opacity: 1, transform: "none" }],
    riseSm: (t) => [{ opacity: 0, transform: `translateY(${t.riseSm}px)` }, { opacity: 1, transform: "none" }],
    pop: (t) => [{ opacity: 0, transform: `scale(${t.scaleIn})` }, { opacity: 1, transform: "none" }],
    view: (t) => [{ opacity: 0, transform: `translateY(${t.riseView}px)` }, { opacity: 1, transform: "none" }],
    fade: () => [{ opacity: 0 }, { opacity: 1 }],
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
    return play(el, KINDS[kind](t), { duration: t[speed] ?? t.standard, easing: t.out, delay });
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
  // One pill per container sits under the selected button and slides (FLIP: transform only) to the new one.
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
    const selected = () => [...box.children].find((c) => c !== ind && (c.classList.contains("on") || c.classList.contains("active") || c.getAttribute("aria-selected") === "true"));
    const setOff = (off) => { if (ind.classList.contains("m-off") !== off) ind.classList.toggle("m-off", off); };
    const drawn = () => {
      // Where the pill is on screen right now, mid-slide included.
      const cs = getComputedStyle(ind).transform;
      const m = new DOMMatrixReadOnly(cs === "none" ? undefined : cs);
      return { x: m.e, y: m.f, w: ind.offsetWidth * m.a, h: ind.offsetHeight * m.d };
    };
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
      const sliding = !!ind._a;
      // Same button, same spot: nothing to do (a slide in progress keeps going).
      if (!changed && shown && !differs(pos, to)) return;
      let from = null;
      if (changed && reason === "select") from = shown ? (sliding ? drawn() : pos) : !onEl && box.dataset.ind ? lastBox.get(key) : null;
      else if (!onEl && box.dataset.ind) from = lastBox.get(key); // a redrawn control: slide on from the old pill
      ind._a?.cancel();
      ind._a = null;
      ind.style.width = to.w + "px";
      ind.style.height = to.h + "px";
      ind.style.transform = `translate(${to.x}px, ${to.y}px)`;
      setOff(false);
      if (from && differs(from, to) && canAnimate && !reduced() && !booting()) {
        const t = tokens();
        const a = ind.animate(
          [{ transform: `translate(${from.x}px, ${from.y}px) scale(${from.w / to.w}, ${from.h / to.h})` }, { transform: `translate(${to.x}px, ${to.y}px)` }],
          { duration: t.standard, easing: t.std },
        );
        ind._a = a;
        a.onfinish = a.oncancel = () => { if (ind._a === a) ind._a = null; };
      }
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
    box._ind = { place, disconnect: () => { mo.disconnect(); ro?.disconnect(); if (frame) cancelAnimationFrame(frame); frame = 0; } };
    place("layout");
  }
  const IND = ".seg, .viewseg, .set-tabs, .kb-tabs, .theme-switch, .tabs";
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
    P.showModal = function () {
      if (stopClosing(this) && this.open) return;
      if (this.open) return;
      return nativeModal.call(this);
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

  window.LiteDockMotion = { tokens, reduced, enter, exit, stagger, swap, attach, ready, play, clear };
})();
