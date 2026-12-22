// Checks that every number LiteDock shows sits centred in its box (pill, badge, circle, button, key),
// horizontally and vertically, on every screen, in Dark and OLED, at the smallest and a large window, and at
// every zoom step. "Centred" is measured on the ink of the digits (font metrics from the element's own
// font), not on the line box, so a number that looks low or high in a pill is caught.
//   node tools/ui-shots/centering.mjs <out-dir> [--tol 0.75]
// Writes centering-report.json and a picture per screen with each off-centre number outlined; exits 1 when
// any number is off by more than the tolerance (in CSS px). Same stand-in backend as shots.mjs.
import { chromium } from "playwright";
import { readFileSync, mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.resolve(here, "../../ui");
const out = path.resolve(process.argv[2] || "ui-centering");
const tol = Number(process.argv[process.argv.indexOf("--tol") + 1]) || 0.75;
mkdirSync(out, { recursive: true });
const data = JSON.parse(readFileSync(path.join(here, "data.json"), "utf8"));
const mock = readFileSync(path.join(here, "mock.js"), "utf8");
setTimeout(() => { console.error("centering: timed out"); process.exit(1); }, 14 * 60 * 1000).unref();
const browser = await chromium.launch({ args: ["--force-color-profile=srgb"] });

// Runs in the page: finds short numeric texts, their box, and how far the digits' ink is from its centre.
const MEASURE = () => {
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
    // the box must hold just this number (plus maybe an icon), or centring doesn't apply
    const others = (box.textContent || "").replace(full, "").trim();
    if (others.length > 3) continue;
    seen.add(el);
    const cs = getComputedStyle(el);
    cv.font = `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
    const m = cv.measureText(full);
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
    });
  }
  return out;
};

async function open({ theme, w, h, zoom = 100, file = "index.html" }) {
  const z = zoom / 100;
  const ctx = await browser.newContext({ viewport: { width: Math.round(w / z), height: Math.round(h / z) }, deviceScaleFactor: z });
  const p = await ctx.newPage();
  p.setDefaultTimeout(15000);
  const d = structuredClone(data);
  d.cfg.settings.theme = theme;
  d.cfg.settings.glass = "liquid";
  if (zoom !== 100) d.cfg.settings.zoom = zoom;
  await p.addInitScript(`
    window.__LD_DATA = ${JSON.stringify(d)};
    window.__LD_THEME = ${JSON.stringify({ mode: theme, accent: "#7389a9", glass: "liquid", transparency: true })};
    window.__LD_PLUGINS = { plugins: [], hasNode: true };
    ${mock}`);
  await p.goto(pathToFileURL(path.join(ui, file)).href);
  await p.waitForTimeout(1300);
  await p.addStyleTag({ content: "*,*::before,*::after{animation-duration:1ms!important;transition-duration:1ms!important}" });
  return { p, ctx };
}

// UI_SHOTS_LOG=1 also prints each picture into the job log (base64), like shots.mjs.
async function snap(p, name) {
  const buf = await p.screenshot({ path: path.join(out, name + ".png") });
  if (process.env.UI_SHOTS_LOG === "1") {
    const b64 = buf.toString("base64"), n = Math.ceil(b64.length / 8000);
    for (let i = 0; i < n; i++) console.log(`@@SHOT ctr-${name} ${i + 1}/${n} ${b64.slice(i * 8000, (i + 1) * 8000)}`);
  }
}

const SCREENS = [
  ["deck", async (p) => { await p.click('#viewseg button[data-view="deck"]'); }],
  ["keyboard-lighting", async (p) => { await p.click('#viewseg button[data-view="keyboard"]'); await p.waitForTimeout(500); await p.click('.kb-tabs button >> nth=0').catch(() => {}); }],
  ["keyboard-test", async (p) => { await p.click('#viewseg button[data-view="keyboard"]'); await p.waitForTimeout(400); await p.click('.kb-tabs button >> nth=2').catch(() => {}); await p.waitForTimeout(300); await p.keyboard.press("KeyA"); await p.keyboard.press("Space"); }],
  ["keyboard-system", async (p) => { await p.click('#viewseg button[data-view="keyboard"]'); await p.waitForTimeout(400); await p.click('.kb-tabs button >> nth=3').catch(() => {}); }],
  ...["appearance", "lcd", "updates", "about", "device", "plugins"].map((n) => [`settings-${n}`, async (p) => { await p.evaluate((n) => window.openSettings(n), n); }]),
];

const report = { tolerance: tol, results: [], offCentre: [] };
const combos = [];
for (const theme of ["dark", "oled"]) {
  combos.push({ theme, w: 1360, h: 860, zoom: 100 }, { theme, w: 1080, h: 680, zoom: 100 }, { theme, w: 1920, h: 1040, zoom: 100 });
  for (const zoom of [67, 75, 80, 90, 110, 125, 140, 150]) combos.push({ theme, w: 1360, h: 860, zoom });
}
for (const c of combos) {
  const tag = `${c.theme}-${c.w}x${c.h}-z${c.zoom}`;
  const { p, ctx } = await open(c);
  for (const [name, go] of SCREENS) {
    await go(p);
    await p.waitForTimeout(450);
    const found = await p.evaluate(MEASURE);
    const bad = found.filter((f) => Math.abs(f.dx) > tol || Math.abs(f.dy) > tol);
    report.results.push({ combo: tag, screen: name, checked: found.length, off: bad.length });
    for (const b of bad) report.offCentre.push({ combo: tag, screen: name, ...b });
    // pictures only at the standard size and zoom, to keep the set small
    if (c.zoom === 100 && c.w === 1360) {
      await p.evaluate((bad) => {
        for (const b of bad) { const o = document.createElement("div"); o.className = "__ctr"; Object.assign(o.style, { position: "fixed", left: b.rect.x - 2 + "px", top: b.rect.y - 2 + "px", width: b.rect.w + 4 + "px", height: b.rect.h + 4 + "px", outline: "2px solid #ff2d55", zIndex: 99999, pointerEvents: "none", borderRadius: "4px" }); document.body.append(o); }
      }, bad);
      await snap(p, `${c.theme}-${name}`);
      await p.evaluate(() => document.querySelectorAll(".__ctr").forEach((o) => o.remove()));
    }
  }
  await ctx.close();
}
// the tray menu
for (const theme of ["dark", "oled"]) for (const zoom of [100]) {
  const { p, ctx } = await open({ theme, w: 300, h: 380, zoom, file: "tray.html" });
  const found = await p.evaluate(MEASURE);
  const bad = found.filter((f) => Math.abs(f.dx) > tol || Math.abs(f.dy) > tol);
  report.results.push({ combo: `${theme}-tray`, screen: "tray", checked: found.length, off: bad.length });
  for (const b of bad) report.offCentre.push({ combo: `${theme}-tray`, screen: "tray", ...b });
  await snap(p, `${theme}-tray`);
  await ctx.close();
}

// one line per element (worst case across sizes and zooms)
const byEl = new Map();
for (const o of report.offCentre) {
  const k = `${o.screen} | ${o.box} | ${o.el} | "${o.text.replace(/\d/g, "#")}"`;
  const prev = byEl.get(k);
  const worst = Math.max(Math.abs(o.dx), Math.abs(o.dy));
  if (!prev || worst > prev.worst) byEl.set(k, { ...o, worst, combos: (prev?.combos || 0) + 1 });
  else prev.combos++;
}
report.summary = [...byEl.entries()].map(([k, v]) => `${k}: dx ${v.dx}px, dy ${v.dy}px (worst at ${v.combo}; off in ${v.combos} checks)`).sort();
writeFileSync(path.join(out, "centering-report.json"), JSON.stringify(report, null, 2));
console.log("CENTERING SUMMARY");
for (const l of report.summary) console.log("  " + l);
console.log(`checked ${report.results.reduce((a, r) => a + r.checked, 0)} numbers in ${report.results.length} screen states; ${byEl.size} element(s) off centre`);
await browser.close();
if (byEl.size) process.exit(1);
