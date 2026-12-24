// A film of the editor and its animations, from the real UI in Chromium with the stand-in backend.
//   npm install --no-save playwright && node tools/ui-shots/film.mjs <frames-dir> [oled|dark|glass]
//   ffmpeg -framerate 60 -i <frames-dir>/%05d.jpg -c:v libx264 -crf 18 -pix_fmt yuv420p film.mp4
// The page's clock is stepped 1/60 s per picture, so the film is smooth however slow the machine is.
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { browser, open } from "./sample.mjs";

const out = path.resolve(process.argv[2] || "ui-film");
const theme = process.argv[3] || "oled";
const only = process.argv[4]; // some parts, comma-separated ("deck,bar"): run a few at once, then join them
mkdirSync(out, { recursive: true });
const DT = 1000 / 60;

const { p } = await open({ theme, scale: 1 });
const cdp = await p.context().newCDPSession(p);
await p.clock.install();
await p.clock.pauseAt(Date.now() + 1000);
await p.evaluate(() => {
  const c = document.createElement("div");
  c.setAttribute("popover", "manual");
  c.style.cssText = "position:fixed;inset:auto;left:0;top:0;margin:0;padding:0;border:0;background:none;overflow:visible;width:0;height:0;pointer-events:none";
  c.innerHTML = '<svg width="22" height="26" viewBox="0 0 22 26" style="position:absolute;left:-2px;top:-2px;filter:drop-shadow(0 1px 2px rgba(0,0,0,.6))"><path d="M2 2v18.5l4.6-4.4 3 7 3.4-1.5-3-6.8h6.4z" fill="#111" stroke="#fff" stroke-width="1.6" stroke-linejoin="round"/></svg>';
  document.body.append(c);
  c.showPopover();
  let layers = 0;
  // Moves every CSS and scripted animation on by one step (they don't follow the page's stepped clock).
  window.__step = (dt, x, y) => {
    for (const a of document.getAnimations()) {
      if (a.__t === undefined) { a.pause(); a.__t = 0; } else a.__t += dt;
      const end = a.effect.getComputedTiming().endTime;
      if (a.__t >= end) a.finish(); else a.currentTime = a.__t;
    }
    c.style.transform = `translate(${x}px, ${y}px)`;
    const n = document.querySelectorAll(".gm-layer, dialog[open]").length; // stay above new menus and dialogs
    if (n !== layers) { layers = n; c.hidePopover(); c.showPopover(); }
  };
});

let n = 0, x = 900, y = 470;
async function frame() {
  await p.clock.runFor(DT);
  await p.evaluate(([dt, x, y]) => window.__step(dt, x, y), [DT, x, y]);
  const { data } = await cdp.send("Page.captureScreenshot", { format: "jpeg", quality: 93, optimizeForSpeed: true, clip: { x: 0, y: 0, width: 1360, height: 860, scale: 1.5 } });
  writeFileSync(path.join(out, String(n++).padStart(5, "0") + ".jpg"), Buffer.from(data, "base64"));
}
const wait = async (ms) => { for (let i = 0; i < ms / DT; i++) await frame(); };
async function move(tx, ty, ms) {
  const x0 = x, y0 = y, d = Math.hypot(tx - x0, ty - y0);
  const steps = Math.max(8, Math.round((ms ?? 240 + d * 0.55) / DT));
  for (let i = 1; i <= steps; i++) {
    const t = i / steps, e = t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2;
    x = x0 + (tx - x0) * e; y = y0 + (ty - y0) * e;
    await p.mouse.move(x, y);
    await frame();
  }
}
const at = async (loc, fx = 0.5, fy = 0.5) => { const b = await (typeof loc === "string" ? p.locator(loc).first() : loc).boundingBox(); return [b.x + b.width * fx, b.y + b.height * fy]; };
const to = async (loc, fx, fy, ms) => move(...(await at(loc, fx, fy)), ms);
const press = async (button = "left") => { await p.mouse.down({ button }); await wait(70); await p.mouse.up({ button }); };
const click = async (loc, fx, fy) => { await to(loc, fx, fy); await wait(80); await press(); };
const right = async (loc, fx, fy) => { await to(loc, fx, fy); await wait(80); await press("right"); };
const row = (text) => p.locator(".gmenu:not(.closing) .gm-row", { has: p.locator(`.gm-label:text-is("${text}")`) }).first();
const esc = async () => { await p.keyboard.press("Escape"); await wait(380); };

