// Stress test of LiteDock's UI in Chromium (the engine behind WebView2), with the same stand-in backend as
// shots.mjs. Hammers views, Settings, themes, materials, sliders, keys, pages and window sizes, and reports
// slow frames, long tasks, page errors, leftover animation state, DOM growth and idle cost afterwards.
//   node tools/ui-shots/stress.mjs <out-dir>
// Exits non-zero when a check fails. Nothing here ships with the app.
import { chromium } from "playwright";
import { readFileSync, mkdirSync, writeFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.resolve(here, "../../ui");
const out = path.resolve(process.argv[2] || "ui-stress");
mkdirSync(out, { recursive: true });
const data = JSON.parse(readFileSync(path.join(here, "data.json"), "utf8"));
const mock = readFileSync(path.join(here, "mock.js"), "utf8");
setTimeout(() => { console.error("stress: timed out"); process.exit(1); }, 14 * 60 * 1000).unref();

const browser = await chromium.launch({ args: ["--force-color-profile=srgb", "--enable-gpu-rasterization", "--enable-precise-memory-info", "--js-flags=--expose-gc"] });
const report = { runs: {}, failures: [] };
const fail = (theme, what) => { report.failures.push(`${theme}: ${what}`); console.log(`FAIL ${theme}: ${what}`); };

// Records frame gaps and long tasks inside the page.
const PROBE = `
  window.__frames = []; window.__long = [];
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) window.__long.push(Math.round(e.duration)); }).observe({ type: "longtask", buffered: true }); } catch {}
  (function loop(t0) { requestAnimationFrame((t) => { if (t0) window.__frames.push(t - t0); loop(t); }); })();
`;

async function open(theme, glass) {
  const ctx = await browser.newContext({ viewport: { width: 1360, height: 860 }, deviceScaleFactor: 1 });
  const p = await ctx.newPage();
  p.setDefaultTimeout(20000);
  const errors = [];
  p.on("pageerror", (e) => errors.push(e.message));
  const d = structuredClone(data);
  d.cfg.settings.theme = theme;
  d.cfg.settings.glass = glass;
  // many scenes, pages and keys, so lists and the deck are heavy
  const base = d.cfg.scenes[0];
  for (let i = 0; i < 40; i++) d.cfg.scenes.push({ ...structuredClone(base), id: `stress-${i}`, name: `Stress scene ${i + 1}` });
  await p.addInitScript(`
    window.__LD_DATA = ${JSON.stringify(d)};
    window.__LD_THEME = ${JSON.stringify({ mode: theme, accent: "#7389a9", glass, transparency: true })};
    ${mock}`);
  await p.goto(pathToFileURL(path.join(ui, "index.html")).href);
  await p.waitForTimeout(1500);
  await p.evaluate(PROBE);
  return { p, ctx, errors };
}

const sample = (p) => p.evaluate(() => {
  const f = window.__frames.splice(0), l = window.__long.splice(0);
  f.sort((a, b) => a - b);
  const pct = (q) => (f.length ? Math.round(f[Math.min(f.length - 1, Math.floor(f.length * q))]) : 0);
  return { frames: f.length, p50: pct(0.5), p95: pct(0.95), worst: Math.round(f[f.length - 1] || 0), over50: f.filter((x) => x > 50).length, longTasks: l.length, longestTask: Math.max(0, ...l) };
});
const health = (p) => p.evaluate(() => {
  const views = ["#deck-view", "#kb-view", "#settings-view"].map((s) => document.querySelector(s));
  const shown = views.filter((v) => !v.classList.contains("hidden"));
  // a view left half-faded (held exit frame) or with a running script animation
  const stuck = shown.filter((v) => v.getAnimations().length || (getComputedStyle(v).opacity !== "1"));
  return {
    viewsShown: shown.map((v) => v.id),
    stuck: stuck.map((v) => v.id),
    nodes: document.getElementsByTagName("*").length,
    heap: performance.memory ? Math.round(performance.memory.usedJSHeapSize / 1048576 * 10) / 10 : null,
    openDialogs: document.querySelectorAll("dialog[open]").length,
    errs: window.__errs.slice(),
  };
});
const gc = (p) => p.evaluate(() => { try { window.gc?.(); } catch {} });

for (const [theme, glass] of [["dark", "liquid"], ["oled", "liquid"], ["dark", "frosted"], ["oled", "solid"], ["glass", "liquid"]]) {
  const name = `${theme}-${glass}`;
  if (process.argv[3] && process.argv[3] !== name) continue; // node stress.mjs <out-dir> oled-liquid
  const { p, ctx, errors } = await open(theme, glass);
  const r = (report.runs[name] = { phases: {} });
  await gc(p);
  const start = await health(p);
  r.start = start;
  const phase = async (label, fn) => {
    await sample(p); // reset
    const t = Date.now();
    try { await fn(); } catch (e) { fail(name, `${label}: ${String(e.message || e).split("\n")[0]}`); }
    await p.waitForTimeout(900); // longer than a view switch
    const s = await sample(p);
    s.ms = Date.now() - t;
    r.phases[label] = s;
    const h = await health(p);
    if (h.stuck.length) fail(name, `${label}: view left mid-animation: ${h.stuck.join(", ")}`);
    if (s.longestTask > 400) fail(name, `${label}: a ${s.longestTask} ms long task`);
  };

  // 1. views: rapid switching between the deck, the keyboard and Settings, including mid-animation clicks
  await phase("views", async () => {
    const order = ["deck", "keyboard", "settings", "keyboard", "deck", "settings", "deck"];
    for (let i = 0; i < 120; i++) {
      const v = order[i % order.length];
      if (v === "settings") await p.evaluate(() => window.openSettings());
      else await p.click(`#viewseg button[data-view="${v}"]`);
      await p.waitForTimeout(i % 5 === 0 ? 260 : 25); // most clicks land mid-transition
    }
    await p.click('#viewseg button[data-view="deck"]');
    await p.waitForTimeout(700);
    const h = await health(p);
    if (h.viewsShown.length !== 1 || h.viewsShown[0] !== "deck-view") fail(name, `views: after switching, shown = ${h.viewsShown.join(",") || "none"}`);
  });

  // 2. Settings: every page, fast; search typing; Esc back and forth
  await phase("settings", async () => {
    await p.evaluate(() => window.openSettings("general"));
    const panes = await p.$$eval(".set-tabs [data-pane]", (b) => b.map((x) => x.dataset.pane));
    for (let i = 0; i < 160; i++) { await p.click(`.set-tabs [data-pane="${panes[i % panes.length]}"]`); await p.waitForTimeout(15); }
    for (const q of ["g", "gl", "gla", "glas", "glass", "", "theme", "brightness", "zzzz", "update", "plugins", ""]) { await p.fill("#set-search", q); await p.waitForTimeout(40); }
    for (let i = 0; i < 30; i++) { await p.keyboard.press("Escape"); await p.waitForTimeout(30); await p.evaluate(() => window.openSettings("appearance")); await p.waitForTimeout(30); }
    const h = await health(p);
    if (!h.viewsShown.includes("settings-view")) fail(name, "settings: Settings page not shown after open");
    const tab = await p.$eval(".set-tabs .on", (b) => b.dataset.pane);
    if (tab !== "appearance") fail(name, `settings: selected page is ${tab}, expected appearance`);
    const pill = await p.$eval(".set-tabs .m-ind", (m) => { const on = document.querySelector(".set-tabs .on"); const mt = new DOMMatrixReadOnly(getComputedStyle(m).transform); return Math.abs(mt.f - on.offsetTop) < 2; });
    if (!pill) fail(name, "settings: the sliding pill isn't under the selected page");
  });

  // 3. themes and materials: flip many times from Settings
  await phase("themes", async () => {
    await p.evaluate(() => window.openSettings("appearance"));
    await p.waitForTimeout(500);
    for (let i = 0; i < 40; i++) {
      await p.click(`#theme-modes [data-mode="${i % 2 ? theme : theme === "dark" ? "oled" : "dark"}"]`);
      await p.waitForTimeout(20);
    }
    for (let i = 0; i < 45; i++) { await p.click(`#set-glass [data-glass="${["liquid", "frosted", "solid"][i % 3]}"]`); await p.waitForTimeout(20); }
    await p.click(`#set-glass [data-glass="${glass}"]`);
    await p.click(`#theme-modes [data-mode="${theme}"]`);
    await p.waitForTimeout(400);
    const now = await p.evaluate(() => [document.documentElement.dataset.theme, document.documentElement.dataset.glassChoice || document.documentElement.getAttribute("data-glass-choice")]);
    if (now[0] !== theme) fail(name, `themes: ended on ${now[0]}`);
  });

  // 4. sliders: drag Glass strength and LCD brightness hard
  await phase("sliders", async () => {
    await p.evaluate(() => window.openSettings("appearance"));
    await p.waitForTimeout(300);
    await p.evaluate(() => { const r = document.querySelector("#set-strength-row"); r.scrollIntoView({ block: "center" }); });
    const b = await p.locator("#set-strength").boundingBox();
    if (b) {
      await p.mouse.move(b.x + 4, b.y + b.height / 2); await p.mouse.down();
      for (let i = 0; i < 400; i++) await p.mouse.move(b.x + 4 + ((i * 7) % Math.max(1, b.width - 8)), b.y + b.height / 2);
      await p.mouse.up();
    }
    await p.evaluate(() => window.openSettings("lcd"));
    await p.waitForTimeout(300);
    const c = await p.locator("#set-brightness").boundingBox();
    if (c) {
      await p.mouse.move(c.x + 4, c.y + c.height / 2); await p.mouse.down();
      for (let i = 0; i < 300; i++) await p.mouse.move(c.x + 4 + ((i * 11) % Math.max(1, c.width - 8)), c.y + c.height / 2);
      await p.mouse.up();
    }
  });

  // 5. editor: keys, page tabs, scenes, library tabs
  await phase("editor", async () => {
    await p.click('#viewseg button[data-view="deck"]');
    await p.waitForTimeout(500);
    // locators, not handles: the deck, tabs and scene list are redrawn as they change
    const nKeys = await p.locator(".key").count();
    for (let i = 0; i < 150 && nKeys; i++) { await p.locator(".key").nth(i % nKeys).click(); await p.waitForTimeout(10); }
    const nTabs = await p.locator("#page-tabs .tab").count();
    for (let i = 0; i < 60 && nTabs; i++) { await p.locator("#page-tabs .tab").nth(i % nTabs).click(); await p.waitForTimeout(15); }
    const nScenes = Math.min(12, await p.locator("#scene-list li").count());
    for (let i = 0; i < 60 && nScenes; i++) { await p.locator("#scene-list li").nth(i % nScenes).click(); await p.waitForTimeout(20); }
    for (let i = 0; i < 40; i++) { await p.click(`#lib-tabs button >> nth=${i % 2}`); await p.waitForTimeout(15); }
    for (const q of ["a", "ap", "app", "", "spot", "volume", ""]) { await p.fill("#lib-search", q); await p.waitForTimeout(120); }
  });

  // 5a. menus: opened, crossed and closed faster than they can grow; right-click, button and drop-down menus
  await phase("menus", async () => {
    for (let i = 0; i < 40; i++) {
      const [sel, button] = [["#keys .key >> nth=2", "right"], ["#scene-list li >> nth=1", "right"], ["#btn-more", "left"], ["#db-scene", "left"], ["#page-tabs .tab >> nth=0", "right"]][i % 5];
      await p.click(sel, { button, force: true });
      await p.waitForTimeout(i % 4 === 0 ? 260 : 20);
      if (i % 4 === 0) { const s = p.locator('.gmenu:not(.closing) .gm-row[aria-haspopup]').first(); if (await s.count()) { await s.hover(); await p.waitForTimeout(200); } }
      if (i % 3) await p.keyboard.press("Escape"); else await p.mouse.click(640, 440);
    }
    await p.click("#btn-more"); await p.keyboard.press("ArrowDown"); await p.keyboard.press("ArrowRight"); await p.waitForTimeout(100);
    await p.keyboard.press("Escape"); await p.keyboard.press("Escape");
    await p.waitForTimeout(900);
    const left = await p.evaluate(() => document.querySelectorAll(".gm-layer, .gmenu").length);
    if (left) fail(name, `menus: ${left} menu part(s) left on the page after closing`);
  });

  // 5b. zoom: shortcuts, Ctrl + wheel and the Settings buttons, past both ends
  await phase("zoom", async () => {
    await p.mouse.move(700, 400);
    for (let i = 0; i < 12; i++) { await p.keyboard.press("Control+Equal"); await p.waitForTimeout(30); }
    let z = await p.evaluate(() => document.querySelector("#zoom-val").textContent);
    if (z !== "150%") fail(name, `zoom: Ctrl + stopped at ${z}, expected 150%`);
    for (let i = 0; i < 30; i++) { await p.keyboard.down("Control"); await p.mouse.wheel(0, 120); await p.keyboard.up("Control"); await p.waitForTimeout(100); }
    z = await p.evaluate(() => document.querySelector("#zoom-val").textContent);
    if (z !== "67%") fail(name, `zoom: Ctrl + wheel stopped at ${z}, expected 67%`);
    await p.keyboard.press("Control+Digit0");
    await p.evaluate(() => window.openSettings("appearance"));
    await p.waitForTimeout(300);
    for (let i = 0; i < 10; i++) { await p.click("#zoom-in", { force: i > 6 }).catch(() => {}); await p.waitForTimeout(20); }
    await p.click("#zoom-val");
    await p.waitForTimeout(300);
    z = await p.evaluate(() => [document.querySelector("#zoom-val").textContent, window.__saved?.settings?.zoom ?? null]);
    if (z[0] !== "100%") fail(name, `zoom: reset shows ${z[0]}`);
    if (await p.evaluate(() => document.documentElement.classList.contains("view-moving"))) fail(name, "views: view-moving left on");
  });

  // 6. window sizes: from the minimum size to wide, many times, on every view
  await phase("resize", async () => {
    const sizes = [[1080, 680], [1360, 860], [1920, 1040], [1180, 720], [1600, 900]];
    for (const v of ["deck", "keyboard", "settings"]) {
      if (v === "settings") await p.evaluate(() => window.openSettings("device")); else await p.click(`#viewseg button[data-view="${v}"]`);
      for (let i = 0; i < 15; i++) { const [w, h] = sizes[i % sizes.length]; await p.setViewportSize({ width: w, height: h }); await p.waitForTimeout(40); }
    }
    await p.setViewportSize({ width: 1360, height: 860 });
    await p.click('#viewseg button[data-view="deck"]');
  });

  // 7. repeat a full round twice more to look for growth (leaks)
  await gc(p);
  const mid = await health(p);
  for (let round = 0; round < 2; round++) {
    for (let i = 0; i < 40; i++) {
      await p.evaluate((i) => window.openSettings(["general", "appearance", "device", "plugins", "logs"][i % 5]), i);
      await p.waitForTimeout(20);
      await p.click(`#viewseg button[data-view="${i % 2 ? "deck" : "keyboard"}"]`);
      await p.waitForTimeout(20);
    }
  }
  await p.click('#viewseg button[data-view="deck"]');
  await p.waitForTimeout(800);
  await gc(p);
  const end = await health(p);
  r.mid = mid; r.end = end;
  if (end.nodes - mid.nodes > 150) fail(name, `leak: DOM grew by ${end.nodes - mid.nodes} nodes over repeat rounds`);
  if (end.heap != null && mid.heap != null && end.heap - mid.heap > 8) fail(name, `leak: JS heap grew by ${(end.heap - mid.heap).toFixed(1)} MB over repeat rounds`);
  if (end.openDialogs) fail(name, `${end.openDialogs} dialog(s) left open`);

  // 8. idle afterwards: animation frames requested by scripts in 3 s of doing nothing
  await p.mouse.move(5, 845);
  await p.waitForTimeout(800);
  const idle = await p.evaluate(() => new Promise((res) => {
    let n = 0; const orig = window.requestAnimationFrame;
    // count only frames the app asks for, not our own probe loop
    window.__frames = []; const before = window.__frames.length;
    const t0 = performance.now();
    window.requestAnimationFrame = (f) => { if (!String(f).includes("loop(t)")) n++; return orig(f); };
    setTimeout(() => { window.requestAnimationFrame = orig; res({ appFrames: n, ms: Math.round(performance.now() - t0), before }); }, 3000);
  }));
  r.idle = idle;
  if (idle.appFrames > 5) fail(name, `idle: ${idle.appFrames} animation frames requested in 3 s while idle`);
  r.pageErrors = errors.concat(end.errs);
  if (r.pageErrors.length) fail(name, `page errors: ${r.pageErrors.slice(0, 3).join(" | ")}`);
  await p.screenshot({ path: path.join(out, `${name}-after.png`) });
  await ctx.close();
}

writeFileSync(path.join(out, "stress-report.json"), JSON.stringify(report, null, 2));
console.log(JSON.stringify(report, null, 2));
await browser.close();
if (report.failures.length) { console.error(`stress: ${report.failures.length} failure(s)`); process.exit(1); }
