"use strict";
// Built-in actions shown in the library (plugins are added at runtime).

const C = (vk, mods = "") => ({ ctrl: mods.includes("c"), shift: mods.includes("s"), alt: mods.includes("a"), win: mods.includes("w"), vk });
const HK = (...combos) => ({ type: "hotkey", combos });

const BUILTIN_KEY_GROUPS = [
  {
    id: "nav",
    name: "Pages & scenes",
    icon: "layers",
    items: [
      { id: "nextPage", name: "Next page", icon: "next", make: () => ({ type: "nextPage" }) },
      { id: "prevPage", name: "Previous page", icon: "prev", make: () => ({ type: "prevPage" }) },
      { id: "goToPage", name: "Go to page", icon: "hash", make: () => ({ type: "goToPage", page: 0 }) },
      { id: "nextScene", name: "Next scene", icon: "layersNext", make: () => ({ type: "nextScene" }) },
      { id: "prevScene", name: "Previous scene", icon: "layers", make: () => ({ type: "prevScene" }) },
      { id: "goToScene", name: "Switch to scene", icon: "layers", make: (cfg) => ({ type: "goToScene", sceneId: cfg.scenes[0].id }) },
      { id: "brightUp", name: "Key brightness +", icon: "sun", make: () => ({ type: "brightness", delta: 10 }) },
      { id: "brightDown", name: "Key brightness −", icon: "sunDim", make: () => ({ type: "brightness", delta: -10 }) },
    ],
  },
  {
    id: "toolbox",
    name: "Toolbox",
    icon: "keyboard",
    items: [
      { id: "website", name: "Website", icon: "globe", make: () => ({ type: "website", url: "https://" }) },
      { id: "hotkey", name: "Hotkey", icon: "keyboard", make: () => HK(C(0)) },
      { id: "open", name: "Open app / file", icon: "open", make: () => ({ type: "open", path: "", args: "" }) },
      { id: "text", name: "Type text", icon: "text", make: () => ({ type: "text", text: "" }) },
      { id: "command", name: "Run command", icon: "terminal", make: () => ({ type: "command", command: "" }) },
      { id: "scrollDown", name: "Scroll down", icon: "scroll", make: () => ({ type: "scroll", delta: 3, horizontal: false }) },
      { id: "scrollUp", name: "Scroll up", icon: "scroll", make: () => ({ type: "scroll", delta: -3, horizontal: false }) },
    ],
  },
  {
    id: "media",
    name: "Multimedia",
    icon: "playPause",
    items: [
      { id: "playPause", name: "Play / Pause", icon: "playPause", make: () => ({ type: "media", key: "playPause" }) },
      { id: "nextTrack", name: "Next track", icon: "skipNext", make: () => ({ type: "media", key: "next" }) },
      { id: "prevTrack", name: "Previous track", icon: "skipPrev", make: () => ({ type: "media", key: "prev" }) },
      { id: "stopMedia", name: "Stop", icon: "stop", make: () => ({ type: "media", key: "stop" }) },
      { id: "volUp", name: "Volume up", icon: "volUp", make: () => ({ type: "media", key: "volumeUp" }) },
      { id: "volDown", name: "Volume down", icon: "volDown", make: () => ({ type: "media", key: "volumeDown" }) },
      { id: "mute", name: "Mute", icon: "mute", make: () => ({ type: "media", key: "mute" }) },
    ],
  },
  {
    id: "k1pro",
    name: "K1 Pro keyboard",
    icon: "keyboard",
    items: [
      { id: "kbdUp", name: "Lighting brighter", icon: "sun", make: () => ({ type: "keyboard", op: "brightnessUp" }) },
      { id: "kbdDown", name: "Lighting dimmer", icon: "sunDim", make: () => ({ type: "keyboard", op: "brightnessDown" }) },
      { id: "kbdNext", name: "Next lighting effect", icon: "next", make: () => ({ type: "keyboard", op: "nextEffect" }) },
      { id: "kbdPrev", name: "Previous lighting effect", icon: "prev", make: () => ({ type: "keyboard", op: "prevEffect" }) },
      { id: "kbdFast", name: "Lighting effect faster", icon: "skipNext", make: () => ({ type: "keyboard", op: "speedUp" }) },
      { id: "kbdSlow", name: "Lighting effect slower", icon: "skipPrev", make: () => ({ type: "keyboard", op: "speedDown" }) },
      { id: "kbdOs", name: "Switch Windows / Mac", icon: "keyboard", make: () => ({ type: "keyboard", op: "toggleOs" }) },
    ],
  },
  {
    id: "multi",
    name: "Multi action",
    icon: "layers",
    items: [
      { id: "multi", name: "Multi action (several steps)", icon: "layers", make: () => ({ type: "multi", steps: [], delayMs: 100 }) },
    ],
  },
];

