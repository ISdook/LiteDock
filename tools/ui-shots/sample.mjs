// LiteDock's UI in Chromium with the stand-in backend and a tidy sample setup, for pictures and videos.
// Used by readme.mjs and menus.mjs.
import { chromium } from "playwright";
import { readFileSync } from "node:fs";
import { fileURLToPath, pathToFileURL } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const ui = path.resolve(here, "../../ui");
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

export const browser = await chromium.launch({ args: ["--force-color-profile=srgb"] });
export async function open({ theme = "dark", file = "index.html", width = 1360, height = 860, scale = 2, glass = "liquid", init = "" } = {}) {
  const ctx = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: scale });
  const p = await ctx.newPage();
  p.on("pageerror", (e) => { console.error("page error:", e.message); process.exitCode = 1; });
  const d = structuredClone(data);
  d.cfg.settings.theme = theme;
  d.cfg.settings.glass = glass;
  await p.addInitScript(`
    window.__LD_DATA = ${JSON.stringify(d)};
    window.__LD_THEME = ${JSON.stringify({ mode: theme, accent: "#7389a9", glass, transparency: true })};
    localStorage.setItem("knobHintSeen", "1");
    ${mock}
    ${init}`);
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
