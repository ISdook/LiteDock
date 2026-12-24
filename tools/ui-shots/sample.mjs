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
const changelog = readFileSync(path.resolve(here, "../../CHANGELOG.md"), "utf8").split(/^## /m).slice(1).map((s) => {
  const [head, ...lines] = s.split("\n"), [version, date] = head.split(" — ");
  return { version, date, items: lines.filter((l) => l.startsWith("- ")).map((l) => l.slice(2)) };
});

// The sample keys, page by page: what each does, and the tile the library would draw for it.
const MAIN = [
  [{ type: "website", url: "https://github.com" }, { icon: "globe", from: "#2b579a", to: "#173262" }],
  [{ type: "media", key: "playPause" }, { icon: "playPause" }],
  [{ type: "media", key: "mute" }, { icon: "mute", from: "#6e2a35", to: "#2a1016" }],
  [{ type: "open", path: "C:\\Windows\\notepad.exe", args: "" }, { icon: "open" }],
  [{ type: "hotkey", combos: [{ ctrl: true, shift: false, alt: false, win: false, vk: 83 }] }, { label: "Save", sub: "Word", from: "#2b579a", to: "#173262" }],
  [{ type: "nextPage" }, { icon: "next", from: "#217346", to: "#0e3f23" }],
];
const MORE = [
  [{ type: "website", url: "https://www.youtube.com" }, { label: "Tube", sub: "Video", from: "#8a2a2a", to: "#3a1010" }],
  [{ type: "media", key: "prev" }, { icon: "skipPrev" }],
  [{ type: "media", key: "next" }, { icon: "skipNext" }],
  [{ type: "open", path: "C:\\Windows\\explorer.exe", args: "" }, { icon: "open", from: "#7a5a1e", to: "#33240a" }],
  [{ type: "text", text: "Kind regards", enter: false }, { icon: "text" }],
  [{ type: "prevPage" }, { icon: "prev", from: "#217346", to: "#0e3f23" }],
];
const GAME = [
  [{ type: "hotkey", combos: [{ ctrl: false, shift: false, alt: true, win: false, vk: 120 }] }, { label: "Clip", sub: "30 s", from: "#5b3a9a", to: "#26164a" }],
  [{ type: "media", key: "mute" }, { icon: "mute", from: "#6e2a35", to: "#2a1016" }],
  [{ type: "media", key: "playPause" }, { icon: "playPause" }],
  [{ type: "hotkey", combos: [{ ctrl: false, shift: false, alt: false, win: true, vk: 71 }] }, { label: "Bar", sub: "Game", from: "#217346", to: "#0e3f23" }],
  [{ type: "website", url: "https://example.com" }, { icon: "globe", from: "#2b579a", to: "#173262" }],
  [{ type: "nextPage" }, { icon: "next", from: "#217346", to: "#0e3f23" }],
];
const TILES = [...new Map([...MAIN, ...MORE, ...GAME].map(([action, tile]) => [JSON.stringify(action), tile]))];
const keysOf = (list) => list.map(([action]) => ({ title: "", titleColor: "#ffffff", titlePos: "bottom", image: null, imageFit: "fit", bgColor: "#000000", action }));
const [main, gaming] = data.cfg.scenes;
main.pages = main.pages.slice(0, 2);
main.pages[0].keys = keysOf(MAIN);
main.pages[1].keys = keysOf(MORE);
gaming.pages[0].keys = keysOf(GAME);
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
    window.__LD_CHANGELOG = ${JSON.stringify(changelog)};
    localStorage.setItem("knobHintSeen", "1");
    ${mock}
    ${init}`);
  await p.goto(pathToFileURL(path.join(ui, file)).href);
  await p.waitForTimeout(1500);
  if (file === "index.html") {
    await p.evaluate(async (tiles) => {
      const png = new Map(await Promise.all(tiles.map(async ([action, tile]) => [action, await window.makeKeyImage(tile)])));
      window.__LD_PREVIEWS = (cfg, at) => cfg.scenes.find((s) => s.id === at.sceneId)?.pages[at.page]?.keys.map((k) => (k && png.get(JSON.stringify(k.action))) || "");
      await window.loadPreviews();
    }, TILES);
    await p.click(".key >> nth=0");
    await p.mouse.move(width - 1, height - 1);
    await p.waitForTimeout(600);
  }
  return { p, ctx };
}