// App shortcut packs: [name, short label for the key, combo]
const PACK = (id, name, tile, rows) => ({
  id,
  name,
  badge: tile.badge,
  tile,
  items: rows.map(([n, lab, combo]) => ({ id: `${id}-${n}`, name: n, label: lab, make: () => HK(combo), tile: { label: lab, sub: tile.badge, from: tile.from, to: tile.to } })),
});
const APP_PACKS = [
  PACK("word", "Word", { badge: "Word", from: "#2b579a", to: "#173262" }, [
    ["Bold", "B", C(66, "c")], ["Italic", "I", C(73, "c")], ["Underline", "U", C(85, "c")], ["Save", "Save", C(83, "c")],
    ["Undo", "Undo", C(90, "c")], ["Redo", "Redo", C(89, "c")], ["Center text", "Center", C(69, "c")], ["Find", "Find", C(70, "c")],
    ["Print", "Print", C(80, "c")], ["Word count", "Count", C(71, "cs")], ["Page break", "Break", C(13, "c")],
  ]),
  PACK("excel", "Excel", { badge: "Excel", from: "#217346", to: "#0e3f23" }, [
    ["AutoSum", "Σ", C(187, "a")], ["Format cells", "Format", C(49, "c")], ["Filter", "Filter", C(76, "cs")], ["Insert today's date", "Today", C(186, "c")],
    ["Fill down", "Fill ↓", C(68, "c")], ["New sheet", "Sheet+", C(122, "s")], ["Save", "Save", C(83, "c")], ["Undo", "Undo", C(90, "c")],
  ]),
  PACK("powerpoint", "PowerPoint", { badge: "PowerPoint", from: "#c4462a", to: "#6e2414" }, [
    ["Start slideshow", "Show", C(116)], ["From current slide", "Current", C(116, "s")], ["New slide", "Slide+", C(77, "c")], ["Duplicate", "Dup", C(68, "c")],
    ["Group", "Group", C(71, "c")], ["Black screen", "Black", C(66)], ["Save", "Save", C(83, "c")],
  ]),
  PACK("photoshop", "Photoshop", { badge: "Photoshop", from: "#0f3a5f", to: "#04121f" }, [
    ["Move tool", "Move", C(86)], ["Brush", "Brush", C(66)], ["Eraser", "Eraser", C(69)], ["Free transform", "Transf", C(84, "c")],
    ["New layer", "Layer+", C(78, "cs")], ["Undo", "Undo", C(90, "c")], ["Zoom in", "Zoom+", C(187, "c")], ["Zoom out", "Zoom−", C(189, "c")],
    ["Export as", "Export", C(87, "cas")], ["Deselect", "Desel", C(68, "c")],
  ]),
  PACK("premiere", "Premiere Pro", { badge: "Premiere", from: "#3b1d6e", to: "#150828" }, [
    ["Selection", "Select", C(86)], ["Razor", "Razor", C(67)], ["Add edit", "Cut", C(75, "c")], ["Ripple delete", "Ripple", C(46, "s")],
    ["Play / stop", "Play", C(32)], ["Mark in", "In", C(73)], ["Mark out", "Out", C(79)], ["Zoom in timeline", "Zoom+", C(187)],
    ["Zoom out timeline", "Zoom−", C(189)], ["Export", "Export", C(77, "c")],
  ]),
  PACK("illustrator", "Illustrator", { badge: "Illustrator", from: "#5c3600", to: "#211300" }, [
    ["Selection", "Select", C(86)], ["Direct selection", "Direct", C(65)], ["Pen", "Pen", C(80)], ["Type", "Type", C(84)],
    ["Group", "Group", C(71, "c")], ["Ungroup", "Ungrp", C(71, "cs")], ["Undo", "Undo", C(90, "c")],
  ]),
  PACK("aftereffects", "After Effects", { badge: "After Effects", from: "#2a1b5c", to: "#0d0820" }, [
    ["Add to render queue", "Render", C(77, "c")], ["Split layer", "Split", C(68, "cs")], ["Pre-compose", "Precomp", C(67, "cs")],
    ["Preview", "Preview", C(32)], ["Undo", "Undo", C(90, "c")],
  ]),
];

