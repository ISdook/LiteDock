// Renders LiteDock's UI in Chromium (the engine behind WebView2) with a stand-in backend, and saves
// screenshots of the main views in each theme and material, plus a report of what the page did.
//   npm install --no-save playwright && npx playwright install chromium
//   node tools/ui-shots/shots.mjs <out-dir>
// Used by the ui-shots job in .github/workflows/build.yml (run the workflow by hand). Nothing here ships with the app.
import { chromium } from "playwright";
import { readFileSync, mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.resolve(here, "../../ui");
const out = path.resolve(process.argv[2] || "ui-shots");
mkdirSync(out, { recursive: true });
const data = JSON.parse(readFileSync(path.join(here, "data.json"), "utf8"));
const mock = readFileSync(path.join(here, "mock.js"), "utf8");
const report = { shots: [], checks: {} };

// Never let a stuck step hold the job: give up after 6 minutes.
setTimeout(() => { console.error("ui-shots: timed out"); process.exit(1); }, 6 * 60 * 1000).unref();
const browser = await chromium.launch({ args: ["--force-color-profile=srgb", "--enable-gpu-rasterization"] });

// zoom: the editor's zoom in percent. WebView2's zoom lays the page out in a smaller (or larger) CSS
// viewport drawn at a higher (or lower) pixel ratio, which is exactly a viewport of w/zoom at that ratio.
async function open({ theme = "dark", glass = "liquid", file = "index.html", w = 1360, h = 860, keepMotion = true, zoom = 100 } = {}) {
  const z = zoom / 100;
  const ctx = await browser.newContext({ viewport: { width: Math.round(w / z), height: Math.round(h / z) }, deviceScaleFactor: z });
  const p = await ctx.newPage();
  p.setDefaultTimeout(15000);
  p.on("pageerror", (e) => console.log("page error:", e.message));
  const d = structuredClone(data);
  d.cfg.settings.theme = theme;
  d.cfg.settings.glass = glass;
  if (zoom !== 100) d.cfg.settings.zoom = zoom;
  await p.addInitScript(`
    window.__LD_DATA = ${JSON.stringify(d)};
    window.__LD_THEME = ${JSON.stringify({ mode: theme, accent: "#7389a9", glass, transparency: true })};
    window.__raf = 0;
    const _raf = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (f) => { window.__raf++; return _raf(f); };
    ${mock}`);
  await p.goto(pathToFileURL(path.join(ui, file)).href);
  await p.waitForTimeout(1400);
  if (!keepMotion) await p.addStyleTag({ content: "*,*::before,*::after{animation-duration:1ms!important;transition-duration:1ms!important}" });
  return { p, ctx };
}
async function shot(p, name, opts = {}) {
  const file = path.join(out, name + ".png");
  const buf = await p.screenshot({ path: file, ...opts });
  report.shots.push(name);
  // UI_SHOTS_LOG=1: also print the picture into the job log (base64 in lines), for readers who can reach
  // the log but not the artifact storage.
  if (process.env.UI_SHOTS_LOG === "1") {
    const b64 = buf.toString("base64");
    const n = Math.ceil(b64.length / 8000);
    for (let i = 0; i < n; i++) console.log(`@@SHOT ${name} ${i + 1}/${n} ${b64.slice(i * 8000, (i + 1) * 8000)}`);
  }
}
const errs = async (p) => p.evaluate(() => window.__errs);

for (const theme of ["dark", "oled", "glass"]) {
  // Main view: scenes, page tabs with the sliding pill, deck, key settings, action list.
  let { p, ctx } = await open({ theme });
  report.checks[theme] = {
    refract: await p.evaluate(() => document.documentElement.getAttribute("data-refract")),
    filters: await p.evaluate(() => window.LiteDockGlass?.inUse()),
    sidebarBackdrop: await p.evaluate(() => getComputedStyle(document.querySelector(".sidebar")).backdropFilter),
  };
  // Idle cost: animation frames requested while nothing happens (the knob hint pulse is CSS, not counted).
  await p.mouse.move(5, 845);
  await p.waitForTimeout(600);
  const before = await p.evaluate(() => window.__raf);
  await p.waitForTimeout(3000);
  report.checks[theme].idleFramesIn3s = (await p.evaluate(() => window.__raf)) - before;
  await p.click(".key >> nth=1");
  await p.waitForTimeout(400);
  await p.click("#page-tabs .tab >> nth=1");
  await p.waitForTimeout(500);
  await p.hover("#lib-tabs button >> nth=1");
  await p.mouse.move(1270, 95);
  await p.waitForTimeout(200);
  await shot(p, `${theme}-liquid-main`);
  // update banner + toast over the content
  await p.evaluate(() => {
    const b = document.querySelector("#update-banner");
    b.classList.remove("hidden");
    document.querySelector("#update-text").textContent = "LiteDock 0.5.6 is ready to install.";
    window.toast("Saved: key 2 now opens Spotify.");
  });
  await p.waitForTimeout(500);
  await shot(p, `${theme}-liquid-banner-toast`);
  // close-up of the toast and the scenes card edge (refraction along the rim)
  const tb = await p.locator("#toast").boundingBox();
  if (tb) await shot(p, `${theme}-liquid-toast-closeup`, { clip: { x: tb.x - 30, y: tb.y - 30, width: Math.min(tb.width + 60, 700), height: tb.height + 60 } });
  // confirm dialog
  // (askConfirm's promise only settles when the dialog closes, so it isn't returned to the test)
  await p.evaluate(() => { window.askConfirm?.({ title: "Delete page 2?", body: "Its keys and knob setup are removed. This can't be undone.", ok: "Delete page", danger: true }); });
  await p.waitForTimeout(600);
  await shot(p, `${theme}-liquid-dialog`);
  report.checks[theme].dialogBackdrop = await p.evaluate(() => getComputedStyle(document.querySelector("dialog.confirm[open]") || document.querySelector("dialog[open]")).backdropFilter);
  await p.keyboard.press("Escape");
  await p.waitForTimeout(400);
  // Settings > Appearance, with the material control, switch and slider
  await p.evaluate(() => window.openSettings("appearance"));
  await p.waitForTimeout(700);
  await shot(p, `${theme}-liquid-settings`);
  await p.evaluate(() => { document.querySelector(".set-main").scrollTop = 420; });
  await p.waitForTimeout(300);
  const thumb = await p.locator(".theme-preview .demo-range").boundingBox();
  if (thumb) { await p.mouse.move(thumb.x + thumb.width * 0.6, thumb.y + thumb.height / 2); await p.mouse.down(); await p.mouse.move(thumb.x + thumb.width * 0.7, thumb.y + thumb.height / 2); }
  await p.waitForTimeout(300);
  await shot(p, `${theme}-liquid-settings-controls`);
  if (thumb) await p.mouse.up();
  // Glass strength slider: turned up, then the main view at that strength, then turned down
  const setStrength = (v) => p.evaluate((v) => { const r = document.querySelector("#set-strength"); r.value = v; r.dispatchEvent(new Event("input", { bubbles: true })); }, v);
  await p.evaluate(() => { const r = document.querySelector("#set-strength-row"); document.querySelector(".set-main").scrollTop += r.getBoundingClientRect().top - 330; });
  await setStrength(100);
  await p.waitForTimeout(400);
  await shot(p, `${theme}-liquid-strength-100-settings`);
  report.checks[theme].strength100 = await p.evaluate(() => ({ k: getComputedStyle(document.documentElement).getPropertyValue("--glass-k"), saved: window.__saved?.settings?.glassStrength ?? null, lens: document.querySelector("feDisplacementMap")?.getAttribute("scale") }));
  await p.keyboard.press("Escape");
  await p.waitForTimeout(400);
  await shot(p, `${theme}-liquid-strength-100-main`);
  await p.evaluate(() => window.openSettings("appearance"));
  await p.waitForTimeout(500);
  await setStrength(10);
  await p.keyboard.press("Escape");
  await p.waitForTimeout(400);
  await shot(p, `${theme}-liquid-strength-10-main`);
  await p.evaluate(() => window.openSettings("appearance"));
  await p.waitForTimeout(500);
  await setStrength(50);
  await p.keyboard.press("Escape");
  await p.waitForTimeout(400);
  // Keyboard view: section bar with the sliding pill, effect tiles, sliders
  await p.click('.viewseg button[data-view="keyboard"]');
  await p.waitForTimeout(900);
  await shot(p, `${theme}-liquid-keyboard`);
  // Settings pages in the grouped layout (side list under uppercase headings, one card per section,
  // status boxes, "Good to know"), at the top of each page.
  await p.evaluate(() => {
    const pl = (uuid, name, author, kind, n) => ({ uuid, name, category: name, version: "1.0", author, iconUrl: null, kind, source: "litedock", needsNode: kind === "node", actions: [] });
    window.__LD_PLUGINS = { plugins: [pl("com.ex.obs", "OBS Studio", "Elgato", "node"), pl("com.ex.spotify", "Spotify", "Mirabox", "html"), pl("com.ex.hotkeys", "Photoshop keys", "Mirabox", "hotkeys")], hasNode: true, streamdockPlugins: true };
  });
  await p.mouse.move(700, 845); // no hover left on the navigation
  for (const name of ["general", "appearance", "device", "lcd", "plugins", "updates", "backup", "logs", "about"]) {
    await p.evaluate((n) => window.openSettings(n), name);
    await p.waitForTimeout(700);
    await shot(p, `${theme}-settings-${name}`);
  }
  // keyboard unplugged: the status box and pill change
  await p.evaluate(() => window.__setDevice?.(null));
  await p.evaluate(() => window.openSettings("device"));
  await p.waitForTimeout(500);
  await shot(p, `${theme}-settings-device-off`);
  await p.evaluate(() => window.__setDevice?.("K1 Pro"));
  // search across pages
  await p.fill("#set-search", "plugins");
  await p.waitForTimeout(500);
  await shot(p, `${theme}-settings-search`);
  await p.fill("#set-search", "");
  await p.keyboard.press("Escape");
  await p.waitForTimeout(400);
  // the smallest window LiteDock allows (1080 x 680): slim navigation, Settings still side by side
  await p.setViewportSize({ width: 1080, height: 680 });
  await p.evaluate(() => window.openSettings("device"));
  await p.waitForTimeout(700);
  await shot(p, `${theme}-settings-narrow`);
  await p.keyboard.press("Escape");
  await p.setViewportSize({ width: 1360, height: 860 });
  report.checks[theme].errors = await errs(p);
  await ctx.close();

  // Zoom: the editor and Settings at 80% and 125% (same 1360 x 860 window)
  for (const zoom of [80, 125]) {
    ({ p, ctx } = await open({ theme, zoom }));
    await shot(p, `${theme}-zoom-${zoom}-main`);
    await p.evaluate(() => window.openSettings("appearance"));
    await p.waitForTimeout(700);
    await shot(p, `${theme}-zoom-${zoom}-settings`);
    report.checks[`${theme}-zoom-${zoom}`] = { errors: await errs(p), overflowX: await p.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1) };
    await ctx.close();
  }

  // Frosted and Solid, for comparison
  for (const glass of ["frosted", "solid"]) {
    ({ p, ctx } = await open({ theme, glass }));
    await shot(p, `${theme}-${glass}-main`);
    report.checks[`${theme}-${glass}`] = { errors: await errs(p), refract: await p.evaluate(() => document.documentElement.getAttribute("data-refract")), filters: await p.evaluate(() => window.LiteDockGlass?.filters()) };
    await ctx.close();
  }

  // Tray menu
  ({ p, ctx } = await open({ theme, file: "tray.html", w: 300, h: 360 }));
  await p.hover(".item >> nth=1");
  await p.waitForTimeout(300);
  await shot(p, `${theme}-liquid-tray`);
  await ctx.close();
}

writeFileSync(path.join(out, "report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
