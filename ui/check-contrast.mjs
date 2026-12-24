// Contrast check for LiteDock's themes and Liquid Glass material (run: node ui/check-contrast.mjs).
//
// Reads the colour tokens from ui/style.css and the accent maths from ui/theme.js, works out the effective
// colour of every glass surface over the brightest and the darkest spot of the canvas behind it (the warm glow
// in Dark, the accent glow in OLED, the brightest key glow, in any hue, in Liquid Glass, with the backdrop's colour boost), and checks WCAG AA:
//   text ≥ 4.5:1 (body, secondary and helper text, accent-coloured text, text on accent pills incl. their sheen)
//   UI ≥ 3:1 (accent borders and focus rings).
// It also checks that theme.js' PANEL (what accents are made readable against) is at least as bright as the
// brightest glass panel, so the accent maths stays on the safe side. Exits 1 on any failure.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const here = (f) => fileURLToPath(new URL(f, import.meta.url));
const css = readFileSync(here("./style.css"), "utf8");
const themeSrc = readFileSync(here("./theme.js"), "utf8");

// ---------------------------------------------------------------- colours
const hex = (h) => { h = h.replace("#", ""); if (h.length === 3) h = [...h].map((c) => c + c).join(""); return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)); };
function parse(v) {
  v = v.trim();
  if (v.startsWith("#")) return { rgb: hex(v), a: 1 };
  const m = v.match(/rgba?\(([^)]+)\)/);
  if (!m) throw new Error("can't read colour " + v);
  const p = m[1].split(",").map((x) => parseFloat(x));
  return { rgb: p.slice(0, 3), a: p[3] ?? 1 };
}
const over = (top, bottom) => top.rgb.map((c, i) => c * top.a + bottom[i] * (1 - top.a));
const lum = (rgb) => { const [r, g, b] = rgb.map((c) => { c /= 255; return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
const toHex = (rgb) => "#" + rgb.map((c) => Math.round(Math.max(0, Math.min(255, c))).toString(16).padStart(2, "0")).join("");
// CSS saturate() on a colour (the backdrop-filter's colour boost).
function saturate(rgb, s) {
  const [r, g, b] = rgb;
  const m = [
    [0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s],
    [0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s],
    [0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s],
  ];
  return m.map((row) => Math.max(0, Math.min(255, row[0] * r + row[1] * g + row[2] * b)));
}

// ---------------------------------------------------------------- tokens from style.css
function block(selector) {
  const i = css.indexOf(selector + " {");
  if (i < 0) throw new Error("no block " + selector);
  const j = css.indexOf("\n}", i);
  const out = {};
  for (const m of css.slice(i, j).matchAll(/(--[\w-]+):\s*([^;]+);/g)) out[m[1]] = m[2].trim();
  return out;
}
const dark = block(':root, [data-theme="dark"]');
const oled = { ...dark, ...block('[data-theme="oled"]') };
const glass = { ...dark, ...block('[data-theme="glass"]') };
const T = { dark, oled, glass };
const THEMES = Object.keys(T);

// theme.js, run against a minimal page
const sandbox = {
  window: {}, localStorage: { getItem: () => null, setItem() {}, removeItem() {} },
  document: { documentElement: { setAttribute() {}, removeAttribute() {}, getAttribute: () => null, style: { setProperty() {} } } },
  matchMedia: () => ({ matches: false }),
};
sandbox.window = sandbox;
sandbox.window.addEventListener = () => {};
vm.createContext(sandbox);
vm.runInContext(themeSrc, sandbox);
const Theme = sandbox.LiteDockTheme;
const PANEL = (themeSrc.match(/const PANEL = \{ dark: "(#[0-9a-f]{6})", oled: "(#[0-9a-f]{6})", glass: "(#[0-9a-f]{6})" \}/i) || []).slice(1);
const SHEEN_AT_TEXT = parseFloat((themeSrc.match(/SHEEN_AT_TEXT = ([\d.]+)/) || [])[1]);
const PRESETS = [...readFileSync(here("./app.js"), "utf8").matchAll(/\["(#[0-9a-f]{6})", "[^"]+"\]/g)].map((m) => m[1]);
PRESETS.push(Theme.MONO); // White controls

// key-glow.js, for its cap: the brightest a key picture of any colour can glow
vm.runInContext(readFileSync(here("./key-glow.js"), "utf8"), Object.assign(sandbox, { document: { ...sandbox.document, readyState: "loading", addEventListener() {} } }));
const KeyGlow = sandbox.KeyGlow;
const HUES = ["#ffffff", "#ff0000", "#ff8000", "#ffff00", "#00ff00", "#00ffff", "#0080ff", "#0000ff", "#8000ff", "#ff00ff", "#ff0080", "#ff8080", "#80ff80", "#8080ff"].map(hex);

let fails = 0;
const check = (ok, msg) => { if (!ok) { fails++; console.log("FAIL " + msg); } };
const SAT = 1.4; // the most any backdrop filter boosts colour

for (const theme of THEMES) {
  const t = T[theme];
  const bg = hex(t["--bg"]);
  for (const accent of PRESETS) {
    // Backdrops: plain canvas, and the brightest spot of the glow behind the glass.
    let glow;
    if (theme === "dark") glow = over({ rgb: [165, 92, 38], a: 0.22 }, bg);
    else if (theme === "glass") glow = null;
    else glow = over({ rgb: hex(accent), a: 0.04 }, over({ rgb: hex(accent), a: 0.08 }, bg));
    const glows = glow ? [glow] : HUES.map(KeyGlow.cap); // key-glow.js darkens every pixel to its PEAK
    const backdrops = [bg, ...glows.map((g) => saturate(g, SAT))];
    const surfaces = {
      solid: t["--solid"],
      ...(theme !== "glass" ? { frosted: t["--panel"] } : {
        "liquid bars": t["--glass-bg"], "liquid panes": t["--glass-bg-content"], "liquid dialog": t["--glass-bg-elevated"],
        "liquid canvas": "rgba(0, 0, 0, 0)", // headings and notes sit straight on it
      }),
    };
    const d = Theme.derive(accent, theme);
    for (const [name, fill] of Object.entries(surfaces)) {
      for (const b of name === "liquid canvas" ? glows : backdrops) {
        const panel = over(parse(fill), b);
        for (const tok of ["--text", "--text-strong", "--muted", "--faint"]) {
          const r = ratio(hex(t[tok]), panel);
          check(r >= 4.5, `${theme} ${name}: ${tok} ${t[tok]} on ${toHex(panel)} is ${r.toFixed(2)}:1`);
        }
        const at = ratio(hex(d["--accent-text"]), panel);
        check(at >= 4.5, `${theme} ${name} accent ${accent}: accent text ${d["--accent-text"]} on ${toHex(panel)} is ${at.toFixed(2)}:1`);
        const ab = ratio(hex(d["--accent-border"]), panel);
        check(ab >= 3, `${theme} ${name} accent ${accent}: accent border ${d["--accent-border"]} on ${toHex(panel)} is ${ab.toFixed(2)}:1`);
        if (name !== "solid") {
          const p = hex(PANEL[THEMES.indexOf(theme)]);
          check(lum(p) + 1e-9 >= lum(panel), `${theme} ${name}: theme.js PANEL ${toHex(p)} is darker than the panel ${toHex(panel)}`);
        }
      }
    }
    // Text on an accent pill / primary button, plain and under its specular cap.
    const on = hex(d["--on-accent"]), a = hex(d["--accent"]);
    const sheen = parseFloat(d["--glass-pill-sheen"]);
    const capped = over({ rgb: [255, 255, 255], a: sheen * SHEEN_AT_TEXT }, a);
    const base = ratio(on, a), withCap = ratio(on, capped);
    check(withCap >= Math.min(4.5, base) - 1e-6, `${theme} accent ${accent}: pill text ${d["--on-accent"]} drops to ${withCap.toFixed(2)}:1 under the sheen (plain ${base.toFixed(2)}:1)`);
    check(base >= 4.5, `${theme} accent ${accent}: text ${d["--on-accent"]} on the accent fill ${d["--accent"]} is ${base.toFixed(2)}:1`);
  }
}

// Menus sit over whatever is there, a white key picture at worst: nearly solid in Dark and OLED, clear glass over a
// backdrop darkened by its filter in Liquid Glass.
const glassCss = readFileSync(here("./glass.css"), "utf8");
const menuMuted = (glassCss.match(/\.gm-layer \{ --muted: (#[0-9a-f]{6}); --bad: (#[0-9a-f]{6});/) || []);
for (const theme of THEMES) {
  const t = T[theme], liquid = theme === "glass", dim = liquid ? parseFloat(t["--glass-menu-dim"]) : 1;
  const panel = over(parse(t[liquid ? "--glass-bg-menu" : "--float"]), [255, 255, 255].map((c) => c * dim));
  for (const [name, c, need] of [["text", t["--text"], 4.5], ["shortcuts", menuMuted[1], 4.5], ["delete", menuMuted[2], 3]]) {
    const r = ratio(hex(c), panel);
    check(r >= need, `${theme} menu over white: ${name} ${c} on ${toHex(panel)} is ${r.toFixed(2)}:1`);
  }
}

console.log(fails ? `${fails} contrast check(s) failed` : "All contrast checks passed (Dark, OLED, Liquid Glass; also with transparency off; " + PRESETS.length + " accents).");
process.exit(fails ? 1 : 0);
