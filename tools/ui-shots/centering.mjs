// Checks that every number LiteDock shows sits centred in its box (pill, badge, circle, button, key),
// horizontally and vertically, on every screen, in Dark and OLED, at the smallest and a large window, and at
// every zoom step. "Centred" is measured on the ink of the digits (font metrics from the element's own
// font), not on the line box, so a number that looks low or high in a pill is caught.
//   node tools/ui-shots/centering.mjs <out-dir> [--tol 0.75] [--edge] [--before]
// --edge: use Microsoft Edge (on Windows: the same engine and fonts as WebView2, Segoe UI included).
// --before: switch the cap-height trimming off (:root.ld-before), to show how numbers sat before it.
// Writes centering-report.json and a picture per screen with each off-centre number outlined; exits 1 when
// any number is off by more than the tolerance (in CSS px). Same stand-in backend as shots.mjs.
import { chromium } from "playwright-core";
import { readFileSync, mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import path from "node:path";
import { MEASURE, UNWRAP, PIXEL_CSS, PIXELS, summarise } from "./centering-lib.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.resolve(here, "../../ui");
const out = path.resolve(process.argv[2] || "ui-centering");
// Off = more than 0.75 CSS px AND more than 0.8 of a screen pixel. Glyphs are drawn on whole screen pixels, so
// at 67-90% zoom up to half a screen pixel (about 0.75 CSS px) of rounding is unavoidable.
const tol = Number(process.argv[process.argv.indexOf("--tol") + 1]) || 0.75;
const tolDev = 0.8;
const isOff = (f, dpr) => (Math.abs(f.dx) > tol && Math.abs(f.dx) * dpr > tolDev) || (Math.abs(f.dy) > tol && Math.abs(f.dy) * dpr > tolDev);
mkdirSync(out, { recursive: true });
const data = JSON.parse(readFileSync(path.join(here, "data.json"), "utf8"));
const mock = readFileSync(path.join(here, "mock.js"), "utf8");
setTimeout(() => { console.error("centering: timed out"); process.exit(1); }, 14 * 60 * 1000).unref();
const edge = process.argv.includes("--edge");
const before = process.argv.includes("--before");
const browser = await chromium.launch({ args: ["--force-color-profile=srgb"], ...(edge ? { channel: "msedge" } : {}) });
const prefix = (edge ? "edge-" : "") + (before ? "before-" : "");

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
  await p.addStyleTag({ content: "*,*::before,*::after{animation-duration:1ms!important;transition-duration:1ms!important}" + PIXEL_CSS });
  if (before) await p.evaluate(() => document.documentElement.classList.add("ld-before"));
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

// Measures one screen state: the font-metric estimate (dx/dy) and the drawn pixels (pdx/pdy). The pixels decide:
// a number counts as off when its drawn ink is off by more than the tolerance.
async function measure(p) {
  // no pointer sheen while picturing: it follows the mouse and would differ between the three pictures
  await p.evaluate(() => { window.dispatchEvent(new Event("blur")); document.querySelectorAll(".lg-hot").forEach((e) => e.classList.remove("lg-hot")); });
  const found = await p.evaluate(MEASURE, true);
  const shot = async (cls) => {
    await p.evaluate((cls) => { document.documentElement.classList.remove("ld-hd", "ld-ht"); document.documentElement.classList.add("ld-px", ...cls); }, cls);
    await p.waitForTimeout(60);
    return (await p.screenshot({ animations: "disabled", caret: "hide" })).toString("base64");
  };
  const a = await shot([]), d = await shot(["ld-hd"]), t = await shot(["ld-ht"]);
  await p.evaluate(() => document.documentElement.classList.remove("ld-px", "ld-hd", "ld-ht"));
  const px = await p.evaluate(PIXELS, [a, d, t, found.map((f) => ({ idx: f.idx, area: f.area }))]);
  await p.evaluate(UNWRAP);
  for (const f of found) {
    const r = px.find((x) => x.idx === f.idx) || {};
    f.est = { dx: f.dx, dy: f.dy };
    f.why = { ...f.why, ink: r.ink };
    f.noInk = r.pdy === undefined;
    if (r.pdx !== undefined) f.dx = r.pdx;
    if (r.pdy !== undefined) f.dy = r.pdy;
  }
  return found;
}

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
    await p.waitForTimeout(900); // the view has slid all the way in
    const found = await measure(p);
    const bad = found.filter((f) => isOff(f, f.why.dpr));
    report.results.push({ combo: tag, screen: name, checked: found.length, off: bad.length, noInk: found.filter((f) => f.noInk).length });
    for (const b of bad) report.offCentre.push({ combo: tag, screen: name, ...b });
    // close-ups of the number pills (before/after pictures), Dark only, at 100% and the smallest zoom
    if (c.theme === "dark" && ((c.w === 1360 && (c.zoom === 100 || c.zoom === 67)) || (c.w === 1080 && c.zoom === 100))) {
      const want = { deck: ["#nav-scenes", "div.tab"], "settings-appearance": ["#zoom-val"], "settings-updates": ["button.on"] }[name] || [];
      for (const w of want) {
        const f = found.find((x) => x.el === w || x.box.startsWith(w));
        if (!f) continue;
        const r = f.rect, pad = 8;
        const buf = await p.screenshot({ clip: { x: Math.max(0, r.x - pad), y: Math.max(0, r.y - pad), width: r.w + 2 * pad, height: r.h + 2 * pad } });
        const nm = `crop-${prefix}${c.w}-z${c.zoom}-${name}-${w.replace(/[^a-z]/gi, "")}`;
        writeFileSync(path.join(out, nm + ".png"), buf);
        if (process.env.UI_SHOTS_LOG === "1") { const b64 = buf.toString("base64"); console.log(`@@SHOT ${nm} 1/1 ${b64}`); }
        report.crops = [...(report.crops || []), { name: nm, dx: f.dx, dy: f.dy, ink: f.why.ink }];
      }
    }
    // pictures only at the standard size and zoom, to keep the set small
    if (c.zoom === 100 && c.w === 1360) {
      await p.evaluate((bad) => {
        for (const b of bad) { const o = document.createElement("div"); o.className = "__ctr"; Object.assign(o.style, { position: "fixed", left: b.rect.x - 2 + "px", top: b.rect.y - 2 + "px", width: b.rect.w + 4 + "px", height: b.rect.h + 4 + "px", outline: "2px solid #ff2d55", zIndex: 99999, pointerEvents: "none", borderRadius: "4px" }); document.body.append(o); }
      }, bad);
      await snap(p, `${prefix}${c.theme}-${name}`);
      await p.evaluate(() => document.querySelectorAll(".__ctr").forEach((o) => o.remove()));
    }
  }
  await ctx.close();
}
// the tray menu
for (const theme of ["dark", "oled"]) for (const zoom of [100]) {
  const { p, ctx } = await open({ theme, w: 300, h: 380, zoom, file: "tray.html" });
  const found = await measure(p);
  const bad = found.filter((f) => isOff(f, f.why.dpr));
  report.results.push({ combo: `${theme}-tray`, screen: "tray", checked: found.length, off: bad.length });
  for (const b of bad) report.offCentre.push({ combo: `${theme}-tray`, screen: "tray", ...b });
  await snap(p, `${prefix}${theme}-tray`);
  await ctx.close();
}

