// Pictures of every menu, page and dialog in the app, from the real UI in Chromium with the stand-in backend.
//   npm install --no-save playwright && node tools/ui-shots/menus.mjs <out-dir> [oled|dark|glass]
import { mkdirSync } from "node:fs";
import path from "node:path";
import { browser, open } from "./sample.mjs";

const out = path.resolve(process.argv[2] || "ui-menus");
const theme = process.argv[3] || "oled";
mkdirSync(out, { recursive: true });

const { p, ctx } = await open({ theme });
let n = 0;
const shot = async (name, wait = 700) => { await p.waitForTimeout(wait); await p.screenshot({ path: path.join(out, `${String(++n).padStart(2, "0")}-${name}.png`) }); };
const esc = async (times = 1) => { for (let i = 0; i < times; i++) await p.keyboard.press("Escape"); await p.waitForTimeout(450); };
const row = (text) => p.locator(".gmenu:not(.closing) .gm-row", { has: p.locator(`.gm-label:text-is("${text}")`) }).first();
const right = async (sel, at) => { await p.click(sel, { button: "right", ...(at ? { position: at } : {}) }); await p.waitForTimeout(500); };
// A menu with each of its sub-menus open in turn.
const subs = async (name, list) => { for (const s of list) { await row(s).hover(); await shot(`${name}-${s.toLowerCase().replace(/[^a-z]+/g, "-")}`, 800); } };

await shot("editor");
await right("#keys .key >> nth=1");
await subs("key-menu", ["Change action", "Image fit", "Title position", "Copy to", "Swap with"]);
await esc(2);
await right("#knobs .knob >> nth=1");
await subs("knob-menu", ["Test", "Preset"]);
await esc(2);
await right("#scene-list li >> nth=1"); await row("Rename").hover(); await shot("scene-menu"); await esc();
await right("#page-tabs .tab >> nth=1"); await row("Duplicate page").hover(); await shot("page-menu"); await esc();
await right("#lib-groups .lib-item >> nth=2"); await subs("action-menu", ["Put on"]); await esc(2);
await right("#lib-groups .lib-head >> nth=0"); await row("Close all groups").hover(); await shot("group-menu"); await esc();
await p.click("#btn-more"); await p.waitForTimeout(500);
await subs("more-menu", ["View", "Scene", "Page", "Theme", "Effects", "Accent colour", "Zoom"]);
await esc(2);
await p.click("#db-scene"); await row("Gaming").hover(); await shot("scene-button"); await esc();
await p.click("#db-level"); await row("75%").hover(); await shot("brightness-button"); await esc();
await p.click("#keys .key >> nth=1"); await p.click("#inspector .insp-action select"); await shot("drop-down"); await esc();

for (const [i, name] of ["lighting", "key-mapping", "key-test", "system"].entries()) {
  if (!i) await p.click('#viewseg button[data-view="keyboard"]');
  await p.waitForTimeout(900);
  await p.click(`.kb-tabs button >> nth=${i}`);
  if (i === 1) await p.click(".kb-key >> nth=20");
  await p.mouse.move(680, 855);
  await shot(`keyboard-${name}`, 900);
}
await p.click(".kb-tabs button >> nth=0");
await right(".kb-key >> nth=16");
await subs("keyboard-menu", ["Effect", "Colour"]);
await esc(2);

for (const name of ["general", "appearance", "updates", "device", "lcd", "plugins", "backup", "logs", "about"]) {
  await p.evaluate((x) => window.openSettings(x), name);
  await p.mouse.move(700, 858);
  await shot(`settings-${name}`, 900);
}
await right("#set-main", { x: 60, y: 300 }); await row("Search settings").hover(); await shot("settings-menu"); await esc();
await p.click('#viewseg button[data-view="deck"]'); await p.waitForTimeout(800);
await p.click("#btn-plugins"); await shot("dialog-plugins"); await esc();
await p.click("#btn-import"); await shot("dialog-import"); await esc();
await right("#page-tabs .tab >> nth=1"); await row("Delete page").click(); await shot("dialog-confirm"); await esc();
await p.click("#btn-more"); await p.waitForTimeout(400); await row("What's new").click(); await shot("dialog-whats-new"); await esc();
await ctx.close();

// The tray menu is its own small window, sized to its content.
{
  const { p } = await open({ theme, file: "tray.html", width: 300, height: 390 });
  const fit = async () => { const h = await p.evaluate(() => Math.ceil([...document.querySelector(".pg.on").children].filter((c) => !c.classList.contains("hidden")).pop().getBoundingClientRect().bottom + 11)); await p.setViewportSize({ width: 300, height: h }); };
  await fit(); await p.hover(".item >> nth=1"); await p.waitForTimeout(700);
  await p.screenshot({ path: path.join(out, `${++n}-tray-menu.png`) });
  await p.click("#go-kbd"); await p.waitForTimeout(700); await fit(); await p.hover("#all-kbd"); await p.waitForTimeout(500);
  await p.screenshot({ path: path.join(out, `${++n}-tray-keyboard-lighting.png`) });
}
console.log(`${n} pictures in ${out}`);
await browser.close();
