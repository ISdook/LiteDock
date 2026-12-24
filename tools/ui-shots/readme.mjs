// Renders the pictures used in README.md (docs/screenshots/) from the real UI in Chromium, with the
// stand-in backend and a sample setup. Run after a change to the look:
//   npm install --no-save playwright && node tools/ui-shots/readme.mjs
import { mkdirSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";
import { browser, open } from "./sample.mjs";

const out = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../docs/screenshots");
mkdirSync(out, { recursive: true });
const save = (p, name) => p.screenshot({ path: path.join(out, name + ".png") });

let glow = ""; // the light the editor leaves for the tray menu
const row = (p, text) => p.locator(".gmenu:not(.closing) .gm-row", { has: p.locator(`.gm-label:text-is("${text}")`) }).first();

for (const theme of ["dark", "oled", "glass"]) {
  const { p, ctx } = await open({ theme });
  await save(p, `editor-${theme}`);
  if (theme === "glass") {
    // another page, another light
    await p.click("#page-tabs .tab >> nth=1");
    await p.mouse.move(1359, 859);
    await p.waitForTimeout(1500);
    await save(p, "page-glow");
    await p.click("#page-tabs .tab >> nth=0");
    await p.waitForTimeout(1300);
    await p.click("#keys .key >> nth=1", { button: "right" });
    await p.waitForTimeout(500);
    await row(p, "Change action").hover();
    await p.waitForTimeout(900);
    await save(p, "menu");
    await p.keyboard.press("Escape");
    await p.keyboard.press("Escape");
    await p.waitForTimeout(500);
    await p.click('.viewseg button[data-view="keyboard"]');
    await p.mouse.move(680, 858);
    await p.waitForTimeout(1300);
    await save(p, "keyboard");
    await p.evaluate(() => window.openSettings("appearance"));
    await p.waitForTimeout(1200);
    await save(p, "settings");
    glow = await p.evaluate(() => localStorage.getItem("ld-key-glow") || "");
  }
  await ctx.close();
}
// The tray menu is its own small window, sized to its content.
for (const theme of ["dark", "oled", "glass"]) {
  const { p, ctx } = await open({ theme, file: "tray.html", width: 300, height: 390, init: theme === "glass" ? `localStorage.setItem("ld-key-glow", ${JSON.stringify(glow)});` : "" });
  const bottom = await p.evaluate(() => Math.ceil([...document.querySelector(".pg.on").children].filter((c) => !c.classList.contains("hidden")).pop().getBoundingClientRect().bottom + 11));
  await p.setViewportSize({ width: 300, height: bottom });
  await p.waitForTimeout(400);
  await save(p, `tray-${theme}`);
  await ctx.close();
}
await browser.close();
