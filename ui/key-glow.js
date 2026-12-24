"use strict";
// The light behind the Liquid Glass theme: the pictures on the keyboard's own LCD keys, blurred far past recognition
// over a near-black canvas, so each page takes on the colours of the keys in it (AniTrack does this with cover art).
//
// The two most colourful key pictures are painted once onto a tiny canvas, blurred there and stretched over the
// window: a still picture that costs nothing while LiteDock is idle. It is redrawn only when those pictures change,
// and fades over. No pixel gets brighter than PEAK, so text reads on it (ui/check-contrast.mjs). A page without
// coloured keys glows softly in the accent colour. The last glow is remembered for the tray menu and the next start.
(() => {
  const root = document.documentElement;
  const STORE = "ld-key-glow";
  const BG = [11, 13, 18]; // --bg of the Liquid Glass theme (style.css), also the title bar (core/src/frame.rs)
  const PEAK = 0.055;      // the most relative luminance (WCAG) any pixel may have
  const AIM = 0.045;       // dim pictures are lifted towards this, at most MAX_LIFT times
  const MAX_LIFT = 2.6;
  const W = 160, H = 104;
  // Where the two pictures sit (x, y, width, height as parts of the window) and how strong they are.
  const SPOTS = [[0.43, -0.2, 0.7, 0.84, 0.44], [-0.13, 0.36, 0.7, 0.84, 0.36]];

  const lin = (c) => ((c /= 255) <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4));
  const lum = (r, g, b) => 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
  /** The colour itself, or the same colour darkened to PEAK. */
  function cap(rgb) {
    let c = rgb;
    for (let i = 0; i < 6; i++) {
      const l = lum(...c);
      if (l <= PEAK) break;
      const k = Math.pow(PEAK / l, 1 / 2.2);
      c = c.map((v) => Math.floor(v * k));
    }
    return c;
  }

  const load = (src) => new Promise((ok) => { const i = new Image(); i.onload = () => ok(i); i.onerror = () => ok(null); i.src = src; });
  const canvas = (w, h) => Object.assign(document.createElement("canvas"), { width: w, height: h });

  /** How colourful a picture is (0-1), its average hue as a direction, and a tiny copy to paint: white glyphs and
      black corners take the picture's own colour there, so they don't grey the glow. */
  function colour(img) {
    const n = 12, c = canvas(n, n).getContext("2d", { willReadFrequently: true });
    c.drawImage(img, 0, 0, n, n);
    const d = c.getImageData(0, 0, n, n).data;
    let sum = 0, x = 0, y = 0;
    const own = [0, 0, 0];
    for (let i = 0; i < d.length; i += 4) {
      const a = d[i + 3] / 255, r = d[i] * a, g = d[i + 1] * a, b = d[i + 2] * a;
      const much = Math.max(r, g, b) - Math.min(r, g, b);
      sum += much;
      own[0] += r * much; own[1] += g * much; own[2] += b * much;
      x += r - (g + b) / 2;
      y += (g - b) * 0.866;
    }
    const l = Math.hypot(x, y) || 1, tiny = canvas(n, n), t = tiny.getContext("2d"), px = t.createImageData(n, n);
    for (let i = 0; i < d.length; i += 4) {
      const max = Math.max(d[i], d[i + 1], d[i + 2]), keep = max ? ((max - Math.min(d[i], d[i + 1], d[i + 2])) / max) * (d[i + 3] / 255) : 0;
      for (let k = 0; k < 3; k++) px.data[i + k] = d[i + k] * keep + (own[k] / (sum || 1)) * (1 - keep);
      px.data[i + 3] = 255;
    }
    t.putImageData(px, 0, 0);
    return { tiny, much: sum / (n * n * 255), hx: x / l, hy: y / l };
  }

  /** The two pictures to use: the most colourful one, and the one that adds most to it. In key order. */
  function pick(imgs) {
    const all = imgs.map((img, i) => ({ i, ...colour(img) })).filter((p) => p.much > 0.03);
    if (!all.length) return [];
    const first = all.reduce((a, b) => (b.much > a.much ? b : a));
    const gain = (p) => p.much * (1.2 - (p.hx * first.hx + p.hy * first.hy));
    const rest = all.filter((p) => p !== first);
    const second = rest.length ? rest.reduce((a, b) => (gain(b) > gain(a) ? b : a)) : first;
    return [first, second].sort((a, b) => a.i - b.i).map((p) => p.tiny);
  }

  function paint(sources) {
    const cv = canvas(W, H), c = cv.getContext("2d", { willReadFrequently: true });
    c.fillStyle = `rgb(${BG})`;
    c.fillRect(0, 0, W, H);
    c.filter = "blur(15px) saturate(170%)";
    SPOTS.forEach(([x, y, w, h, a], i) => {
      const s = sources[i % sources.length];
      c.globalAlpha = a;
      if (typeof s === "string") { c.fillStyle = s; c.fillRect(x * W, y * H, w * W, h * H); }
      else c.drawImage(s, x * W, y * H, w * W, h * H);
    });
    const img = c.getImageData(0, 0, W, H), d = img.data;
    let top = 0;
    for (let i = 0; i < d.length; i += 4) top = Math.max(top, lum(d[i], d[i + 1], d[i + 2]));
    const lift = Math.min(MAX_LIFT, Math.max(1, Math.pow(AIM / Math.max(top, 1e-4), 1 / 2.2)));
    for (let y = 0; y < H; y++) {
      const edge = Math.min(1, (y + 0.5) / (H * 0.14)); // starts from the title bar's colour
      for (let x = 0; x < W; x++) {
        const i = (y * W + x) * 4;
        const p = cap([0, 1, 2].map((k) => BG[k] + (d[i + k] - BG[k]) * lift * edge));
        d[i] = p[0]; d[i + 1] = p[1]; d[i + 2] = p[2];
      }
    }
    c.putImageData(img, 0, 0);
    return cv.toDataURL("image/png");
  }

  // ---------------------------------------------------------------- on the page
  const read = () => { try { const v = localStorage.getItem(STORE) || ""; return v.startsWith("data:image/png") ? v : ""; } catch { return ""; } };
  let shown = "";
  function show(url) {
    if (!url || url === shown) return;
    shown = url;
    const box = document.querySelector(".key-glow");
    if (!box) return;
    const layer = document.createElement("i");
    layer.style.backgroundImage = `url("${url}")`;
    const old = [...box.children];
    box.append(layer);
    const still = !old.length || !layer.animate || root.getAttribute("data-motion") === "reduce" || document.hidden;
    if (still) return old.forEach((o) => o.remove());
    layer.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 600, easing: "ease-out" }).finished.then(() => old.forEach((o) => o.remove()), () => {});
  }

  let pictures = [], drawn = "", seq = 0;
  async function update() {
    const T = window.LiteDockTheme;
    if (!T || T.get().mode !== "glass") return;
    const accent = T.get().accent, key = accent + pictures.join("|");
    if (key === drawn) return;
    const n = ++seq;
    const imgs = (await Promise.all(pictures.map(load))).filter(Boolean);
    if (n !== seq) return; // a newer page came in meanwhile
    drawn = key;
    const best = pick(imgs);
    const url = paint(best.length ? best : [accent]);
    show(url);
    try { localStorage.setItem(STORE, url); } catch {}
  }

  window.KeyGlow = {
    PEAK, cap,
    /** The key pictures of the page on screen (data URLs; empty ones are skipped). */
    set(list) { pictures = list.filter(Boolean); update(); },
  };
  const start = () => { show(read()); window.LiteDockTheme?.onChange(update); };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start); else start();
  // The tray menu is a window of its own: it follows the glow the editor draws.
  window.addEventListener("storage", (e) => { if (e.key === STORE) show(read()); });
})();
