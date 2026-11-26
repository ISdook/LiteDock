"use strict";
// Small stroke icons (24×24) for the action library and for generated key images.
const ICONS = {
  next: '<path d="M9 5l7 7-7 7"/>',
  prev: '<path d="M15 5l-7 7 7 7"/>',
  hash: '<path d="M5 9h14M5 15h14M10 4l-2 16M16 4l-2 16"/>',
  layers: '<path d="M12 3l9 5-9 5-9-5 9-5z"/><path d="M3 13l9 5 9-5"/>',
  layersNext: '<path d="M12 3l9 5-9 5-9-5 9-5z"/><path d="M3 13l9 5 9-5"/><path d="M19 17l2 2-2 2"/>',
  sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M2 12h2M20 12h2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
  sunDim: '<circle cx="12" cy="12" r="4"/><path d="M12 5v1M12 18v1M5 12h1M18 12h1"/>',
  globe: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 010 18M12 3a14 14 0 000 18"/>',
  keyboard: '<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M7 14h10"/>',
  open: '<rect x="3" y="3" width="18" height="18" rx="3"/><path d="M10 14l8-8M13 6h5v5"/>',
  text: '<path d="M5 6V4h14v2M12 4v16M9 20h6"/>',
  terminal: '<rect x="2" y="4" width="20" height="16" rx="2"/><path d="M6 9l3 3-3 3M12 15h5"/>',
  playPause: '<path d="M5 5l7 7-7 7z"/><path d="M15 5v14M19 5v14"/>',
  skipNext: '<path d="M5 5l9 7-9 7z"/><path d="M18 5v14"/>',
  skipPrev: '<path d="M19 5l-9 7 9 7z"/><path d="M6 5v14"/>',
  stop: '<rect x="6" y="6" width="12" height="12" rx="1"/>',
  volUp: '<path d="M4 9v6h4l5 4V5L8 9z"/><path d="M16 9a4 4 0 010 6M19 6a8 8 0 010 12"/>',
  volDown: '<path d="M4 9v6h4l5 4V5L8 9z"/><path d="M16 9a4 4 0 010 6"/>',
  mute: '<path d="M4 9v6h4l5 4V5L8 9z"/><path d="M17 9l5 6M22 9l-5 6"/>',
  knob: '<circle cx="12" cy="12" r="8"/><path d="M12 4v5"/>',
  plugin: '<path d="M9 3h6v4a2 2 0 104 0h2v6h-4a2 2 0 100 4h4v4H3V3h6z"/>',
  zoom: '<circle cx="11" cy="11" r="7"/><path d="M21 21l-5-5M8 11h6M11 8v6"/>',
  undo: '<path d="M9 14L4 9l5-5"/><path d="M4 9h10a6 6 0 010 12h-3"/>',
  folder: '<path d="M3 7a2 2 0 012-2h4l2 2h8a2 2 0 012 2v8a2 2 0 01-2 2H5a2 2 0 01-2-2z"/>',
  scroll: '<rect x="7" y="3" width="10" height="18" rx="5"/><path d="M12 7v3"/>',
};

function iconSvg(name, color = "currentColor", size = 18) {
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="${color}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${ICONS[name] || ICONS.plugin}</svg>`;
}

/** Key image (PNG data URL) for built-in actions: icon or short text on a gradient tile. */
async function makeKeyImage({ icon, label, sub, from = "#2a2f45", to = "#151826", color = "#ffffff" }) {
  const S = 144;
  const c = document.createElement("canvas");
  c.width = c.height = S;
  const g = c.getContext("2d");
  const grad = g.createLinearGradient(0, 0, S, S);
  grad.addColorStop(0, from);
  grad.addColorStop(1, to);
  g.fillStyle = grad;
  g.fillRect(0, 0, S, S);
  if (icon) {
    const img = new Image();
    img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(iconSvg(icon, color, 72));
    await img.decode().catch(() => {});
    g.drawImage(img, 36, sub ? 22 : 36, 72, 72);
  } else if (label) {
    g.fillStyle = color;
    g.textAlign = "center";
    g.textBaseline = "middle";
    let size = label.length <= 2 ? 60 : label.length <= 4 ? 44 : 30;
    g.font = `700 ${size}px "Segoe UI", system-ui, sans-serif`;
    while (g.measureText(label).width > S - 16 && size > 14) g.font = `700 ${(size -= 2)}px "Segoe UI", system-ui, sans-serif`;
    g.fillText(label, S / 2, sub ? 62 : S / 2);
  }
  if (sub) {
    g.fillStyle = color;
    g.globalAlpha = 0.85;
    g.textAlign = "center";
    g.textBaseline = "middle";
    let size = 22;
    g.font = `600 ${size}px "Segoe UI", system-ui, sans-serif`;
    while (g.measureText(sub).width > S - 12 && size > 11) g.font = `600 ${(size -= 1)}px "Segoe UI", system-ui, sans-serif`;
    g.fillText(sub, S / 2, 118);
  }
  return c.toDataURL("image/png");
}
