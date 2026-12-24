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

for (const theme of ["dark", "oled", "glass"]) {
  const { p, ctx } = await open({ theme });
  await save(p, `editor-${theme}`);
  if (theme === "dark") {
    await p.click('.viewseg button[data-view="keyboard"]');
    await p.waitForTimeout(1200);
    await save(p, "keyboard");
    await p.evaluate(() => window.openSettings("appearance"));
    await p.waitForTimeout(900);
    await save(p, "settings");
  }
  await ctx.close();
}
{
  const { p, ctx } = await open({ file: "tray.html", width: 300, height: 390 });
  const bottom = await p.evaluate(() => Math.ceil([...document.querySelector(".pg.on").children].filter((c) => !c.classList.contains("hidden")).pop().getBoundingClientRect().bottom + 11));
  await p.setViewportSize({ width: 300, height: bottom });
  await p.waitForTimeout(400);
  await save(p, "tray");
  await ctx.close();
}
await browser.close();
