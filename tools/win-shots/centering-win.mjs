// Measures number centring inside the real LiteDock window on Windows (WebView2, Windows' own fonts), by
// attaching to the app's WebView2 through its debugging port. The app must be started with
// WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222 (see shots.ps1).
//   node tools/win-shots/centering-win.mjs <out-dir> <label>
// Goes through the editor, the keyboard view, the Settings pages and every zoom step, and writes
// centering-<label>.json plus a picture per screen with any off-centre number outlined.
import { chromium } from "playwright-core";
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { MEASURE, summarise } from "../ui-shots/centering-lib.mjs";

const out = path.resolve(process.argv[2] || "win-centering");
const label = process.argv[3] || "app";
const tol = 0.75;
mkdirSync(out, { recursive: true });

let browser;
for (let i = 0; i < 30 && !browser; i++) {
  try { browser = await chromium.connectOverCDP("http://127.0.0.1:9222"); } catch (e) { if (i === 29) throw e; await new Promise((r) => setTimeout(r, 1000)); }
}
const page = browser.contexts().flatMap((c) => c.pages()).find((p) => /index\.html|tauri\.localhost\/?$/.test(p.url())) || browser.contexts()[0].pages()[0];
console.log("attached to", page.url());
await page.addStyleTag({ content: "*,*::before,*::after{animation-duration:1ms!important;transition-duration:1ms!important}" });
const fonts = await page.evaluate(() => { const c = document.createElement("canvas").getContext("2d"); c.font = getComputedStyle(document.body).font; return { body: getComputedStyle(document.body).fontFamily, inter: document.fonts.check("12px Inter"), segoeVar: document.fonts.check('12px "Segoe UI Variable Text"') }; });
console.log("fonts", JSON.stringify(fonts));

const SCREENS = [
  ["deck", async () => { await page.click('#viewseg button[data-view="deck"]'); }],
  ["keyboard", async () => { await page.click('#viewseg button[data-view="keyboard"]'); }],
  ...["general", "appearance", "updates", "device", "lcd", "plugins", "backup", "logs", "about"].map((n) => [`settings-${n}`, async () => { await page.evaluate((n) => window.openSettings(n), n); }]),
];
const report = { label, fonts, results: [], offCentre: [] };
const setZoom = (z) => page.evaluate((z) => window.__TAURI__.core.invoke("set_zoom", { percent: z }), z);
for (const zoom of [100, 67, 75, 80, 90, 110, 125, 140, 150]) {
  await setZoom(zoom);
  await page.waitForTimeout(500);
  for (const [name, go] of SCREENS) {
    await go();
    await page.waitForTimeout(400);
    const found = await page.evaluate(MEASURE);
    const bad = found.filter((f) => Math.abs(f.dx) > tol || Math.abs(f.dy) > tol);
    report.results.push({ zoom, screen: name, checked: found.length, off: bad.length });
    for (const b of bad) report.offCentre.push({ combo: `${label}-z${zoom}`, screen: name, ...b });
    if (zoom === 100) {
      await page.evaluate((bad) => { for (const b of bad) { const o = document.createElement("div"); o.className = "__ctr"; Object.assign(o.style, { position: "fixed", left: b.rect.x - 2 + "px", top: b.rect.y - 2 + "px", width: b.rect.w + 4 + "px", height: b.rect.h + 4 + "px", outline: "2px solid #ff2d55", zIndex: 99999, pointerEvents: "none", borderRadius: "4px" }); document.body.append(o); } }, bad);
      const buf = await page.screenshot();
      writeFileSync(path.join(out, `${label}-${name}.png`), buf);
      if (process.env.UI_SHOTS_LOG === "1") { const b64 = buf.toString("base64"), n = Math.ceil(b64.length / 8000); for (let i = 0; i < n; i++) console.log(`@@SHOT winctr-${label}-${name} ${i + 1}/${n} ${b64.slice(i * 8000, (i + 1) * 8000)}`); }
      await page.evaluate(() => document.querySelectorAll(".__ctr").forEach((o) => o.remove()));
    }
  }
}
await setZoom(100);
await page.click('#viewseg button[data-view="deck"]');
report.summary = summarise(report.offCentre);
writeFileSync(path.join(out, `centering-${label}.json`), JSON.stringify(report, null, 2));
console.log(`CENTERING SUMMARY (${label}, real app)`);
for (const l of report.summary) console.log("  " + l);
console.log(`checked ${report.results.reduce((a, r) => a + r.checked, 0)} numbers; ${report.summary.length} element(s) off centre`);
await browser.close().catch(() => {});
