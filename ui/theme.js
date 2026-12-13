"use strict";
// LiteDock theme engine: Dark (default) / OLED (true black) + a custom accent colour (steel blue by default).
// Light and System were removed in 0.5.5: a saved "light" or "system" opens as Dark.
// Loaded synchronously in <head> (before the stylesheet paints), so the saved theme
// is on the page before the first frame — no flash. Switching only changes the
// `data-theme` attribute and a few CSS variables on <html>; nothing re-renders.
(function () {
  const DEFAULT_ACCENT = "#7389a9";
  const STORE_KEY = "ld-theme";
  const MODES = ["dark", "oled"];
  // Panels the accent has to stay readable on (mostly what text and borders sit on).
  // These are the effective colours of the glass panels in style.css.
  const PANEL = { dark: "#11141d", oled: "#000000" };
  // Dark ink for text on accent fills (the design system's pairing: steel blue with #0B0F17, semibold).
  const INK = [11, 15, 23];
  // The default steel blue uses the design system's exact hover / pressed shades.
  const STEEL = { hover: "#869cbd", active: "#627796" };
  const GLASS_KEY = "ld-glass";
  const WHITE = [255, 255, 255];
  const BLACK = [0, 0, 0];

  function parseHex(s) {
    if (typeof s !== "string") return null;
    let h = s.trim().replace(/^#/, "");
    if (/^[0-9a-f]{3}$/i.test(h)) h = h.split("").map((c) => c + c).join("");
    if (!/^[0-9a-f]{6}$/i.test(h)) return null;
    return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16));
  }
  const toHex = (rgb) => "#" + rgb.map((c) => Math.round(Math.max(0, Math.min(255, c))).toString(16).padStart(2, "0")).join("");
  const rgba = (rgb, a) => `rgba(${rgb.map(Math.round).join(", ")}, ${a})`;
  const mix = (a, b, t) => a.map((c, i) => c + (b[i] - c) * t);
  /** WCAG relative luminance. */
  function luminance(rgb) {
    const [r, g, b] = rgb.map((c) => {
      c /= 255;
      return c <= 0.03928 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4);
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  }
  function contrast(a, b) {
    const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
    return (x + 0.05) / (y + 0.05);
  }
  /** Move `c` toward `toward` until it reaches `ratio` contrast against `bg`. */
  function readable(c, bg, toward, ratio) {
    for (let t = 0; t <= 1.0001; t += 0.04) {
      const m = mix(c, toward, t);
      if (contrast(m, bg) >= ratio) return m;
    }
    return toward;
  }

  /** "#7C5CFF" / "7c5cff" / "#abc" → "#7c5cff", or null. */
  function normalizeHex(s) {
    const rgb = parseHex(s);
    return rgb ? toHex(rgb) : null;
  }

  const resolve = (mode) => (mode === "oled" ? "oled" : "dark");

  /** All accent tokens for one accent colour on one resolved theme. */
  function derive(accentHex, resolved) {
    const a = parseHex(accentHex) || parseHex(DEFAULT_ACCENT);
    const panel = parseHex(PANEL[resolved] || PANEL.dark);
    const shade = WHITE; // which way "more visible" is on these dark backgrounds
    // Text/icons on accent fills: dark ink while it reads well (≥ 4.5:1, the usual look on mid-tone accents
    // such as steel blue), otherwise whichever of white / ink reads better (deep violet, red → white).
    const on = contrast(a, INK) >= 4.5 ? INK : contrast(a, WHITE) >= contrast(a, INK) ? WHITE : INK;
    // Hover lightens and pressed darkens (light on dark reads as "lit"). Near-black accents always lighten
    // so the change shows.
    const dark = luminance(a) < 0.03;
    const isSteel = toHex(a) === DEFAULT_ACCENT;
    const hover = isSteel ? parseHex(STEEL.hover) : mix(a, WHITE, 0.12);
    const active = isSteel ? parseHex(STEEL.active) : mix(a, dark ? WHITE : BLACK, 0.14);
    // Accent used as text / links on panels (≥ 4.5:1), and as borders / focus rings (≥ 3:1).
    const text = readable(a, panel, shade, 4.5);
    const border = readable(a, panel, shade, 3);
    // Tints are made from the visible border colour, so a near-black accent on OLED still shows.
    return {
      "--accent": toHex(a),
      "--accent-hover": toHex(hover),
      "--accent-active": toHex(active),
      "--on-accent": toHex(on),
      "--accent-text": toHex(text),
      "--accent2": toHex(text),
      "--accent-border": toHex(border),
      "--accent-subtle": rgba(border, 0.16),
      "--accent-subtle-2": rgba(border, 0.26),
      "--accent-ring": rgba(border, 0.45),
      "--accent-glow": rgba(border, 0.4),
    };
  }

  // ---------------------------------------------------------------- state
  function initial() {
    const injected = window.__LD_THEME; // put there by LiteDock (from config.json) before the page loads
    if (injected && MODES.includes(injected.mode)) return injected;
    try {
      const saved = JSON.parse(localStorage.getItem(STORE_KEY) || "null");
      if (saved && MODES.includes(saved.mode)) return saved;
    } catch {}
    return { mode: "dark", accent: DEFAULT_ACCENT };
  }

  let state = { mode: "dark", accent: DEFAULT_ACCENT };
  let resolved = "dark";
  const listeners = [];

  function apply(next) {
    const mode = MODES.includes(next && next.mode) ? next.mode : state.mode;
    const accent = normalizeHex(next && next.accent) || DEFAULT_ACCENT;
    state = { mode, accent };
    resolved = resolve(mode);
    const root = document.documentElement;
    root.setAttribute("data-theme", resolved);
    root.setAttribute("data-theme-mode", mode);
    root.style.colorScheme = "dark";
    const vars = derive(accent, resolved);
    for (const k in vars) root.style.setProperty(k, vars[k]);
    try {
      localStorage.setItem(STORE_KEY, JSON.stringify(state));
    } catch {}
    for (const fn of listeners) {
      try {
        fn(state, resolved);
      } catch {}
    }
    return resolved;
  }

  apply(initial());

  // Glass effects (translucent, blurred floating layers) can be turned off in Settings.
  // Stored per machine; applied here before the first paint like the theme.
  function glassOn() {
    try { return localStorage.getItem(GLASS_KEY) !== "off"; } catch { return true; }
  }
  function setGlass(on) {
    document.documentElement.setAttribute("data-glass", on ? "on" : "off");
    try { localStorage.setItem(GLASS_KEY, on ? "on" : "off"); } catch {}
  }
  document.documentElement.setAttribute("data-glass", glassOn() ? "on" : "off");

  // Reduced motion: on when Windows' animation effects are off, or when "Reduce motion" is on in Settings.
  // data-motion="reduce" swaps the motion tokens in style.css for quick fades; set before the first paint.
  const MOTION_KEY = "ld-motion";
  const motionMedia = window.matchMedia ? window.matchMedia("(prefers-reduced-motion: reduce)") : null;
  function reduceMotionSetting() {
    try { return localStorage.getItem(MOTION_KEY) === "reduce"; } catch { return false; }
  }
  function syncMotion() {
    const reduce = reduceMotionSetting() || !!(motionMedia && motionMedia.matches);
    document.documentElement.setAttribute("data-motion", reduce ? "reduce" : "full");
  }
  function setReduceMotion(on) {
    try { if (on) localStorage.setItem(MOTION_KEY, "reduce"); else localStorage.removeItem(MOTION_KEY); } catch {}
    syncMotion();
  }
  if (motionMedia) {
    if (motionMedia.addEventListener) motionMedia.addEventListener("change", syncMotion);
    else if (motionMedia.addListener) motionMedia.addListener(syncMotion);
  }
  // The tray menu is a separate window: follow a change made in Settings there too.
  window.addEventListener("storage", (e) => { if (e.key === MOTION_KEY) syncMotion(); });
  syncMotion();

  window.LiteDockTheme = {
    DEFAULT_ACCENT,
    MODES,
    apply,
    get: () => ({ ...state, resolved }),
    onChange: (fn) => listeners.push(fn),
    derive,
    contrast: (a, b) => contrast(parseHex(a), parseHex(b)),
    normalizeHex,
    glass: glassOn,
    setGlass,
    reduceMotionSetting,
    setReduceMotion,
    motionReduced: () => document.documentElement.getAttribute("data-motion") === "reduce",
  };
})();
