// Renders the pictures used in README.md (docs/screenshots/) from the real UI in Chromium, with the
// stand-in backend and a sample setup. Run after a change to the look:
//   npm install --no-save playwright && node tools/ui-shots/readme.mjs
import { chromium } from "playwright";
import { readFileSync, mkdirSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.resolve(here, "../../ui");
const out = path.resolve(here, "../../docs/screenshots");
mkdirSync(out, { recursive: true });
const data = JSON.parse(readFileSync(path.join(here, "data.json"), "utf8"));
const mock = readFileSync(path.join(here, "mock.js"), "utf8");

// The six sample keys: what each does, and the tile the library would draw for it.
const KEYS = [
  [{ type: "website", url: "https://github.com" }, { icon: "globe", from: "#2b579a", to: "#173262" }],
  [{ type: "media", key: "playPause" }, { icon: "playPause" }],
  [{ type: "media", key: "mute" }, { icon: "mute", from: "#6e2a35", to: "#2a1016" }],
  [{ type: "open", path: "C:\\Windows\\notepad.exe", args: "" }, { icon: "open" }],
  [{ type: "hotkey", combos: [{ ctrl: true, shift: false, alt: false, win: false, vk: 83 }] }, { label: "Save", sub: "Word", from: "#2b579a", to: "#173262" }],
  [{ type: "nextPage" }, { icon: "next", from: "#217346", to: "#0e3f23" }],
];
const [main, gaming] = data.cfg.scenes;
main.pages = main.pages.slice(0, 2);
main.pages[0].keys = KEYS.map(([action]) => ({ title: "", titleColor: "#ffffff", titlePos: "bottom", image: null, imageFit: "fit", bgColor: "#000000", action }));
data.cfg.scenes.push({ ...structuredClone(gaming), id: "s3", name: "Editing" });

const browser = await chromium.launch({ args: ["--force-color-profile=srgb"] });
async function open({ theme = "dark", file = "index.html", width = 1360, height = 860 } = {}) {
  const ctx = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: 2 });
  const p = await ctx.newPage();
  p.on("pageerror", (e) => { console.error("page error:", e.message); process.exitCode = 1; });
  const d = structuredClone(data);
  d.cfg.settings.theme = theme;
  d.cfg.settings.glass = "liquid";
  await p.addInitScript(`
    window.__LD_DATA = ${JSON.stringify(d)};
    window.__LD_THEME = ${JSON.stringify({ mode: theme, accent: "#7389a9", glass: "liquid", transparency: true })};
    localStorage.setItem("knobHintSeen", "1");
    ${mock}`);
  await p.goto(pathToFileURL(path.join(ui, file)).href);
  await p.waitForTimeout(1500);
  if (file === "index.html") {
    await p.evaluate(async (tiles) => {
      window.__LD_PREVIEWS = await Promise.all(tiles.map((t) => window.makeKeyImage(t)));
      await window.loadPreviews();
    }, KEYS.map(([, tile]) => tile));
    await p.click(".key >> nth=0");
    await p.mouse.move(width - 1, height - 1);
    await p.waitForTimeout(600);
  }
  return { p, ctx };
}
const save = (p, name) => p.screenshot({ path: path.join(out, name + ".png") });

for (const theme of ["dark", "oled"]) {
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
