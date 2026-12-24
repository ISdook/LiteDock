"use strict";
// LiteDock theme engine: Dark (default) / OLED (true black) / Liquid Glass ("glass": clear panes over a colourful
// wallpaper) + a custom accent colour (steel blue by default).
// Light and System were removed in 0.5.5: a saved "light" or "system" opens as Dark.
// Loaded synchronously in <head> (before the stylesheet paints), so the saved theme
// is on the page before the first frame — no flash. Switching only changes the
// `data-theme` attribute and a few CSS variables on <html>; nothing re-renders.
(function () {
  const DEFAULT_ACCENT = "#7389a9";
  const STORE_KEY = "ld-theme";
  const MODES = ["dark", "oled", "glass"];
  // Panels the accent has to stay readable on (mostly what text and borders sit on): the brightest
  // effective colour of the glass panels in style.css (Liquid Glass over the warm glow in Dark, smoked glass
  // over the accent-tinted glow in OLED, clear glass over the wallpaper in Liquid Glass). ui/check-contrast.mjs checks these against the CSS tokens.
  const PANEL = { dark: "#222222", oled: "#171717", glass: "#17626f" };
  // Dark ink for text on accent fills (the design system's pairing: steel blue with #0B0F17, semibold).
  const INK = [11, 15, 23];
  // The default steel blue uses the design system's exact hover / pressed shades.
  const STEEL = { hover: "#869cbd", active: "#6a7f9f" };
  const GLASS_KEY = "ld-glass";
  // How much of the pill's top sheen is left where the text starts (the gradient fades out by mid-height).
  const SHEEN_AT_TEXT = 0.45;
  // Surface materials: Liquid Glass (refraction, specular rims, pointer sheen), Frosted (plain blur) and
  // Solid. data-glass on <html> is "liquid" | "frosted" | "off" (solid keeps the older attribute value).
  const GLASS = ["liquid", "frosted", "solid"];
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

  const resolve = (mode) => (MODES.includes(mode) ? mode : "dark");

  /** All accent tokens for one accent colour on one resolved theme. */
  function derive(accentHex, resolved) {
    const a = parseHex(accentHex) || parseHex(DEFAULT_ACCENT);
    const panel = parseHex(PANEL[resolved] || PANEL.dark);
    const shade = WHITE; // which way "more visible" is on these dark backgrounds
    // Text/icons on accent fills: dark ink while it reads well (≥ 4.5:1, the usual look on mid-tone accents
    // such as steel blue), otherwise whichever of white / ink reads better (deep violet, red → white).
    const on = contrast(a, INK) >= 4.5 ? INK : contrast(a, WHITE) >= contrast(a, INK) ? WHITE : INK;
    // When neither reaches 4.5:1 (some mid-tone violets), the fill under that text is nudged just far enough
    // away from the text colour (a shade darker under white, lighter under ink) to read at 4.5:1.
    const fill = contrast(a, on) >= 4.5 ? a : readable(a, on, on === WHITE ? BLACK : WHITE, 4.5);
    // Hover lightens and pressed darkens (light on dark reads as "lit"). Near-black accents always lighten
    // so the change shows.
    const dark = luminance(a) < 0.03;
    const isSteel = toHex(a) === DEFAULT_ACCENT;
    const hover = isSteel ? parseHex(STEEL.hover) : mix(a, WHITE, 0.12);
    const active = isSteel ? parseHex(STEEL.active) : mix(a, dark ? WHITE : BLACK, 0.14);
    // Accent used as text / links on panels (≥ 4.5:1), and as borders / focus rings (≥ 3:1).
    const text = readable(a, panel, shade, 4.5);
    const border = readable(a, panel, shade, 3);
    // Liquid Glass pills (sliding indicators, primary buttons) carry a white specular sheen on their top
    // half. Text sits on that sheen, so the sheen is kept weak enough that the text on the pill keeps the
    // contrast it has on the plain accent (or 4.5:1, whichever is lower).
    const need = Math.min(4.5, contrast(on, fill));
    let sheen = 0.3;
    while (sheen > 0 && contrast(on, mix(fill, WHITE, sheen * SHEEN_AT_TEXT)) < need - 1e-6) sheen = Math.max(0, sheen - 0.02);
    // Tints are made from the visible border colour, so a near-black accent on OLED still shows.
    return {
      "--glass-pill-sheen": sheen.toFixed(2),
      "--accent": toHex(fill),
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

  // Mono glass (Settings > Appearance > Mono glass, on by default): controls are lit in white instead of the
  // accent colour. The chosen accent is kept for when it is switched off.
  const MONO_KEY = "ld-mono";
  const MONO = "#f4f4f6";
  const readMono = () => { try { return localStorage.getItem(MONO_KEY) !== "off"; } catch { return true; } };
  let mono = readMono();

  let state = { mode: "dark", accent: DEFAULT_ACCENT };
  let resolved = "dark";
  const listeners = [];

  function apply(next) {
    if (next && typeof next.transparency === "boolean") osTransparency = next.transparency;
    if (next && next.strength != null && Number.isFinite(Number(next.strength))) { strength = clampStrength(next.strength); syncStrength(); }
    if (next && GLASS.includes(next.glass)) { glassChoice = next.glass; syncGlass(); }
    else if (next && typeof next.transparency === "boolean") syncGlass();
    const mode = MODES.includes(next && next.mode) ? next.mode : state.mode;
    const accent = normalizeHex(next && next.accent) || DEFAULT_ACCENT;
    state = { mode, accent };
    resolved = resolve(mode);
    const root = document.documentElement;
    root.setAttribute("data-theme", resolved);
    syncGlass(); // the Liquid Glass theme brings its own material
    root.setAttribute("data-theme-mode", mode);
    root.style.colorScheme = "dark";
    root.setAttribute("data-mono", mono ? "on" : "off");
    const vars = derive(mono ? MONO : accent, resolved);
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

  // Surface material (Settings > Appearance > Material). Saved in config.json and injected with the theme;
  // before 0.5.6 it was an on/off switch kept only in localStorage ("on" / "off"), which still counts until a
  // material is chosen. Solid is used whatever the choice while Windows' "Transparency effects" are off (sent
  // by LiteDock as transparency: false) or the WebView reports prefers-reduced-transparency.
  const legacyGlass = (v) => (v === "off" ? "solid" : v === "on" ? "liquid" : GLASS.includes(v) ? v : null);
  function initialGlass() {
    const injected = window.__LD_THEME && window.__LD_THEME.glass;
    if (GLASS.includes(injected)) return injected;
    try { return legacyGlass(localStorage.getItem(GLASS_KEY)) || "liquid"; } catch { return "liquid"; }
  }
  let glassChoice = initialGlass();
  let osTransparency = !(window.__LD_THEME && window.__LD_THEME.transparency === false);
  const transparencyMedia = window.matchMedia ? window.matchMedia("(prefers-reduced-transparency: reduce)") : null;
  const transparencyReduced = () => !osTransparency || !!(transparencyMedia && transparencyMedia.matches);
  // The Liquid Glass theme is always Liquid Glass; the chosen material is kept for the other themes.
  const effective = () => (transparencyReduced() ? "solid" : state.mode === "glass" ? "liquid" : glassChoice);
  function syncGlass() {
    const reduce = transparencyReduced();
    const eff = effective();
    const root = document.documentElement;
    root.setAttribute("data-glass", eff === "solid" ? "off" : eff);
    root.setAttribute("data-glass-choice", glassChoice);
    if (reduce) root.setAttribute("data-transparency", "reduce");
    else root.removeAttribute("data-transparency");
  }
  // Liquid Glass strength 0–100 (blur, edge bending, rims and glow; 50 = the designed look). --glass-k on
  // <html> carries it to style.css (0–1) and ui/liquid-glass.js (lens strength).
  const STRENGTH_KEY = "ld-glass-strength";
  const clampStrength = (n) => Math.max(0, Math.min(100, Math.round(Number(n))));
  function initialStrength() {
    const injected = window.__LD_THEME && window.__LD_THEME.strength;
    if (Number.isFinite(Number(injected)) && injected !== null) return clampStrength(injected);
    try { const v = localStorage.getItem(STRENGTH_KEY); if (v !== null && Number.isFinite(Number(v))) return clampStrength(v); } catch {}
    return 50;
  }
  let strength = initialStrength();
  function syncStrength() { document.documentElement.style.setProperty("--glass-k", String(strength / 100)); }
  function setGlassStrength(n) {
    if (!Number.isFinite(Number(n))) return strength;
    strength = clampStrength(n);
    try { localStorage.setItem(STRENGTH_KEY, String(strength)); } catch {}
    syncStrength();
    return strength;
  }
  window.addEventListener("storage", (e) => { if (e.key === STRENGTH_KEY && e.newValue !== null) { strength = clampStrength(e.newValue); syncStrength(); } });
  syncStrength();
  function glassOn() { return glassChoice; }
  // Accepts a material name; true / false still mean Liquid Glass / Solid (the old switch).
  function setGlass(mode) {
    const m = mode === true ? "liquid" : mode === false ? "solid" : GLASS.includes(mode) ? mode : glassChoice;
    glassChoice = m;
    try { localStorage.setItem(GLASS_KEY, m); } catch {}
    syncGlass();
    return m;
  }
  if (transparencyMedia) {
    if (transparencyMedia.addEventListener) transparencyMedia.addEventListener("change", syncGlass);
    else if (transparencyMedia.addListener) transparencyMedia.addListener(syncGlass);
  }
  // Another window (tray menu / editor) changed the material.
  window.addEventListener("storage", (e) => { if (e.key === GLASS_KEY) { const m = legacyGlass(e.newValue); if (m) { glassChoice = m; syncGlass(); } } });
  syncGlass();
  apply(initial());

  function setMono(on) {
    mono = !!on;
    try { localStorage.setItem(MONO_KEY, mono ? "on" : "off"); } catch {}
    apply(state);
    return mono;
  }
  window.addEventListener("storage", (e) => { if (e.key === MONO_KEY) { mono = e.newValue !== "off"; apply(state); } });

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
    MONO,
    mono: () => mono,
    setMono,
    GLASS,
    glass: glassOn,
    setGlass,
    glassStrength: () => strength,
    setGlassStrength,
    glassEffective: effective,
    transparencyReduced,
    reduceMotionSetting,
    setReduceMotion,
    motionReduced: () => document.documentElement.getAttribute("data-motion") === "reduce",
  };
})();