const KNOB_PRESETS = [
  { id: "k-volume", name: "Volume (press = mute)", icon: "volUp", knob: () => ({ title: "Volume", left: { type: "media", key: "volumeDown" }, right: { type: "media", key: "volumeUp" }, press: { type: "media", key: "mute" } }) },
  { id: "k-appvol", name: "Volume of the app in front", icon: "volUp", knob: () => ({ title: "App volume", left: { type: "media", key: "volumeDown", target: { kind: "focused" }, step: 5 }, right: { type: "media", key: "volumeUp", target: { kind: "focused" }, step: 5 }, press: { type: "media", key: "mute", target: { kind: "focused" } } }) },
  { id: "k-scenes", name: "Switch scenes", icon: "layers", knob: () => ({ title: "Scenes", left: { type: "prevScene" }, right: { type: "nextScene" }, press: { type: "none" } }) },
  { id: "k-pages", name: "Switch pages", icon: "hash", knob: () => ({ title: "Pages", left: { type: "prevPage" }, right: { type: "nextPage" }, press: { type: "none" } }) },
  { id: "k-media", name: "Tracks (press = play/pause)", icon: "playPause", knob: () => ({ title: "Media", left: { type: "media", key: "prev" }, right: { type: "media", key: "next" }, press: { type: "media", key: "playPause" } }) },
  { id: "k-bright", name: "Key brightness", icon: "sun", knob: () => ({ title: "Brightness", left: { type: "brightness", delta: -10 }, right: { type: "brightness", delta: 10 }, press: { type: "none" } }) },
  { id: "k-zoom", name: "Zoom (press = reset)", icon: "zoom", knob: () => ({ title: "Zoom", left: HK(C(189, "c")), right: HK(C(187, "c")), press: HK(C(48, "c")) }) },
  { id: "k-undo", name: "Undo / redo", icon: "undo", knob: () => ({ title: "Undo / Redo", left: HK(C(90, "c")), right: HK(C(89, "c")), press: { type: "none" } }) },
  { id: "k-scroll", name: "Scroll (mouse wheel)", icon: "scroll", knob: () => ({ title: "Scroll", left: { type: "scroll", delta: -1, horizontal: false }, right: { type: "scroll", delta: 1, horizontal: false }, press: { type: "none" } }) },
  { id: "k-hscroll", name: "Scroll sideways (mouse wheel)", icon: "scroll", knob: () => ({ title: "Sideways", left: { type: "scroll", delta: -1, horizontal: true }, right: { type: "scroll", delta: 1, horizontal: true }, press: { type: "none" } }) },
  { id: "k-arrows", name: "Scroll (arrow keys)", icon: "scroll", knob: () => ({ title: "Arrows", left: HK(C(38)), right: HK(C(40)), press: { type: "none" } }) },
  { id: "k-tabs", name: "Browser tabs", icon: "globe", knob: () => ({ title: "Tabs", left: HK(C(9, "cs")), right: HK(C(9, "c")), press: HK(C(84, "c")) }) },
  { id: "k-kbdlight", name: "Keyboard lighting (press = next effect)", icon: "sun", knob: () => ({ title: "Lighting", left: { type: "keyboard", op: "brightnessDown" }, right: { type: "keyboard", op: "brightnessUp" }, press: { type: "keyboard", op: "nextEffect" } }) },
  { id: "k-custom", name: "Custom knob", icon: "knob", knob: () => ({ title: "Knob", left: { type: "none" }, right: { type: "none" }, press: { type: "none" } }) },
];