report.summary = summarise(report.offCentre);
const fontUsed = await (async () => { const { p, ctx } = await open({ theme: "dark", w: 800, h: 600 }); const f = await p.evaluate(() => ({ family: getComputedStyle(document.body).fontFamily, inter: document.fonts.check("12px Inter"), segoeVar: document.fonts.check('12px "Segoe UI Variable Text"'), segoe: document.fonts.check('12px "Segoe UI"'), trim: CSS.supports("text-box: trim-both cap alphabetic") })); await ctx.close(); return f; })();
report.font = fontUsed;
writeFileSync(path.join(out, `${prefix}centering-report.json`), JSON.stringify(report, null, 2));
console.log(`CENTERING SUMMARY ${prefix || "chromium-"}(fonts ${JSON.stringify(fontUsed)})`);
for (const l of report.summary) console.log("  " + l);
for (const c of report.crops || []) console.log(`  close-up ${c.name}: dx ${c.dx}px, dy ${c.dy}px ink ${JSON.stringify(c.ink)}`);
console.log(`pixel check found no drawn ink for ${report.results.reduce((a, r) => a + (r.noInk || 0), 0)} numbers (kept the font estimate for those)`);
console.log(`checked ${report.results.reduce((a, r) => a + r.checked, 0)} numbers in ${report.results.length} screen states; ${report.summary.length} element(s) off centre`);
await browser.close();
if (report.summary.length) process.exit(1);
