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
  await ctx.close();
}
await browser.close();