const parts = {
  async themes() { // start in Dark: node film.mjs <frames-dir> dark themes
    await wait(900);
    await click("#btn-more"); await wait(500); await to(row("Theme"), 0.3); await wait(500);
    const [tx] = await at(row("OLED"), 0.6); await move(tx, y, 260);
    await to(row("OLED")); await press(); await wait(1100);
    await to(row("Liquid Glass")); await press(); await wait(1300);
    await p.keyboard.press("Escape"); await wait(250); await esc(); await wait(500);
    await click('#viewseg button[data-view="settings"]'); await wait(700);
    await click('.set-tabs [data-pane="appearance"]'); await wait(900);
    for (const m of ["dark", "oled", "glass"]) { await click(`#theme-modes [data-mode="${m}"]`); await wait(900); }
    await click('#viewseg button[data-view="deck"]'); await wait(900);
  },
  async deck() {
    await wait(700);
    await to("#scene-list li >> nth=0"); await to("#scene-list li >> nth=2"); await to("#scene-list li >> nth=1");
    await press(); await wait(800);
    await click("#scene-list li >> nth=0"); await wait(700);
    await click("#page-tabs .tab >> nth=1"); await wait(800);
    await click("#page-tabs .tab >> nth=0"); await wait(800);
  },
  async keyMenu() {
    await right("#keys .key >> nth=1", 0.6, 0.6); await wait(600);
    await to(row("Change action")); await wait(700);
    await to(row("Copy to")); await wait(600);
    await to(row("Clear key")); await wait(100); await press(); await wait(900);
    await click("#toast button"); await wait(900);
  },
  async knobMenu() {
    await right("#knobs .knob >> nth=1", 0.6, 0.5); await wait(500);
    await to(row("Preset")); await wait(800);
    await p.keyboard.press("Escape"); await wait(250); await esc();
    await right("#lib-groups .lib-item >> nth=3", 0.4); await wait(400); await to(row("Put on")); await wait(700);
    await p.keyboard.press("Escape"); await wait(250); await esc();
  },
  async bar() {
    await click("#db-scene"); await wait(500); await to(row("Editing")); await wait(200); await to(row("Gaming")); await wait(300); await esc();
    await click("#db-level"); await wait(500);
    const s = p.locator(".gm-row.range input"), [ax, ay] = await at(s, 0.78);
    await move(ax, ay); await p.mouse.down(); await wait(200); await move(ax - 90, ay, 500); await move(ax + 20, ay, 500); await p.mouse.up(); await wait(400); await esc();
  },
  async more() {
    await click("#btn-more"); await wait(550);
    await to(row("Theme")); await wait(550);
    await to(row("Effects"), 0.3); await wait(700);
    await to(row("Accent colour"), 0.3); await wait(600);
    const [cx, cy] = await at(row("Violet"), 0.6); await move((await at(row("Accent colour"), 0.02))[0], y, 200); await move(cx, cy); await wait(120); await press(); await wait(500);
    await to(row("Cyan")); await press(); await wait(600);
    await p.keyboard.press("Escape"); await wait(250); await esc();
    await p.evaluate(() => { window.LiteDockTheme.setMono(true); }); await wait(500);
  },
  async dropDown() {
    await click("#keys .key >> nth=1"); await wait(300);
    await click("#inspector .insp-action select"); await wait(700);
    await to(row("Open website")); await wait(150); await to(row("Next scene")); await wait(300); await esc();
  },
  async keyboard() {
    await click('#viewseg button[data-view="keyboard"]'); await wait(1300);
    await click(".fx >> nth=4"); await wait(900);
    await click(".kb-tabs button >> nth=1"); await wait(500); await click(".kb-tabs button >> nth=2"); await wait(500); await click(".kb-tabs button >> nth=0"); await wait(600);
    await right(".kb-key >> nth=16"); await wait(450); await to(row("Effect")); await wait(650); await to(row("Colour")); await wait(700);
    await p.keyboard.press("Escape"); await wait(250); await esc();
  },
  async settings() {
    await click('#viewseg button[data-view="settings"]'); await wait(1000);
    await click('.set-tabs [data-pane="appearance"]'); await wait(900);
    await click('.set-tabs [data-pane="device"]'); await wait(700);
    await click('.set-tabs [data-pane="general"]'); await wait(700);
    const sw = p.locator("#set-startmin"); await to(sw); await p.mouse.down(); await wait(350); await p.mouse.up(); await wait(600); await press(); await wait(600);
    await right("#set-main", 0.3, 0.75); await wait(500); await to(row("About")); await wait(400); await esc();
  },
  async dialogs() {
    await click('#viewseg button[data-view="deck"]'); await wait(800);
    await click("#btn-plugins"); await wait(1100); await click('dialog[open] button:text-is("Done")'); await wait(600);
    await right("#page-tabs .tab >> nth=1"); await wait(450); await to(row("Delete page")); await wait(100); await press(); await wait(900);
    await click("#confirm-no"); await wait(600);
    await click("#btn-more"); await wait(450); await to(row("What's new")); await wait(100); await press(); await wait(1300);
    await click('dialog[open] button:text-is("Got it")'); await wait(1300);
  },
};
for (const [name, part] of Object.entries(parts)) if (only ? only.split(",").includes(name) : name !== "themes") { await part(); console.log(name, n); }
await browser.close();
