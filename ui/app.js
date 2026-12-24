"use strict";
const T = window.__TAURI__;
const { invoke } = T.core;
const { listen } = T.event;

const $ = (s) => document.querySelector(s);
// replaceChildren() without the "null" text it makes from null / false children.
const fill = (el, ...kids) => el.replaceChildren(...kids.flat().filter((k) => k != null && k !== false).map((k) => (k.nodeType ? k : document.createTextNode(k))));
const h = (tag, attrs = {}, ...kids) => {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else if (k === "class") el.className = v;
    else if (k === "html") el.innerHTML = v;
    else if (v === true) el.setAttribute(k, "");
    else if (v !== false && v != null) el.setAttribute(k, v);
  }
  for (const kid of kids.flat()) if (kid != null && kid !== false) el.append(kid.nodeType ? kid : document.createTextNode(kid));
  return el;
};

let cfg = null; // Config
let st = null; // { sceneId, page }
let sel = { kind: "key", index: 0 };
let previews = [];
let plugins = { plugins: [], hasNode: true, streamdockPlugins: false };
let updateInfo = null;
let version = "";
let libTab = "key";
let libSearch = "";
const store = {
  get(k, d) { try { const v = localStorage.getItem(k); return v == null ? d : JSON.parse(v); } catch { return d; } },
  set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch {} },
};
const collapsed = new Set(store.get("collapsed", ["word", "excel", "powerpoint", "photoshop", "premiere", "illustrator", "aftereffects"]));

// ------------------------------------------------------------ helpers
// Animation helpers from motion.js. The stub keeps the editor working if that file ever fails to load.
const Motion = window.LiteDockMotion || { clear() {}, enter() {}, exit: () => Promise.resolve(true), stagger() {}, swap: (f) => f(), attach() {}, ready() {}, reduced: () => true, lens() {}, tokens: () => ({ exit: 0 }) };
// Small 16×16 interface icons, drawn as inline SVG so they sit dead-centre at every DPI (text glyphs such
// as ＋ or ● carry font metrics that push them off-centre, and some fonts draw them as a bare dot).
const UI_ICON = {
  plus: '<path d="M8 3.25v9.5M3.25 8h9.5"/>',
  moon: '<path d="M13.2 9.7A5.6 5.6 0 1 1 6.3 2.8a4.4 4.4 0 0 0 6.9 6.9z"/>',
  oled: '<rect x="1.75" y="1.75" width="12.5" height="12.5" rx="3"/><path d="M11.2 9.3A3.7 3.7 0 1 1 6.7 4.8a2.9 2.9 0 0 0 4.5 4.5z"/>',
  sun: '<circle cx="8" cy="8" r="2.7"/><path d="M8 1.6v1.3M8 13.1v1.3M1.6 8h1.3M13.1 8h1.3M3.5 3.5l.9.9M11.6 11.6l.9.9M3.5 12.5l.9-.9M11.6 4.4l.9-.9"/>',
  system: '<rect x="1.9" y="2.75" width="12.2" height="8.5" rx="1.6"/><path d="M5.5 13.9h5M8 11.25v2.65"/>',
  grip: '<circle cx="5.5" cy="3.5" r=".9" fill="currentColor" stroke="none"/><circle cx="10.5" cy="3.5" r=".9" fill="currentColor" stroke="none"/><circle cx="5.5" cy="8" r=".9" fill="currentColor" stroke="none"/><circle cx="10.5" cy="8" r=".9" fill="currentColor" stroke="none"/><circle cx="5.5" cy="12.5" r=".9" fill="currentColor" stroke="none"/><circle cx="10.5" cy="12.5" r=".9" fill="currentColor" stroke="none"/>',
  edit: '<path d="M10.4 2.9l2.7 2.7-7.6 7.6-3.2.5.5-3.2z"/>',
  copy: '<rect x="5.25" y="5.25" width="8" height="8" rx="1.6"/><path d="M10.75 5.25V3.9a1.15 1.15 0 0 0-1.15-1.15H3.9A1.15 1.15 0 0 0 2.75 3.9v5.7a1.15 1.15 0 0 0 1.15 1.15h1.35"/>',
  trash: '<path d="M2.75 4.25h10.5M6.25 4.25V2.75h3.5v1.5M4.1 4.25l.65 9h6.5l.65-9M6.6 6.75v4M9.4 6.75v4"/>',
  x: '<path d="M4 4l8 8M12 4l-8 8"/>',
  up: '<path d="M8 13V3.5M4.25 7.25L8 3.5l3.75 3.75"/>',
  dn: '<path d="M8 3v9.5M4.25 8.75L8 12.5l3.75-3.75"/>',
  chev: '<path d="M6 3.5L10.5 8 6 12.5"/>',
  check: '<path d="M3.2 8.4l3 2.9 6.6-6.6"/>',
  alert: '<path d="M8 3.5v5.5"/><circle cx="8" cy="12.1" r=".9" fill="currentColor" stroke="none"/>',
  down: '<path d="M8 2.75v9M4.25 8.25L8 12l3.75-3.75M3.5 14h9"/>',
  sync: '<path d="M13.25 8A5.25 5.25 0 1 1 11.7 4.3"/><path d="M13.4 2.4v3.1h-3.1"/>',
  dots: '<circle cx="3.6" cy="8" r="1.1" fill="currentColor" stroke="none"/><circle cx="8" cy="8" r="1.1" fill="currentColor" stroke="none"/><circle cx="12.4" cy="8" r="1.1" fill="currentColor" stroke="none"/>',
  star: '<path d="M8 2.2l1.75 3.6 3.95.55-2.85 2.8.7 3.95L8 11.25 4.45 13.1l.7-3.95-2.85-2.8 3.95-.55z"/>',
};
function uiIcon(name) {
  const t = document.createElement("template");
  t.innerHTML = `<svg class="ico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${UI_ICON[name] || ""}</svg>`;
  return t.content.firstChild;
}

function toast(msg, err = false, action = null) {
  const t = $("#toast");
  t.textContent = msg;
  // Optional button, e.g. { label: "Restart as administrator", run: () => … }.
  if (action) t.append(h("button", { class: "small primary toast-btn", onclick: () => { hideToast(); action.run(); } }, action.label));
  clearTimeout(toast.t);
  clearTimeout(toast.out);
  // Setting the class restarts the enter animation, also when a new toast replaces one still showing.
  t.className = "toast" + (err ? " err" : "") + (action ? " has-btn" : "");
  t.style.animation = "none";
  void t.offsetWidth;
  t.style.animation = "";
  toast.t = setTimeout(hideToast, action ? action.ms || 15000 : err ? 6000 : 2600);
}
// Plays the exit, then hides. A new toast during the exit cancels the pending hide.
function hideToast() {
  const t = $("#toast");
  clearTimeout(toast.t);
  clearTimeout(toast.out);
  if (t.classList.contains("hidden")) return;
  t.classList.add("out");
  toast.out = setTimeout(() => t.classList.add("hidden"), Motion.tokens().exit);
}
async function call(cmd, args) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    toast(String(e), true);
    window.logError?.(`${cmd} failed: ${e && e.stack ? e.stack : e}`, "warn");
    throw e;
  }
}
const scene = () => cfg.scenes.find((s) => s.id === st.sceneId) || cfg.scenes[0];
const page = () => scene().pages[Math.min(st.page, scene().pages.length - 1)];
const newId = () => Array.from(crypto.getRandomValues(new Uint8Array(8)), (b) => b.toString(16).padStart(2, "0")).join("");
const contextOf = (kind, i) => `${page().id}:${kind === "knob" ? "n" : "k"}${i}`;
const newButton = () => ({ title: "", titleColor: "#ffffff", titlePos: "bottom", image: null, imageFit: "fit", bgColor: "#000000", action: { type: "none" } });
const clone = (x) => JSON.parse(JSON.stringify(x));
const defaultKnob = (j) => ({ ...KNOB_PRESETS[j].knob(), plugin: null });

function findPluginAction(uuid) {
  for (const p of plugins.plugins) for (const a of p.actions) if (a.uuid === uuid) return { plugin: p, action: a };
  return null;
}

let saveTimer = null;
let onSaved = null; // set by the Settings dialog to show "Saved"
async function writeConfig() {
  st = { ...st, ...(await call("save_config", { config: cfg })) };
  onSaved?.();
}
function save(refresh = true) {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(async () => {
    saveTimer = null;
    await writeConfig();
    if (refresh) await loadPreviews();
  }, 250);
}
async function flushSave() {
  if (saveTimer) {
    clearTimeout(saveTimer);
    saveTimer = null;
    await writeConfig();
  }
}

// Themed confirmation for destructive actions. Resolves true only on the confirm button.
function askConfirm({ title, body = "", ok = "OK", danger = false }) {
  const d = $("#confirm-dlg");
  if (!d) return Promise.resolve(confirm(body || title));
  // A newer question replaces one still open: the older one counts as "no".
  pendingConfirm?.(false);
  return new Promise((done) => {
    const settle = (v) => { if (pendingConfirm !== settle) return; pendingConfirm = null; done(v); };
    pendingConfirm = settle;
    $("#confirm-title").textContent = title;
    $("#confirm-body").textContent = body;
    const btn = $("#confirm-yes");
    btn.textContent = ok;
    btn.className = danger ? "primary danger-fill" : "primary";
    btn.onclick = () => { settle(true); d.close(); };
    $("#confirm-no").onclick = () => { settle(false); d.close(); };
    // Esc. A close left over from an earlier question arrives while the dialog is open again: ignore it.
    d.onclose = () => { if (!d.open) pendingConfirm?.(false); };
    if (!d.open || d._closing) d.showModal();
    $("#confirm-no").focus();
  });
}
let pendingConfirm = null;
window.askConfirm = askConfirm;

// ------------------------------------------------------------ key names
const VK = {};
const CODE2VK = {};
for (let i = 0; i < 26; i++) { const c = String.fromCharCode(65 + i); VK[65 + i] = c; CODE2VK["Key" + c] = 65 + i; }
for (let i = 0; i <= 9; i++) { VK[48 + i] = String(i); CODE2VK["Digit" + i] = 48 + i; VK[96 + i] = "Num " + i; CODE2VK["Numpad" + i] = 96 + i; }
for (let i = 1; i <= 24; i++) { VK[111 + i] = "F" + i; CODE2VK["F" + i] = 111 + i; }
Object.entries({
  Enter: [13, "Enter"], Escape: [27, "Esc"], Space: [32, "Space"], Tab: [9, "Tab"], Backspace: [8, "Backspace"], Delete: [46, "Delete"],
  Insert: [45, "Insert"], Home: [36, "Home"], End: [35, "End"], PageUp: [33, "Page Up"], PageDown: [34, "Page Down"],
  ArrowLeft: [37, "←"], ArrowUp: [38, "↑"], ArrowRight: [39, "→"], ArrowDown: [40, "↓"], CapsLock: [20, "Caps Lock"],
  PrintScreen: [44, "Print Screen"], ScrollLock: [145, "Scroll Lock"], Pause: [19, "Pause"], NumLock: [144, "Num Lock"], ContextMenu: [93, "Menu"],
  Semicolon: [186, ";"], Equal: [187, "="], Comma: [188, ","], Minus: [189, "-"], Period: [190, "."], Slash: [191, "/"], Backquote: [192, "`"],
  BracketLeft: [219, "["], Backslash: [220, "\\"], BracketRight: [221, "]"], Quote: [222, "'"], IntlBackslash: [226, "\\"],
  NumpadMultiply: [106, "Num *"], NumpadAdd: [107, "Num +"], NumpadSubtract: [109, "Num -"], NumpadDecimal: [110, "Num ."], NumpadDivide: [111, "Num /"],
  AudioVolumeMute: [173, "Mute"], AudioVolumeDown: [174, "Vol −"], AudioVolumeUp: [175, "Vol +"], MediaTrackNext: [176, "Next track"],
  MediaTrackPrevious: [177, "Prev track"], MediaStop: [178, "Stop"], MediaPlayPause: [179, "Play/Pause"],
}).forEach(([code, [vk, name]]) => { CODE2VK[code] = vk; VK[vk] = name; });
const MODIFIER_CODES = ["ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight"];

function comboText(c) {
  const p = [];
  if (c.ctrl) p.push("Ctrl");
  if (c.shift) p.push("Shift");
  if (c.alt) p.push("Alt");
  if (c.win) p.push("Win");
  if (c.vk) p.push(VK[c.vk] || "Key " + c.vk);
  return p.join(" + ") || "Click, then press keys";
}

const ACTIONS = [
  ["none", "Nothing"], ["hotkey", "Hotkey / shortcut"], ["open", "Open app / file"], ["website", "Open website"], ["text", "Type text"],
  ["media", "Media / volume"], ["command", "Run command"], ["nextPage", "Next page"], ["prevPage", "Previous page"], ["goToPage", "Go to page…"],
  ["nextScene", "Next scene"], ["prevScene", "Previous scene"], ["goToScene", "Switch to scene…"], ["brightness", "Key brightness"],
  ["scroll", "Scroll (mouse wheel)"], ["keyboard", "Keyboard lighting / layout"], ["multi", "Multi action (several steps)"],
];
// K1 Pro keyboard keys (Stream Dock's LED+, LED−, LEDSPEED±, LEDMODECHANGE, WinqMac).
const KBD_OPS = [
  ["brightnessUp", "Lighting brighter"], ["brightnessDown", "Lighting dimmer"], ["speedUp", "Lighting effect faster"], ["speedDown", "Lighting effect slower"],
  ["nextEffect", "Next lighting effect"], ["prevEffect", "Previous lighting effect"], ["toggleOs", "Switch Windows / Mac layout"],
];
const DELAYS = [[0, "No pause"], [50, "0.05 s"], [100, "0.1 s"], [250, "0.25 s"], [500, "0.5 s"], [1000, "1 s"], [2000, "2 s"]];
const VOLUME_KEYS = ["volumeUp", "volumeDown", "mute"];
const STEPS = [[0, "2 % per step"], [5, "5 % per step"], [10, "10 % per step"]];

// Output devices and apps with sound (for "Sound of"); refreshed at most every 5 s.
let audioList = { devices: [], apps: [] };
let audioAt = 0;
async function loadAudio(force) {
  if (force || Date.now() - audioAt > 5000) {
    audioList = await invoke("audio_targets").catch(() => audioList);
    audioAt = Date.now();
  }
  return audioList;
}

function targetValue(t) {
  if (!t || t.kind === "default") return "default";
  if (t.kind === "device") return "dev:" + t.id;
  if (t.kind === "app") return "app:" + t.exe;
  return t.kind;
}

/// Short text for whose volume a knob/key changes ("" for the whole PC).
function targetText(t) {
  if (!t || t.kind === "default") return "";
  if (t.kind === "focused") return "app in front";
  if (t.kind === "mic") return "microphone";
  return t.name || t.exe || t.id || "";
}

/// "Sound of" + step pickers for Volume up / down / Mute.
function volumeEditor(action, onChange) {
  const tsel = h("select", { class: "audio-target" });
  const opt = ([v, n, dis]) => h("option", { value: v, disabled: !!dis }, n);
  const fillTargets = (list) => {
    const t = action.target || { kind: "default" };
    const devs = list.devices.map((d) => ["dev:" + d.id, d.name + (d.isDefault ? " (default)" : "")]);
    const apps = list.apps.map((a) => ["app:" + a.exe, a.name]);
    if (t.kind === "device" && !list.devices.some((d) => d.id === t.id)) devs.push(["dev:" + t.id, (t.name || "Output device") + " (not connected)"]);
    if (t.kind === "app" && !list.apps.some((a) => a.exe === t.exe)) apps.push(["app:" + t.exe, (t.name || t.exe) + " (not playing now)"]);
    fill(tsel,
      opt(["default", "Whole PC"]),
      opt(["focused", "App in front"]),
      opt(["mic", "Microphone"]),
      devs.length ? h("optgroup", { label: "Output device" }, devs.map(opt)) : null,
      h("optgroup", { label: "App" }, apps.length ? apps.map(opt) : [opt(["", "No app is playing sound right now", true])]));
    tsel.value = targetValue(t);
    const hints = { default: "Your main speakers or headphones, like the volume keys", focused: "Whatever app's window you're using right now", mic: "Your default microphone" };
    tsel.title = hints[tsel.value] || (tsel.selectedOptions[0] ? tsel.selectedOptions[0].textContent : "");
  };
  fillTargets(audioList);
  loadAudio(false).then(fillTargets);
  tsel.onchange = () => {
    const v = tsel.value;
    let t = null;
    if (v === "focused" || v === "mic") t = { kind: v };
    else if (v.startsWith("dev:")) {
      const d = audioList.devices.find((x) => "dev:" + x.id === v);
      t = { kind: "device", id: v.slice(4), name: d ? d.name : (action.target && action.target.name) || "" };
    } else if (v.startsWith("app:")) {
      const a = audioList.apps.find((x) => "app:" + x.exe === v);
      t = { kind: "app", exe: v.slice(4), name: a ? a.name : (action.target && action.target.name) || "" };
    }
    if (t) action.target = t; else delete action.target;
    onChange(action, true, "target");
  };
  const refresh = h("button", { class: "small ghost", title: "Start the app and play something, then refresh" }, "↻");
  refresh.onclick = async () => fillTargets(await loadAudio(true));
  const box = h("div", { class: "vol-target" },
    h("span", { class: "muted small-text" }, "Sound of"),
    h("div", { class: "inline" }, tsel, refresh));
  if (action.key !== "mute") {
    const ssel = h("select", {}, STEPS.map(([v, n]) => h("option", { value: v, selected: (action.step || 0) === v }, n)));
    ssel.onchange = () => {
      const n = Number(ssel.value);
      if (n) action.step = n; else delete action.step;
      onChange(action, true, "step");
    };
    box.append(ssel);
  }
  return box;
}

/// Keep a knob's volume actions on the same target / step when one of them changes.
function syncKnobVolume(k, slot, what) {
  const a = k[slot];
  for (const o of ["left", "right", "press"]) {
    const b = k[o];
    if (o === slot || !b || b.type !== "media" || !VOLUME_KEYS.includes(b.key)) continue;
    if (what === "target") { if (a.target) b.target = clone(a.target); else delete b.target; }
    if (what === "step" && b.key !== "mute") { if (a.step) b.step = a.step; else delete b.step; }
  }
}

const MEDIA = [["playPause", "Play / Pause"], ["next", "Next track"], ["prev", "Previous track"], ["stop", "Stop"], ["volumeUp", "Volume up"], ["volumeDown", "Volume down"], ["mute", "Mute"]];

function defaultsFor(type) {
  switch (type) {
    case "hotkey": return { type, combos: [{ ctrl: false, shift: false, alt: false, win: false, vk: 0 }] };
    case "open": return { type, path: "", args: "" };
    case "website": return { type, url: "https://" };
    case "text": return { type, text: "" };
    case "media": return { type, key: "playPause" };
    case "command": return { type, command: "" };
    case "goToPage": return { type, page: 0 };
    case "goToScene": return { type, sceneId: cfg.scenes[0].id };
    case "brightness": return { type, delta: 10 };
    case "scroll": return { type, delta: 3, horizontal: false };
    case "keyboard": return { type, op: "brightnessUp" };
    case "multi": return { type, steps: [], delayMs: 100 };
    default: return { type };
  }
}

function actionName(a) {
  if (!a) return "";
  if (a.type === "plugin") {
    const f = findPluginAction(a.uuid);
    return f ? `${f.plugin.name}: ${f.action.name}` : a.name || a.uuid;
  }
  if (a.type === "hotkey") return a.combos.map(comboText).join(", ");
  if (a.type === "open") return (a.path || "").split(/[\\/]/).pop() || "Open app / file";
  if (a.type === "website") return a.url.replace(/^https?:\/\//, "");
  if (a.type === "media") {
    const n = (MEDIA.find((x) => x[0] === a.key) || [, "Media"])[1];
    const t = targetText(a.target);
    return t ? `${n} · ${t}` : n;
  }
  if (a.type === "keyboard") return (KBD_OPS.find((x) => x[0] === a.op) || [, "Keyboard"])[1];
  if (a.type === "scroll") return `Scroll ${a.horizontal ? (a.delta < 0 ? "left" : "right") : a.delta < 0 ? "up" : "down"} ${Math.abs(a.delta)}`;
  if (a.type === "multi") return `Multi action · ${a.steps.length} step${a.steps.length === 1 ? "" : "s"}`;
  return (ACTIONS.find((x) => x[0] === a.type) || [, ""])[1];
}

// ------------------------------------------------------------ built-in action editor
function actionEditor(action, onChange, label, nested, { test = true } = {}) {
  const box = h("div", { class: "box" + (nested ? " step" : "") }, label ? h("b", {}, label) : null);
  // A Multi action can't hold another Multi action.
  const types = nested ? ACTIONS.filter(([v]) => v !== "multi") : ACTIONS;
  const typeSel = h("select", {}, types.map(([v, n]) => h("option", { value: v, selected: action.type === v }, n)));
  typeSel.onchange = () => onChange(defaultsFor(typeSel.value), true);
  box.append(typeSel);

  const set = (k, v) => { action[k] = v; onChange(action, false); };
  switch (action.type) {
    case "hotkey": {
      action.combos.forEach((c, i) => {
        const rec = h("div", { class: "rec", tabindex: 0 }, comboText(c));
        rec.onclick = () => { rec.classList.add("recording"); rec.textContent = "Press the shortcut…"; rec.focus(); };
        rec.onblur = () => { rec.classList.remove("recording"); rec.textContent = comboText(c); };
        rec.onkeydown = (e) => {
          if (!rec.classList.contains("recording")) return;
          e.preventDefault();
          Object.assign(c, { ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey, win: e.metaKey });
          if (!MODIFIER_CODES.includes(e.code)) {
            c.vk = CODE2VK[e.code] || e.keyCode || 0;
            rec.blur();
          } else rec.textContent = comboText({ ...c, vk: 0 }) + " + …";
          onChange(action, false);
        };
        const mods = h("div", { class: "mods" },
          ["ctrl", "shift", "alt", "win"].map((m) => {
            const cb = h("input", { type: "checkbox", checked: c[m] });
            cb.onchange = () => { c[m] = cb.checked; rec.textContent = comboText(c); onChange(action, false); };
            return h("label", {}, cb, m[0].toUpperCase() + m.slice(1));
          }));
        const del = h("button", { class: "icon small", title: "Remove step", "aria-label": "Remove step", onclick: () => { action.combos.splice(i, 1); onChange(action, true); } }, uiIcon("x"));
        box.append(h("div", { class: "combo" }, rec, action.combos.length > 1 ? del : null), mods);
      });
      box.append(h("button", { class: "small", onclick: () => { action.combos.push({ ctrl: false, shift: false, alt: false, win: false, vk: 0 }); onChange(action, true); } }, "+ Add another shortcut after this one"));
      break;
    }
    case "open": {
      const inp = h("input", { value: action.path, placeholder: "C:\\Path\\to\\program.exe (or drag an app onto the key)" });
      inp.oninput = () => set("path", inp.value);
      const browse = h("button", { onclick: async () => { const p = await call("pick_path"); if (p) { inp.value = p; set("path", p); } } }, "Browse…");
      const args = h("input", { value: action.args || "", placeholder: "Arguments (optional)" });
      args.oninput = () => set("args", args.value);
      box.append(h("div", { class: "inline" }, inp, browse), args);
      break;
    }
    case "website": {
      const inp = h("input", { value: action.url });
      inp.oninput = () => set("url", inp.value);
      box.append(inp);
      break;
    }
    case "text": {
      const ta = h("textarea", {}, action.text);
      ta.oninput = () => set("text", ta.value);
      box.append(ta);
      break;
    }
    case "media": {
      const s = h("select", {}, MEDIA.map(([v, n]) => h("option", { value: v, selected: action.key === v }, n)));
      s.onchange = () => {
        action.key = s.value;
        if (!VOLUME_KEYS.includes(action.key)) { delete action.target; delete action.step; }
        if (action.key === "mute") delete action.step;
        onChange(action, true);
      };
      box.append(s);
      if (VOLUME_KEYS.includes(action.key)) box.append(volumeEditor(action, onChange));
      break;
    }
    case "command": {
      const inp = h("input", { value: action.command, placeholder: "e.g. shutdown /s /t 0" });
      inp.oninput = () => set("command", inp.value);
      box.append(inp);
      break;
    }
    case "goToPage": {
      const s = h("select", {}, scene().pages.map((_, i) => h("option", { value: i, selected: action.page === i }, "Page " + (i + 1))));
      s.onchange = () => set("page", Number(s.value));
      box.append(s);
      break;
    }
    case "goToScene": {
      const s = h("select", {}, cfg.scenes.map((sc) => h("option", { value: sc.id, selected: action.sceneId === sc.id }, sc.name)));
      s.onchange = () => set("sceneId", s.value);
      box.append(s);
      break;
    }
    case "brightness": {
      const s = h("select", {}, [[10, "Brighter (+10)"], [-10, "Dimmer (−10)"], [25, "Brighter (+25)"], [-25, "Dimmer (−25)"]].map(([v, n]) => h("option", { value: v, selected: action.delta === v }, n)));
      s.onchange = () => set("delta", Number(s.value));
      box.append(s);
      break;
    }
    case "scroll": {
      const dir = h("select", {}, [["down", "Down"], ["up", "Up"], ["right", "Right"], ["left", "Left"]].map(([v, n]) =>
        h("option", { value: v, selected: v === (action.horizontal ? (action.delta < 0 ? "left" : "right") : action.delta < 0 ? "up" : "down") }, n)));
      const amt = h("select", {}, [1, 2, 3, 5, 10].map((n) => h("option", { value: n, selected: Math.abs(action.delta || 3) === n }, `${n} notch${n === 1 ? "" : "es"}`)));
      const apply = () => {
        const n = Number(amt.value);
        action.horizontal = dir.value === "left" || dir.value === "right";
        action.delta = dir.value === "up" || dir.value === "left" ? -n : n;
        onChange(action, false);
      };
      dir.onchange = apply;
      amt.onchange = apply;
      box.append(h("div", { class: "inline" }, dir, amt), h("p", { class: "muted small-text" }, "Turns the mouse wheel in the window under the pointer."));
      break;
    }
    case "keyboard": {
      const s = h("select", {}, KBD_OPS.map(([v, n]) => h("option", { value: v, selected: action.op === v }, n)));
      s.onchange = () => set("op", s.value);
      box.append(s, h("p", { class: "muted small-text" }, "Changes the K1 Pro's own keyboard lights or layout, like the K1 Pro keys in Stream Dock."));
      break;
    }
    case "multi": {
      const list = h("div", { class: "steps" });
      action.steps.forEach((st, i) => {
        const move = (d) => { const j = i + d; [action.steps[i], action.steps[j]] = [action.steps[j], action.steps[i]]; onChange(action, true); };
        const tools = h("div", { class: "step-tools" },
          h("span", { class: "muted small-text" }, `Step ${i + 1}`), h("div", { class: "spacer" }),
          i > 0 ? h("button", { class: "icon small ghost", title: "Move up", "aria-label": "Move up", onclick: () => move(-1) }, uiIcon("up")) : null,
          i < action.steps.length - 1 ? h("button", { class: "icon small ghost", title: "Move down", "aria-label": "Move down", onclick: () => move(1) }, uiIcon("dn")) : null,
          h("button", { class: "icon small ghost danger", title: "Remove step", "aria-label": "Remove step", onclick: () => { action.steps.splice(i, 1); onChange(action, true); } }, uiIcon("x")));
        const ed = actionEditor(st, (na, rerender) => { action.steps[i] = na; onChange(action, rerender); }, null, true);
        ed.prepend(tools);
        list.append(ed);
      });
      if (!action.steps.length) list.append(h("p", { class: "muted small-text" }, "No steps yet. Add the things this key should do, in order."));
      const delay = h("select", {}, DELAYS.map(([v, n]) => h("option", { value: v, selected: (action.delayMs ?? 100) === v }, n)));
      delay.onchange = () => set("delayMs", Number(delay.value));
      box.append(list,
        h("button", { class: "small", onclick: () => { action.steps.push(defaultsFor("hotkey")); onChange(action, true); } }, "+ Add step"),
        h("label", { class: "field" }, h("span", {}, "Pause between steps"), delay));
      break;
    }
  }
  // Keys have one Test button in the inspector header, so their editor leaves this one out.
  if (test && action.type !== "none") {
    box.append(h("button", { class: "small", onclick: () => call("test_action", { action }) }, "▶ Test"));
  }
  return box;
}

// ------------------------------------------------------------ plugin settings panel
function pluginPanel(action, context) {
  const box = h("div", { class: "plugin-panel" });
  const found = findPluginAction(action.uuid);
  if (!found && isBuiltinDeviceKey(action.uuid)) {
    box.append(h("p", { class: "warn" }, `⚠ “${action.name || action.uuid}” is one of Stream Dock's built-in K1 Pro keys that LiteDock doesn't support yet, so this key does nothing. Its settings are kept. The K1 Pro keyboard actions in the library (lighting, Windows / Mac) and the Keyboard tab cover most of them.`));
    return box;
  }
  if (!found) {
    box.append(
      h("p", { class: "warn" }, `This uses the plugin action “${action.name || action.uuid}”, but that plugin isn't installed.`),
      h("div", { class: "inline" },
        h("button", { class: "small primary", title: "Find this plugin in the Stream Dock store", onclick: () => call("open_store", { store: "streamdock", search: storeQuery({ name: action.name, uuid: action.uuid }) }) }, "Get it from the store"),
        h("button", { class: "small", onclick: () => installPlugin(false) }, "Install plugin…"),
        h("button", { class: "small ghost", onclick: () => $("#btn-plugins").click() }, "Manage plugins")));
    return box;
  }
  if (found.plugin.needsNode && !plugins.hasNode) {
    const btn = h("button", { class: "primary small" }, "Get Node.js (≈30 MB)");
    btn.onclick = async () => {
      btn.disabled = true;
      btn.textContent = "Downloading…";
      try {
        await call("get_node");
        plugins = await call("list_plugins");
        toast("Node.js installed — the plugin is starting.");
        renderInspector();
      } catch {
        btn.disabled = false;
        btn.textContent = "Get Node.js (≈30 MB)";
      }
    };
    box.append(h("div", { class: "note" }, h("span", {}, `${found.plugin.name} runs on Node.js, which isn't on this PC yet. `), btn));
  }
  box.append(h("div", { class: "pi-head" },
    found.action.iconUrl ? h("img", { src: found.action.iconUrl, class: "pi-icon" }) : null,
    h("div", {}, h("b", {}, found.action.name), h("div", { class: "muted small-text" }, `${found.plugin.name}${found.plugin.version ? " · v" + found.plugin.version : ""}${found.action.tooltip ? " — " + found.action.tooltip : ""}`))));
  const frameBox = h("div", { class: "pi-frame-box", "aria-busy": "true" },
    h("div", { class: "skel-lines", title: "Loading settings…" }, h("div", { class: "skeleton" }), h("div", { class: "skeleton" }), h("div", { class: "skeleton" })));
  box.append(frameBox);
  invoke("inspector_url", { context }).then((url) => {
    if (!url) {
      frameBox.replaceChildren(h("p", { class: "muted" }, found.plugin.kind === "hotkeys" ? "This action sends a preset shortcut — nothing to set up." : "This action has no settings."));
      return;
    }
    // Keep the skeleton over the frame until the page has drawn, then fade the frame in under it.
    const skel = frameBox.querySelector(".skel-lines");
    const frame = h("iframe", { class: "pi-frame m-wait", src: url, title: "Plugin settings" });
    let shown = false;
    const reveal = () => {
      if (shown) return;
      shown = true;
      clearTimeout(slow);
      frameBox.removeAttribute("aria-busy");
      frame.classList.remove("m-wait");
      Motion.enter(frame, { kind: "fade" });
      skel?.remove();
    };
    const slow = setTimeout(reveal, 4000); // a slow plugin page still shows up, just without the wait
    frame.addEventListener("load", reveal, { once: true });
    skel?.classList.add("m-cover");
    frameBox.append(frame);
  }).catch((e) => frameBox.replaceChildren(h("p", { class: "warn" }, String(e))));
  return box;
}

// ------------------------------------------------------------ library
function libraryItems() {
  const q = libSearch.trim().toLowerCase();
  const match = (...s) => !q || s.some((x) => (x || "").toLowerCase().includes(q));
  const groups = [];
  if (libTab === "key") {
    for (const g of BUILTIN_KEY_GROUPS) {
      const items = g.items.filter((it) => match(it.name, g.name)).map((it) => ({ ...it, kind: "builtin", svg: it.icon }));
      if (items.length) groups.push({ id: g.id, name: g.name, svg: g.icon, items });
    }
  } else {
    const items = KNOB_PRESETS.filter((it) => match(it.name, "knob")).map((it) => ({ ...it, kind: "knobPreset", svg: it.icon }));
    if (items.length) groups.push({ id: "knobs", name: "Knob presets", svg: "knob", items });
  }
  for (const p of plugins.plugins) {
    const items = p.actions
      .filter((a) => a.visible && (libTab === "key" ? a.key : a.dial) && match(a.name, p.name, a.tooltip))
      .map((a) => ({ id: a.uuid, name: a.name, iconUrl: a.iconUrl || p.iconUrl, kind: "plugin", uuid: a.uuid, tooltip: a.tooltip }));
    if (items.length) groups.push({ id: "pl:" + p.uuid, name: p.category || p.name, iconUrl: p.iconUrl, items, plugin: p });
  }
  if (libTab === "key") {
    for (const g of APP_PACKS) {
      const items = g.items.filter((it) => match(it.name, g.name)).map((it) => ({ ...it, kind: "builtin", badgeText: it.label }));
      if (items.length) groups.push({ id: g.id, name: g.name + " shortcuts", badge: g.tile, items });
    }
  }
  return groups;
}

// anim: "stagger" (switching Key/Knob), "fade" (search results), { open: groupId } (a group just opened).
function renderLibrary(anim = null) {
  const target = $("#lib-groups");
  // Build off-screen and swap in once: one layout pass instead of one per row.
  const box = document.createDocumentFragment();
  const q = libSearch.trim();
  for (const g of libraryItems()) {
    const open = q || !collapsed.has(g.id);
    const head = h("div", { class: "lib-head" + (open ? " open" : ""), "data-g": g.id },
      h("span", { class: "chev" }, uiIcon("chev")),
      g.iconUrl ? h("img", { src: g.iconUrl, class: "lib-gicon", loading: "lazy", decoding: "async", alt: "" })
        : g.badge ? h("span", { class: "lib-gicon badge-tile", style: `background:linear-gradient(135deg,${g.badge.from},${g.badge.to})` }, g.badge.badge[0])
        : h("span", { class: "lib-gicon svg", html: iconSvg(g.svg || "plugin", "currentColor", 18) }),
      h("span", { class: "lib-gname" }, g.name),
      g.plugin && g.plugin.needsNode && !plugins.hasNode ? h("span", { class: "tag", title: "Needs Node.js" }, "Node") : null);
    head.onclick = () => {
      if (collapsed.has(g.id)) collapsed.delete(g.id); else collapsed.add(g.id);
      store.set("collapsed", [...collapsed]);
      renderLibrary(collapsed.has(g.id) ? null : { open: g.id });
    };
    box.append(head);
    if (!open) continue;
    const list = h("div", { class: "lib-items", "data-g": g.id });
    for (const it of g.items) {
      const icon = it.iconUrl ? h("img", { src: it.iconUrl, class: "lib-icon", draggable: "false", loading: "lazy", decoding: "async", alt: "" })
        : it.badgeText ? h("span", { class: "lib-icon text", style: `background:linear-gradient(135deg,${g.badge.from},${g.badge.to})` }, it.badgeText.slice(0, 6))
        : h("span", { class: "lib-icon svg", html: iconSvg(it.svg || "plugin", "currentColor", 18) });
      const row = h("div", { class: "lib-item", title: (it.tooltip || it.name) + " — drag onto a key, or click to put it on the selected one" }, icon, h("span", {}, it.name));
      row._item = it; // for its right-click menu
      startDragOn(row, () => ({ type: "lib", item: it }), () => applyItem(it, sel));
      list.append(row);
    }
    box.append(list);
  }
  if (!box.children.length) box.append(h("div", { class: "empty-state" }, h("b", {}, "No actions match"), h("span", {}, "Try a shorter word, or switch between Key and Knob.")));
  target.replaceChildren(box);
  if (anim === "stagger") Motion.stagger(target.querySelectorAll(".lib-head, .lib-item"));
  else if (anim === "fade") Motion.enter(target, { kind: "fade", speed: "fast" });
  else if (anim?.open) Motion.stagger(target.querySelectorAll(`.lib-items[data-g="${CSS.escape(anim.open)}"] > .lib-item`));
}

// Put a library item on a key/knob.
async function applyItem(it, target) {
  const pg = page();
  const i = target.index;
  if (target.kind === "knob") {
    if (it.kind === "knobPreset") {
      pg.knobs[i] = { ...it.knob(), plugin: null };
    } else if (it.kind === "plugin") {
      const d = await call("plugin_action_defaults", { uuid: it.uuid });
      const pr = { uuid: it.uuid, name: it.name, settings: d ? d.settings : {}, state: 0 };
      if (d && d.dial) pg.knobs[i] = { title: it.name, left: { type: "none" }, right: { type: "none" }, press: { type: "none" }, plugin: pr };
      else pg.knobs[i] = { ...(pg.knobs[i] || { title: it.name, left: { type: "none" }, right: { type: "none" } }), press: { type: "plugin", ...pr }, plugin: null };
    } else {
      const k = pg.knobs[i] || { title: "Knob", left: { type: "none" }, right: { type: "none" }, press: { type: "none" } };
      k.press = it.make(cfg);
      k.plugin = null;
      pg.knobs[i] = k;
      toast(`Set as knob ${i + 1}'s press action.`);
    }
    sel = { kind: "knob", index: i };
  } else {
    if (it.kind === "knobPreset") return toast("That's a knob action — drop it on a knob.");
    const b = pg.keys[i] || newButton();
    if (it.kind === "plugin") {
      const d = await call("plugin_action_defaults", { uuid: it.uuid });
      b.action = { type: "plugin", uuid: it.uuid, name: it.name, settings: d ? d.settings : {}, state: 0 };
      b.image = null; // the plugin's own icon shows
    } else {
      b.action = it.make(cfg);
      try {
        const png = await makeKeyImage(it.tile || { icon: it.svg || it.icon });
        b.image = await call("save_icon", { dataUrl: png });
      } catch {}
    }
    b.title = "";
    pg.keys[i] = b;
    sel = { kind: "key", index: i };
  }
  save();
  renderDeck();
  renderInspector();
  popSlot(target.kind, i);
}
// A short "landed" pop on a key or knob that just got a new action.
function popSlot(kind, i) {
  Motion.enter(document.querySelector(kind === "knob" ? `.knob[data-k="${i}"]` : `.key[data-i="${i}"]`), { kind: "pop", speed: "fast" });
}

// ------------------------------------------------------------ drag & drop
// Pointer-based so it works next to Tauri's file drop (which disables HTML5 drag & drop on Windows).
let drag = null;
function startDragOn(el, payload, onClick) {
  el.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    const sx = e.clientX, sy = e.clientY;
    let started = false;
    const ghost = $("#drag-ghost");
    let frame = 0, lastX = sx, lastY = sy;
    const move = (ev) => {
      if (!started && Math.hypot(ev.clientX - sx, ev.clientY - sy) > 5) {
        drag = payload();
        if (!drag) return;
        started = true;
        ghost.replaceChildren(el.cloneNode(true));
        ghost.classList.remove("hidden");
        document.body.classList.add("dragging");
      }
      if (started) {
        lastX = ev.clientX; lastY = ev.clientY;
        // One move + hit-test per frame, however fast the pointer events come.
        if (!frame) frame = requestAnimationFrame(() => {
          frame = 0;
          ghost.style.transform = `translate(${lastX + 10}px, ${lastY + 10}px)`;
          highlightDrop(lastX, lastY);
        });
      }
    };
    const end = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("blur", cancel);
      if (frame) cancelAnimationFrame(frame);
      frame = 0;
      ghost.classList.add("hidden");
      document.body.classList.remove("dragging");
      clearDrop();
    };
    // Lost pointer (Alt+Tab, touch cancelled…): drop nothing and clean up.
    const cancel = () => { end(); drag = null; };
    const up = async (ev) => {
      end();
      if (!started) return onClick && onClick(ev);
      const t = dropTarget(ev.clientX, ev.clientY);
      const d = drag;
      drag = null;
      if (!t || !d) return;
      if (d.type === "lib") await applyItem(d.item, t);
      if (d.type === "knob") {
        if (t.kind !== "knob") return toast("Knobs can only swap with other knobs.");
        if (t.index !== d.index) swapKnobs(d.index, t.index);
        return;
      }
      if (d.type === "key" && t.kind === "knob") return toast("Keys can only swap with other keys.");
      if (d.type === "key" && t.kind === "key" && t.index !== d.index) {
        const ks = page().keys;
        [ks[d.index], ks[t.index]] = [ks[t.index], ks[d.index]];
        [previews[d.index], previews[t.index]] = [previews[t.index], previews[d.index]];
        sel = { kind: "key", index: t.index };
        save();
        renderDeck();
        renderInspector();
      }
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
    window.addEventListener("blur", cancel);
  });
}
// Swap two knobs (all their turn/press actions, plugin and title).
function swapKnobs(a, b) {
  const ks = page().knobs;
  [ks[a], ks[b]] = [ks[b], ks[a]];
  sel = { kind: "knob", index: b };
  save();
  renderDeck();
  renderInspector();
  toast(`Swapped knob ${a + 1} and knob ${b + 1}.`);
}

function dropTarget(x, y) {
  const el = document.elementFromPoint(x, y);
  const key = el && el.closest(".key");
  if (key) return { kind: "key", index: Number(key.dataset.i) };
  const knob = el && el.closest(".knob");
  if (knob) return { kind: "knob", index: Number(knob.dataset.k) };
  return null;
}
let dropEl = null;
function clearDrop() { dropEl?.classList.remove("drop"); dropEl = null; }
function highlightDrop(x, y) {
  const t = dropTarget(x, y);
  const el = !t ? null : t.kind === "key" ? document.querySelector(`.key[data-i="${t.index}"]`) : document.querySelector(`.knob[data-k="${t.index}"]`);
  if (el === dropEl) return; // same target: no class churn
  clearDrop();
  if (el) { el.classList.add("drop"); dropEl = el; }
}

// Apps / files dragged in from the desktop or Explorer, and links dragged from a browser.
// On Windows LiteDock's own drop handler sends "ld-drop" (files and links); Tauri's
// onDragDropEvent (files only) is the fallback if that handler couldn't be attached.
async function setupFileDrop() {
  const onDrop = async (type, paths, urls, rawPos) => {
    const pos = rawPos ? { x: rawPos.x / devicePixelRatio, y: rawPos.y / devicePixelRatio } : null;
    if (type === "over" || type === "enter") { if (pos) highlightDrop(pos.x, pos.y); return; }
    clearDrop();
    paths = paths || [];
    urls = urls || [];
    if (type !== "drop" || !pos || (!paths.length && !urls.length)) return;
    const t = dropTarget(pos.x, pos.y);
    if (!t || t.kind !== "key") return toast("Drop apps, files and links on a key.");
    const pg = page();
    let i = t.index;
    let placed = 0;
    // Files first; a browser link only when no file came with it.
    const items = paths.length ? paths.map((p) => ({ path: p })) : urls.map((u) => ({ url: u }));
    for (const [n, it] of items.entries()) {
      if (n > 0) while (i < 6 && pg.keys[i]) i++; // more files fill the next empty keys
      if (i >= 6) break;
      if (it.url) {
        let title = it.url;
        try { title = new URL(it.url).hostname.replace(/^www\./, ""); } catch {}
        pg.keys[i] = { ...newButton(), title, action: { type: "website", url: it.url } };
      } else {
        // One bad file shouldn't lose the ones already placed (call() shows its error).
        let r;
        try { r = await call("drop_path", { path: it.path }); } catch { continue; }
        pg.keys[i] = { ...newButton(), title: r.image ? "" : r.title, image: r.image, action: r.action };
      }
      sel = { kind: "key", index: i };
      placed++;
      i++;
    }
    if (!placed) return;
    save();
    renderDeck();
    renderInspector();
  };
  await listen("ld-drop", (e) => {
    const p = e.payload;
    onDrop(p.kind, p.paths, p.urls, { x: p.x, y: p.y });
  });
  const wv = (T.webviewWindow && T.webviewWindow.getCurrentWebviewWindow && T.webviewWindow.getCurrentWebviewWindow()) || (T.webview && T.webview.getCurrentWebview && T.webview.getCurrentWebview());
  if (!wv || !wv.onDragDropEvent) return;
  await wv.onDragDropEvent((e) => {
    const p = e.payload;
    onDrop(p.type, p.paths, [], p.position);
  });
}

// ------------------------------------------------------------ scene and page actions (row buttons and menus)
function duplicateScene(sc) {
  const i = cfg.scenes.indexOf(sc);
  const copy = clone(sc);
  copy.id = newId();
  copy.name += " copy";
  copy.pages.forEach((p) => (p.id = newId()));
  cfg.scenes.splice(i + 1, 0, copy);
  save(false);
  renderScenes();
  Motion.enter($("#scene-list").children[i + 1], { kind: "riseSm" });
}
async function deleteScene(sc) {
  if (cfg.scenes.length === 1) return toast("You need at least one scene.");
  const yes = await askConfirm({ title: `Delete scene “${sc.name}”?`, body: "Its pages and keys are removed. This can't be undone.", ok: "Delete scene", danger: true });
  if (!yes || cfg.scenes.indexOf(sc) < 0 || cfg.scenes.length === 1) return;
  const li = $(`#scene-list li[data-id="${sc.id}"]`);
  if (li) await Motion.exit(li);
  // Checked again: the list can change while the row fades out. If it can't go now, show the row again.
  const at = cfg.scenes.indexOf(sc);
  if (at < 0 || cfg.scenes.length === 1) { Motion.clear(li); return; }
  cfg.scenes.splice(at, 1);
  // Deleting another scene keeps you on the page you were on.
  if (sc.id === st.sceneId) { st.sceneId = cfg.scenes[0].id; save(); go(st.sceneId, 0); }
  else { save(); go(st.sceneId, st.page); }
}
function renameScene(sc) {
  const name = $(`#scene-list li[data-id="${sc.id}"] .name`);
  if (!name) return;
  // Clicks inside the box mustn't reach the row (which would switch scene and redraw it away).
  const stop = (e) => e.stopPropagation();
  const inp = h("input", { value: sc.name, "aria-label": "Scene name", onclick: stop, ondblclick: stop, onpointerdown: stop, onkeydown: stop });
  inp.addEventListener("keydown", (e) => { if (e.key === "Enter") inp.blur(); if (e.key === "Escape") { inp.value = sc.name; inp.blur(); } });
  inp.onblur = () => { sc.name = inp.value.trim() || sc.name; save(false); renderScenes(); };
  name.replaceWith(inp);
  inp.focus();
  inp.select();
}
function addScene() {
  const pageObj = { id: newId(), keys: Array(6).fill(null), knobs: [1, 0, 2].map(defaultKnob) };
  const sc = { id: newId(), name: "Scene " + (cfg.scenes.length + 1), pages: [pageObj] };
  cfg.scenes.push(sc);
  save(false);
  go(sc.id, 0).then(() => Motion.enter($("#scene-list").lastElementChild, { kind: "riseSm" }));
}
// Adds a page after page `from` (a copy of it), or an empty one at the end.
function addPage(from = -1) {
  const ps = scene().pages;
  const pg = from >= 0 ? { ...clone(ps[from]), id: newId() } : { id: newId(), keys: Array(6).fill(null), knobs: clone(page().knobs) };
  const at = from >= 0 ? from + 1 : ps.length;
  ps.splice(at, 0, pg);
  save(false);
  go(st.sceneId, at).then(() => Motion.enter($("#page-tabs").querySelectorAll(".tab")[at], { kind: "pop", speed: "fast" }));
}
function movePage(i, dir) {
  const ps = scene().pages, to = i + dir;
  if (to < 0 || to >= ps.length) return;
  const cur = ps[st.page];
  [ps[i], ps[to]] = [ps[to], ps[i]];
  save(false);
  go(st.sceneId, ps.indexOf(cur));
}
async function deletePage(i) {
  if (scene().pages.length === 1) return toast("A scene needs at least one page.");
  // A knob can switch scene or page while the question is open: delete the page that was asked about.
  const sc = scene(), pgObj = sc.pages[i];
  const yes = await askConfirm({ title: `Delete page ${i + 1}?`, body: "Its keys and knob setup are removed. This can't be undone.", ok: "Delete page", danger: true });
  if (!yes || sc.pages.indexOf(pgObj) < 0 || sc.pages.length === 1) return;
  const tab = scene() === sc ? $("#page-tabs").querySelectorAll(".tab")[sc.pages.indexOf(pgObj)] : null;
  if (tab) await Motion.exit(tab, { kind: "pop" });
  const at = sc.pages.indexOf(pgObj);
  if (at < 0 || sc.pages.length === 1) { Motion.clear(tab); return; }
  sc.pages.splice(at, 1);
  save();
  // Pages after the deleted one move up by one; stay on the page you were looking at.
  const cur = scene() === sc ? (at < st.page ? st.page - 1 : st.page) : st.page;
  go(st.sceneId, Math.max(0, Math.min(cur, scene().pages.length - 1)));
}
function stepPage(dir) {
  const n = scene().pages.length;
  if (n > 1) go(st.sceneId, (st.page + dir + n) % n);
}

// ------------------------------------------------------------ rendering
function renderScenes() {
  const ul = $("#scene-list");
  ul.replaceChildren();
  // (the number sits in a .num-trim span so it is centred in the pill: see style.css)
  $("#nav-scenes").replaceChildren(h("span", { class: "num-trim" }, String(cfg.scenes.length)));
  $("#db-scene-name").textContent = scene().name;
  cfg.scenes.forEach((sc, i) => {
    const li = h("li", { class: sc.id === st.sceneId ? "active" : "", tabindex: "0", title: "Drag to reorder · double-click to rename · right-click for more" });
    li.dataset.id = sc.id;
    const tool = (title, icon, run, cls) => h("button", { title, "aria-label": title, class: cls || "", onclick: (e) => { e.stopPropagation(); run(); } }, uiIcon(icon));
    const tools = h("span", { class: "tools" },
      tool("Rename", "edit", () => renameScene(sc)),
      tool("Duplicate", "copy", () => duplicateScene(sc)),
      tool("Delete", "trash", () => deleteScene(sc), "danger"));
    li.append(h("span", { class: "grip", "aria-hidden": "true" }, uiIcon("grip")), h("span", { class: "name" }, sc.name), tools);
    li.onclick = () => { if (!sceneDrag.justDropped) go(sc.id, 0); };
    li.ondblclick = () => renameScene(sc);
    // Keyboard: Enter opens the scene, F2 renames, Alt+↑ / Alt+↓ move it.
    li.onkeydown = (e) => {
      if (e.target !== li) return;
      if (e.key === "Enter") go(sc.id, 0);
      else if (e.key === "F2") { e.preventDefault(); renameScene(sc); }
      else if (e.altKey && (e.key === "ArrowUp" || e.key === "ArrowDown")) {
        e.preventDefault();
        const to = i + (e.key === "ArrowUp" ? -1 : 1);
        if (to >= 0 && to < cfg.scenes.length) moveScene(i, to).then(() => $(`#scene-list li[data-id="${sc.id}"]`)?.focus());
      }
    };
    sceneDrag(li, ul);
    ul.append(li);
  });
}

// Move a scene to a new place in the list. The order is saved to config.json straight away and the app
// takes it at once, so the scene knob on the K1 Pro steps through the scenes in the new order. The
// scene you are on stays selected (state.json keeps it by id, not by position).
async function moveScene(from, to) {
  if (from === to || from < 0 || to < 0 || from >= cfg.scenes.length || to >= cfg.scenes.length) return;
  const [sc] = cfg.scenes.splice(from, 1);
  cfg.scenes.splice(to, 0, sc);
  renderScenes();
  save(false);
  await flushSave().catch(() => {}); // call() already showed the error; the drag still has to tidy up
}

// Drag a scene up or down with the mouse. Moving less than 4px is still a click (select) or a
// double-click (rename); drags never start on the row's buttons or the rename box. The picked-up row
// follows the pointer on a lifted glass card while the others slide aside to show where it will land.
function sceneDrag(li, ul) {
  li.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || e.target.closest("button, input")) return;
    const sy = e.clientY;
    const pointer = e.pointerId;
    let started = false, frame = 0, lastY = sy;
    let rows = [], from = -1, to = -1, slot = 0, minDy = 0, maxDy = 0;
    const begin = () => {
      rows = [...ul.children];
      from = rows.indexOf(li);
      if (from < 0) return false;
      const rects = rows.map((r) => r.getBoundingClientRect());
      const gap = rows.length > 1 ? rects[1].top - rects[0].bottom : 0;
      slot = rects[from].height + gap;
      rows.forEach((r, j) => (r._mid = rects[j].top + rects[j].height / 2));
      minDy = rects[0].top - rects[from].top;
      maxDy = rects[rows.length - 1].bottom - rects[from].bottom;
      to = from;
      ul.classList.add("reordering");
      li.classList.add("lifted");
      document.body.classList.add("dragging");
      try { li.setPointerCapture(pointer); } catch {}
      return true;
    };
    const draw = () => {
      frame = 0;
      const dy = Math.max(minDy, Math.min(maxDy, lastY - sy));
      li.style.transform = `translateY(${dy}px) scale(1.02)`;
      const mid = li._mid + dy;
      // The new index: how many of the other rows have their middle above the dragged row's middle.
      let n = 0;
      rows.forEach((r, j) => { if (j !== from && r._mid < mid) n++; });
      to = n;
      rows.forEach((r, j) => {
        if (j === from) return;
        const shift = from < to && j > from && j <= to ? -slot : to < from && j >= to && j < from ? slot : 0;
        r.style.transform = shift ? `translateY(${shift}px)` : "";
      });
    };
    const move = (ev) => {
      if (ev.pointerId !== pointer) return;
      if (!started) {
        if (Math.abs(ev.clientY - sy) < 4) return;
        if (!begin()) return finish(false);
        started = true;
      }
      lastY = ev.clientY;
      if (!frame) frame = requestAnimationFrame(draw);
    };
    const finish = async (commit) => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", cancel);
      window.removeEventListener("blur", cancel);
      if (frame) cancelAnimationFrame(frame);
      frame = 0;
      if (!started) return;
      // The click that follows this pointerup must not switch scene.
      sceneDrag.justDropped = true;
      setTimeout(() => (sceneDrag.justDropped = false), 0);
      document.body.classList.remove("dragging");
      const id = li.dataset.id;
      const drawnTop = li.getBoundingClientRect().top;
      if (commit && to !== from && to >= 0) {
        await moveScene(from, to);
        ul.classList.remove("reordering");
        // Settle the dropped row from where it was let go into its new place (transform only).
        const row = ul.querySelector(`li[data-id="${id}"]`);
        if (row) {
          const d = drawnTop - row.getBoundingClientRect().top;
          if (Math.abs(d) > 0.5) Motion.play?.(row, [{ transform: `translateY(${d}px) scale(1.02)` }, { transform: "none" }], { duration: Motion.tokens().fast, easing: Motion.tokens().std });
        }
        return;
      }
      // Dropped in place (or cancelled): everything glides back.
      li.classList.remove("lifted");
      rows.forEach((r) => (r.style.transform = ""));
      const done = () => ul.classList.remove("reordering");
      if (Motion.reduced()) done(); else setTimeout(done, Motion.tokens().standard || 0);
    };
    const up = (ev) => { if (ev.pointerId === pointer) finish(true); };
    const cancel = () => finish(false);
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", cancel);
    window.addEventListener("blur", cancel);
  });
}

function renderPages() {
  const tabs = $("#page-tabs");
  const n = scene().pages.length;
  tabs.replaceChildren(...scene().pages.map((p, i) => h("div", { class: "tab" + (i === st.page ? " active" : ""), title: `Page ${i + 1}`, onclick: () => go(st.sceneId, i) },
    h("span", { class: "num-trim" }, n > 4 ? String(i + 1) : "Page " + (i + 1)))));
  $("#db-prev").disabled = $("#db-next").disabled = n < 2;
  const on = tabs.children[st.page];
  if (on && tabs.scrollWidth > tabs.clientWidth) tabs.scrollLeft = on.offsetLeft - (tabs.clientWidth - on.offsetWidth) / 2;
}

// The knob rings pulse until the user has clicked a knob once, so it's clear they can be set up.
function knobHintSeen() { try { return localStorage.getItem("knobHintSeen") === "1"; } catch { return true; } }
function markKnobHintSeen() { try { localStorage.setItem("knobHintSeen", "1"); } catch {} }

function renderDeck() {
  const keys = $("#keys");
  keys.replaceChildren();
  page().keys.forEach((k, i) => {
    const img = previews[i];
    const missing = k ? actionProblem(k.action) : "";
    const el = h("div", { class: "key" + (k ? "" : " empty") + (sel.kind === "key" && sel.index === i ? " selected" : ""), "data-i": i, title: k ? actionName(k.action) + (missing ? `\n⚠ ${missing}` : "") : "Empty key — drop an action here" },
      img ? h("img", { src: img, draggable: "false" }) : null,
      h("span", { class: "badge" }, i + 1),
      missing ? h("span", { class: "warnbadge", title: missing }, "⚠") : null);
    startDragOn(el, () => (page().keys[i] ? { type: "key", index: i } : null), () => { sel = { kind: "key", index: i }; renderDeck(); renderInspector(); });
    keys.append(el);
  });
  const knobs = $("#knobs");
  knobs.replaceChildren();
  knobs.classList.toggle("first", !knobHintSeen());
  page().knobs.forEach((k, i) => {
    const label = k ? (k.plugin ? k.title || actionName({ type: "plugin", ...k.plugin }) : k.title) : "";
    const name = k ? label || "Knob " + (i + 1) : `Knob ${i + 1} · off`;
    const el = h("div", { class: "knob" + (k ? "" : " off") + (sel.kind === "knob" && sel.index === i ? " selected" : ""), "data-k": i,
        title: `Knob ${i + 1}: ${name}\nClick to change what turning left, turning right and pressing it does.\nDrag onto another knob to swap them.` },
      h("div", { class: "dial" },
        h("span", { class: "turn l" }, "↺"),
        h("div", { class: "cap" }),
        h("span", { class: "turn r" }, "↻"),
        h("span", { class: "edit" }, uiIcon("edit"))),
      h("div", { class: "label" }, name),
      knobProblem(k) ? h("span", { class: "warnbadge", title: knobProblem(k) }, "⚠") : null);
    startDragOn(el, () => ({ type: "knob", index: i }), () => { markKnobHintSeen(); sel = { kind: "knob", index: i }; renderDeck(); renderInspector(); });
    knobs.append(el);
  });
}

// ⋯ in the settings pane: the same menu as a right-click on the key or knob.
function moreButton(items) {
  const b = h("button", { class: "icon small insp-more", title: "More", "aria-label": "More", "aria-haspopup": "menu" }, uiIcon("dots"));
  // The menu redraws this pane, so it opens from the button that is on screen afterwards.
  b.onclick = () => { const list = items(); window.LiteDockMenu?.open(list, { anchor: document.querySelector("#inspector .insp-more") || b, place: "below" }); };
  return b;
}

function renderInspector() {
  const box = $("#inspector");
  box.replaceChildren();
  const pg = page();
  if (sel.kind === "key") {
    const i = sel.index;
    const k = pg.keys[i];
    if (!k) {
      box.append(h("div", { class: "empty-insp" },
        h("h3", {}, `Key ${i + 1} is empty`),
        h("p", { class: "muted" }, "Drag an action from the list on the right onto it, drop an app or file from your desktop, or click an action while this key is selected.")));
      return;
    }
    const context = contextOf("key", i);
    const head = h("div", { class: "insp-head" },
      h("h3", {}, `Key ${i + 1}`), h("span", { class: "muted ellipsis" }, actionName(k.action)), h("div", { class: "spacer" }),
      k.action.type !== "none" ? h("button", { class: "small", onclick: async () => { await flushSave(); call("test_action", { action: k.action, context }); } }, "▶ Test") : null,
      h("button", { class: "small ghost danger", onclick: () => clearSlot("key", i) }, "Clear key"),
      moreButton(() => keyMenu(i)));

    const prev = h("img", { class: "preview", src: previews[i] || "" });
    let previewSeq = 0;
    const refreshPreview = async () => {
      const n = ++previewSeq;
      const src = await call("preview_button", { button: k, context }).catch(() => null);
      if (src && n === previewSeq) prev.src = src; // only the newest reply counts
    };
    const changed = (rerender) => { save(); if (rerender) renderInspector(); else refreshPreview(); };
    const title = h("input", { value: k.title, placeholder: "Title (optional)" });
    title.oninput = () => { k.title = title.value; changed(false); };
    const tColor = swatch(hex6(k.titleColor, "#ffffff"), "Title colour", (v) => { k.titleColor = v; changed(false); });
    const tPos = h("select", { "aria-label": "Title position" }, [["top", "Top"], ["middle", "Middle"], ["bottom", "Bottom"]].map(([v, n]) => h("option", { value: v, selected: k.titlePos === v }, n)));
    tPos.onchange = () => { k.titlePos = tPos.value; changed(false); };
    const bg = swatch(hex6(k.bgColor, "#000000"), "Background colour", (v) => { k.bgColor = v; changed(false); });
    const fit = h("select", { "aria-label": "Image fit" }, [["fit", "Fit"], ["fill", "Fill"], ["stretch", "Stretch"]].map(([v, n]) => h("option", { value: v, selected: (k.imageFit || "fit") === v }, n)));
    fit.onchange = () => { k.imageFit = fit.value; changed(false); };

    // Compact so every control fits the panel at the default window size: preview beside the image
    // controls, then the title, then its colour, position and the key background on one row.
    const look = h("div", { class: "insp-look compact" },
      h("div", { class: "look-top" },
        prev,
        h("div", { class: "look-img" },
          h("div", { class: "inline wrap" },
            h("button", { class: "small", onclick: async () => { const n = await call("pick_image"); if (n) { k.image = n; changed(false); } } }, "Choose image…"),
            k.image ? h("button", { class: "small ghost", onclick: () => { k.image = null; changed(true); } }, k.action.type === "plugin" ? "Use plugin icon" : "Remove image") : null),
          h("label", { class: "field" }, h("span", {}, "Image"), fit))),
      h("label", { class: "field" }, h("span", {}, "Title"), title),
      h("div", { class: "grid3" },
        h("div", { class: "field" }, h("span", {}, "Title colour"), tColor),
        h("label", { class: "field" }, h("span", {}, "Position"), tPos),
        h("div", { class: "field" }, h("span", {}, "Background"), bg)));

    const right = k.action.type === "plugin"
      ? pluginPanel(k.action, context)
      : actionEditor(k.action, (a, rerender) => { k.action = a; save(false); if (rerender) renderInspector(); }, "When pressed", false, { test: false });
    box.append(head, h("div", { class: "insp-body" }, look, h("div", { class: "insp-action" }, right)));
  } else {
    const i = sel.index;
    const k = pg.knobs[i];
    if (!k) {
      box.append(h("div", { class: "empty-insp" },
        h("h3", {}, `Knob ${i + 1} does nothing on this page`),
        h("p", { class: "muted" }, "Switch the list on the right to “Knob” and drag a preset or plugin onto it."),
        h("button", { class: "primary small", onclick: () => { pg.knobs[i] = defaultKnob([1, 0, 2][i]); save(); renderAll(); } }, "Use default")));
      return;
    }
    const head = h("div", { class: "insp-head" },
      h("h3", {}, `Knob ${i + 1}`), h("span", { class: "muted ellipsis" }, k.title || ""), h("div", { class: "spacer" }),
      h("button", { class: "small ghost", onclick: () => { for (const s of cfg.scenes) for (const p of s.pages) p.knobs[i] = clone(k); save(false); toast(`Knob ${i + 1} copied to every page.`); } }, "Use on every page"),
      h("button", { class: "small ghost danger", onclick: () => clearSlot("knob", i) }, "Disable on this page"),
      moreButton(() => knobMenu(i)));
    const title = h("input", { value: k.title, placeholder: "Name" });
    title.oninput = () => { k.title = title.value; save(false); renderDeck(); };
    let body;
    if (k.plugin) {
      body = h("div", { class: "insp-body" },
        h("div", { class: "insp-look" }, h("label", { class: "field" }, h("span", {}, "Name"), title),
          h("p", { class: "muted small-text" }, "Turning and pressing this knob is handled by the plugin."),
          h("button", { class: "small ghost", onclick: () => { k.plugin = null; save(); renderInspector(); } }, "Remove plugin, use own actions")),
        h("div", { class: "insp-action" }, pluginPanel({ type: "plugin", ...k.plugin }, contextOf("knob", i))));
    } else {
      const editors = h("div", { class: "knob-editors" });
      for (const [slot, label] of [["left", "Turn left"], ["right", "Turn right"], ["press", "Press"]]) {
        editors.append(k[slot].type === "plugin"
          ? h("div", { class: "box" }, h("b", {}, label), pluginPanel(k[slot], contextOf("knob", i)), h("button", { class: "small ghost", onclick: () => { k[slot] = { type: "none" }; save(); renderInspector(); } }, "Remove"))
          : actionEditor(k[slot], (a, rerender, what) => {
            k[slot] = a;
            if (what) syncKnobVolume(k, slot, what);
            save(false);
            if (rerender) renderInspector();
          }, label));
      }
      body = h("div", { class: "insp-body knob-body" }, h("div", { class: "insp-look" }, h("label", { class: "field" }, h("span", {}, "Name"), title)), editors);
    }
    box.append(head, body);
  }
}

// A colour field that reads as a swatch picker: the colour chip and its hex value, with the native colour
// picker on top (invisible) so a click anywhere on it opens the picker.
// Colour inputs only take #rrggbb, so #rgb and #rrggbbaa (from Stream Dock imports) are widened or trimmed
// to match; anything else falls back to the given default instead of showing one colour and holding another.
function hex6(v, fallback) {
  const m = /^#?([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(String(v || "").trim());
  if (!m) return fallback;
  const x = m[1].length === 3 ? [...m[1]].map((c) => c + c).join("") : m[1].slice(0, 6);
  return "#" + x.toLowerCase();
}
function swatch(value, label, onInput) {
  const chip = h("span", { class: "chip-c" });
  const hex = h("span", { class: "hex" });
  const inp = h("input", { type: "color", value, "aria-label": label, title: label });
  const show = (v) => { chip.style.setProperty("--c", v); hex.textContent = v; };
  show(value);
  inp.oninput = () => { show(inp.value); onInput(inp.value); };
  return h("label", { class: "swatch" }, chip, hex, inp);
}

function renderAll() {
  renderScenes();
  renderPages();
  renderDeck();
  renderInspector();
}

let previewsSeq = 0;
async function loadPreviews() {
  const n = ++previewsSeq;
  const loc = { sceneId: st.sceneId, page: st.page };
  const list = await call("previews", loc);
  // A newer request (or a page switch) has started since: this reply is out of date.
  if (n !== previewsSeq || loc.sceneId !== st.sceneId || loc.page !== st.page) return;
  previews = list;
  // Only the pictures change: swap them in place, so a page that is still sliding in isn't redrawn under it.
  document.querySelectorAll("#keys .key").forEach((el, i) => {
    const img = el.querySelector(":scope > img");
    if (!previews[i]) img?.remove();
    else if (img) { if (img.src !== previews[i]) img.src = previews[i]; }
    else el.prepend(h("img", { src: previews[i], draggable: "false" }));
  });
  const prev = $("#inspector .preview");
  if (prev && sel.kind === "key" && previews[sel.index]) prev.src = previews[sel.index];
}

async function go(sceneId, pageIdx) {
  await flushSave();
  const was = st;
  st = await call("set_location", { sceneId, page: pageIdx });
  await showLocation(was);
}
// Draws the current scene and page. A page change slides the new keys and knobs in, column by column, from
// the side it lies on.
async function showLocation(was) {
  const moved = was.sceneId !== st.sceneId || was.page !== st.page;
  if (moved) previews = [];
  renderAll();
  if (moved && !$("#deck-view").classList.contains("hidden")) {
    const n = scene().pages.length;
    const wrap = was.sceneId === st.sceneId && n > 2 && Math.abs(st.page - was.page) === n - 1;
    const at = (id) => cfg.scenes.findIndex((s) => s.id === id);
    const fwd = (was.sceneId === st.sceneId ? st.page > was.page : at(st.sceneId) > at(was.sceneId)) !== wrap;
    const t = Motion.tokens();
    for (const sel of [".knob", ".key"]) document.querySelectorAll(sel).forEach((el, i) => {
      if (!el.closest("#knobs, #keys")) return;
      Motion.enter(el, { kind: fwd ? "next" : "prev", speed: "view", delay: (fwd ? i % 3 : 2 - (i % 3)) * t.stagger * 1.6 });
    });
  }
  await loadPreviews();
}

// A plugin changed settings/state: take them without losing unsaved editor changes.
function mergePluginState(incoming) {
  const byPage = new Map();
  for (const s of incoming.scenes) for (const p of s.pages) byPage.set(p.id, p);
  const take = (a, b) => { if (a && b && a.type === "plugin" && b.type === "plugin" && a.uuid === b.uuid) { a.settings = b.settings; a.state = b.state; } };
  for (const s of cfg.scenes) for (const p of s.pages) {
    const q = byPage.get(p.id);
    if (!q) continue;
    p.keys.forEach((b, i) => { if (b && q.keys[i]) take(b.action, q.keys[i].action); });
    p.knobs.forEach((k, i) => {
      const nk = q.knobs[i];
      if (!k || !nk) return;
      if (k.plugin && nk.plugin && k.plugin.uuid === nk.plugin.uuid) { k.plugin.settings = nk.plugin.settings; k.plugin.state = nk.plugin.state; }
      take(k.press, nk.press);
    });
  }
}

// ------------------------------------------------------------ device / updates
let deviceName = null;
function setDevice(name) {
  deviceName = name || null;
  const text = name ? `${name} connected` : "Keyboard not found";
  $("#device-pill").className = "status " + (name ? "on" : "off");
  $("#device-pill").title = text;
  $("#device-text").textContent = text;
  renderDevicePane();
}

// Settings > Keyboard: the connection box (icon, name, status pill), like a connected account.
function renderDevicePane() {
  const pill = $("#set-dev-pill");
  if (!pill) return;
  const on = !!deviceName;
  $("#set-dev-name").textContent = deviceName || "K1 Pro";
  $("#set-dev-detail").textContent = on
    ? "Connected over USB. Your keys, knobs and lighting are live."
    : "Plug the keyboard in. If it is plugged in, try another USB port or close the Stream Dock app.";
  pill.className = "pill status " + (on ? "on" : "off");
  pill.textContent = on ? "Connected" : "Not found";
}

// Settings > Plugins & Stream Dock: the plugin host and the Mirabox app, each as a status box.
function renderPluginsPane() {
  const pill = $("#set-pl-pill");
  if (!pill) return;
  const n = plugins.plugins.length;
  const needNode = plugins.plugins.some((p) => p.needsNode);
  const missingNode = needNode && !plugins.hasNode;
  $("#set-pl-detail").textContent = (n ? `${n} installed` : "None installed yet") + (missingNode ? " · some need Node.js" : plugins.hasNode ? " · Node.js ready" : "");
  pill.className = "pill status " + (missingNode ? "warn" : n ? "on" : "off");
  pill.textContent = missingNode ? "Needs Node.js" : n ? "Ready" : "No plugins";
  const found = !!bootInfo?.streamdockFound;
  $("#set-sd-detail").textContent = found
    ? "Found on this PC. You can bring its scenes and plugins over."
    : "Not on this PC. You can still import a backup file or a copied folder.";
  const sp = $("#set-sd-pill");
  sp.className = "pill status " + (found ? "on" : "off");
  sp.textContent = found ? "Found" : "Not found";
  $("#set-sd-copy").disabled = !plugins.streamdockPlugins;
  $("#set-sd-copy").title = plugins.streamdockPlugins ? "" : "No Stream Dock plugins found on this PC";
}

let upd = { state: "idle" };
const mb = (n) => (n / 1048576).toFixed(1);
function ago(sec) {
  if (!sec) return "never";
  const d = Math.max(0, Date.now() / 1000 - sec);
  if (d < 60) return "just now";
  if (d < 3600) return `${Math.round(d / 60)} min ago`;
  if (d < 86400) return `${Math.round(d / 3600)} h ago`;
  return `${Math.round(d / 86400)} days ago`;
}

// Old "update" event (UpdateInfo) — kept for the tray; the banner follows update-status.
function setUpdate(info) {
  updateInfo = info;
}

function setUpdStatus(u) {
  upd = u || { state: "idle" };
  if (upd.info) updateInfo = upd.info;
  const v = upd.info?.latest;
  const pct = upd.total ? Math.round((upd.downloaded / upd.total) * 100) : null;
  // Banner
  const show = ["available", "downloading", "ready", "installing"].includes(upd.state) && v;
  const banner = $("#update-banner");
  const wasHidden = banner.classList.contains("hidden");
  banner.classList.toggle("hidden", !show);
  if (show && wasHidden) Motion.enter(banner, { kind: "riseSm" });
  document.body.classList.toggle("has-banner", !!show);
  if (show) {
    const btn = $("#update-install");
    $("#update-bar").classList.toggle("hidden", upd.state !== "downloading");
    $("#update-fill").style.setProperty("--p", (pct ?? 10) / 100);
    btn.disabled = upd.state === "downloading" || upd.state === "installing";
    if (upd.state === "available") { $("#update-text").textContent = `LiteDock ${v} is available (you have ${upd.info.current}).`; btn.textContent = "Download & install"; }
    if (upd.state === "downloading") { $("#update-text").textContent = `Downloading LiteDock ${v}… ${pct != null ? pct + "%" : mb(upd.downloaded) + " MB"}`; btn.textContent = "Downloading…"; }
    if (upd.state === "ready") { $("#update-text").textContent = `LiteDock ${v} is ready.` + (upd.mode === "auto" ? " It installs by itself when you close the editor." : ""); btn.textContent = "Restart now"; }
    if (upd.state === "installing") { $("#update-text").textContent = `Installing LiteDock ${v}…`; btn.textContent = "Installing…"; }
  }
  $("#set-upd-dot")?.classList.toggle("hidden", !show);
  renderUpdPane();
}

function renderUpdPane() {
  if (!$("#upd-card")) return;
  const v = upd.info?.latest;
  const pct = upd.total ? Math.round((upd.downloaded / upd.total) * 100) : null;
  const card = $("#upd-card"), icon = $("#upd-icon"), main = $("#upd-main");
  let title = "You're up to date", sub = `LiteDock ${version} · checked ${ago(upd.lastChecked)}`, ic = "check", cls = "ok", btn = "Check now", notes = false;
  switch (upd.state) {
    case "checking": title = "Checking for updates…"; ic = "sync"; cls = "busy"; btn = "Checking…"; break;
    case "available": title = `LiteDock ${v} is available`; sub = `You have ${version}.`; ic = "down"; cls = "new"; btn = "Download & install"; notes = true; break;
    case "downloading": title = `Downloading LiteDock ${v}`; sub = pct != null ? `${pct}% · ${mb(upd.downloaded)} of ${mb(upd.total)} MB` : `${mb(upd.downloaded)} MB`; ic = "down"; cls = "busy"; btn = "Downloading…"; notes = true; break;
    case "ready": title = `LiteDock ${v} is ready to install`; sub = upd.mode === "auto" ? "It installs by itself when you're not using LiteDock — or restart now." : "Restart LiteDock to finish."; ic = "star"; cls = "new"; btn = "Restart now"; notes = true; break;
    case "installing": title = `Installing LiteDock ${v}…`; sub = "LiteDock restarts in a moment."; ic = "sync"; cls = "busy"; btn = "Installing…"; break;
    case "error": title = "Couldn't check for updates"; sub = (upd.error || "") + ` · last try ${ago(upd.lastChecked)}`; ic = "alert"; cls = "err"; btn = "Try again"; break;
  }
  card.className = "upd-card " + cls;
  icon.replaceChildren(uiIcon(ic));
  $("#upd-title").textContent = title;
  $("#upd-sub").textContent = sub;
  main.textContent = btn;
  main.disabled = ["checking", "downloading", "installing"].includes(upd.state);
  $("#upd-notes").classList.toggle("hidden", !notes);
  $("#upd-bar").classList.toggle("hidden", upd.state !== "downloading");
  $("#upd-fill").style.setProperty("--p", (pct ?? 8) / 100);
  document.querySelectorAll("#upd-modes input").forEach((r) => (r.checked = r.value === (upd.mode || cfg.settings.updateMode || "auto")));
  document.querySelectorAll("#upd-every button").forEach((b) => b.classList.toggle("on", +b.dataset.h === (cfg.settings.updateEveryHours || 6)));
}

async function checkUpdate(manual) {
  const btn = $("#btn-check-update");
  if (btn.disabled) return; // a check is already running
  btn.disabled = true;
  btn.classList.add("busy");
  btn.setAttribute("aria-busy", "true");
  try {
    const st = await invoke("check_update");
    setUpdStatus(st);
    if (manual && st.state === "latest") toast(`You're up to date (v${version}).`);
  } catch (e) {
    if (manual) toast(String(e), true);
  } finally {
    btn.disabled = false;
    btn.classList.remove("busy");
    btn.removeAttribute("aria-busy");
  }
}

async function installUpdate() {
  try {
    if (upd.state === "available" && upd.mode !== "notify" && upd.mode !== "off") {
      await invoke("check_update"); // starts the download; banner shows progress
      return;
    }
    await invoke("install_update");
  } catch (e) {
    toast(String(e), true);
  }
}

// ------------------------------------------------------------ plugins
// Installed-plugin count next to Plugins in the navigation (hidden when there are none).
function syncPluginCount() {
  const n = plugins.plugins?.length || 0;
  const c = $("#nav-plugins");
  c.replaceChildren(...(n ? [h("span", { class: "num-trim" }, String(n))] : []));
  c.classList.toggle("hidden", !n);
}
async function refreshPlugins() {
  plugins = await call("list_plugins");
  syncPluginCount();
  renderLibrary();
  renderPluginList();
}

async function installPlugin(folder) {
  let name;
  try { name = await invoke("install_plugin", { folder }); } catch (e) { linkMsg(String(e), "err"); toast(String(e), true); return; }
  if (name) {
    toast(`Installed ${name}`);
    await afterInstall([name]);
  }
}

function linkMsg(text, kind = "") {
  const m = $("#pl-url-msg");
  m.textContent = text;
  m.className = "pl-msg" + (kind ? " " + kind : "") + (text ? "" : " hidden");
}

let onPluginsInstalled = null;
async function afterInstall(names) {
  await refreshPlugins();
  renderAll();
  onPluginsInstalled?.();
  await loadPreviews();
  linkMsg(`Installed ${names.join(", ")}. Its actions are in the library on the right.`, "ok");
}

async function installFromLink() {
  const input = $("#pl-url");
  const url = input.value.trim();
  if (!url) return input.focus();
  const go = $("#pl-url-go");
  go.disabled = true;
  linkMsg("Downloading…");
  try {
    const r = await invoke("install_plugin_link", { url });
    if (r.openedStore) linkMsg("Opened in the store window — sign in there if asked, then press Get / Download.");
    else { input.value = ""; await afterInstall(r.installed); }
  } catch (e) {
    linkMsg(String(e), "err");
  } finally {
    go.disabled = false;
  }
}

function openPluginsDialog(focusLink = false) {
  linkMsg("");
  refreshPlugins().then(() => Motion.stagger($("#pl-list").children)).catch(() => {});
  const d = $("#plugins-dlg");
  if (!d.open || d._closing) d.showModal();
  if (focusLink) $("#pl-url").focus();
}

function renderPluginList() {
  const ul = $("#pl-list");
  ul.replaceChildren();
  const node = $("#pl-node");
  const needNode = plugins.plugins.some((p) => p.needsNode);
  node.classList.toggle("hidden", !(needNode && !plugins.hasNode));
  if (needNode && !plugins.hasNode) {
    const btn = h("button", { class: "small primary" }, "Get Node.js (≈30 MB)");
    btn.onclick = async () => { btn.disabled = true; btn.textContent = "Downloading…"; try { await call("get_node"); await refreshPlugins(); toast("Node.js installed."); } catch { btn.disabled = false; btn.textContent = "Get Node.js (≈30 MB)"; } };
    node.replaceChildren(h("span", {}, "Some plugins need Node.js, which isn't on this PC. "), btn);
  }
  if (!plugins.plugins.length) ul.append(h("li", { class: "muted" }, "No plugins yet. Paste a link above or browse a store to add one."));
  for (const p of plugins.plugins) {
    const kind = { node: "Node.js", exe: "Program", html: "Web", hotkeys: "Hotkeys" }[p.kind] || p.kind;
    ul.append(h("li", {},
      p.iconUrl ? h("img", { src: p.iconUrl, loading: "lazy", decoding: "async", alt: "" }) : h("span", { class: "lib-icon svg", html: iconSvg("plugin") }),
      h("div", { class: "pl-main" }, h("b", {}, p.name), h("div", { class: "muted small-text" }, `${p.actions.length} actions · ${kind}${p.version ? " · v" + p.version : ""}${p.author ? " · " + p.author : ""}`)),
      h("span", { class: "tag" }, p.source === "litedock" ? "LiteDock" : "Stream Dock folder"),
      p.source === "litedock" ? h("button", { class: "small ghost danger", onclick: async () => { if (!(await askConfirm({ title: `Remove ${p.name}?`, body: "Keys that use this plugin stop working until you install it again.", ok: "Remove", danger: true }))) return; await call("remove_plugin", { uuid: p.uuid }); await refreshPlugins(); renderAll(); } }, "Remove") : null));
  }
}

// ------------------------------------------------------------ dialogs
function setupDialogs(boot) {
  document.querySelectorAll("dialog [data-close]").forEach((b) => (b.onclick = () => b.closest("dialog").close()));
  document.querySelectorAll("[data-url]").forEach((b) => (b.onclick = () => call("open_url", { url: b.dataset.url })));

  // Settings is a page inside the main window (a view, like the deck and the keyboard), not a dialog.
  const sd = $("#settings-view");
  const settingsShown = () => !sd.classList.contains("hidden");
  window.settingsShown = settingsShown;
  let showView = () => {}; // set below, with the view switching
  let lastEditorView = store.get("view", "deck") === "keyboard" ? "keyboard" : "deck";
  const tabs = [...sd.querySelectorAll(".set-nav [data-pane]")];
  const search = $("#set-search");
  let current = "general";
  const pane = (name) => {
    current = name;
    if (search.value) clearSearch();
    tabs.forEach((x) => { const on = x.dataset.pane === name; x.classList.toggle("on", on); x.setAttribute("aria-selected", on); x.tabIndex = on ? 0 : -1; });
    // Narrow windows show the pages as one scrolling row: keep the chosen one in view.
    if (settingsShown()) tabs.find((t) => t.dataset.pane === name)?.scrollIntoView({ block: "nearest", inline: "nearest" });
    sd.querySelectorAll(".set-pane").forEach((x) => x.classList.toggle("on", x.dataset.pane === name));
    $("#set-main").scrollTop = 0;
    if (name === "updates") invoke("update_status").then(setUpdStatus).catch(() => {});
    if (name === "logs") loadLog();
    if (name === "device") renderDevicePane();
    if (name === "plugins") { renderPluginsPane(); refreshPlugins().then(renderPluginsPane).catch(() => {}); }
  };
  tabs.forEach((x) => (x.onclick = () => pane(x.dataset.pane)));
  // Arrow keys / Home / End move between sections, like any tab list.
  sd.querySelector(".set-tabs").addEventListener("keydown", (e) => {
    const i = tabs.indexOf(document.activeElement);
    if (i < 0) return;
    const to = { ArrowDown: i + 1, ArrowRight: i + 1, ArrowUp: i - 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1 }[e.key];
    if (to == null) return;
    e.preventDefault();
    const t = tabs[(to + tabs.length) % tabs.length];
    t.focus();
    pane(t.dataset.pane);
  });

  // ---- instant search over titles, descriptions and keywords
  const words = (q) => q.toLowerCase().split(/\s+/).filter(Boolean);
  const hits = (text, ws) => { const t = text.toLowerCase(); return ws.every((w) => t.includes(w)); };
  function clearSearch() {
    search.value = "";
    runSearch.sig = null;
    sd.classList.remove("searching");
    sd.querySelectorAll(".s-miss").forEach((x) => x.classList.remove("s-miss"));
    sd.querySelectorAll(".s-hit").forEach((x) => x.classList.remove("s-hit"));
    tabs.forEach((x) => x.classList.remove("hit"));
    $("#set-noresults").classList.add("hidden");
  }
  function runSearch() {
    const ws = words(search.value);
    if (!ws.length) { const keep = current; clearSearch(); pane(keep); return; }
    sd.classList.add("searching");
    let total = 0;
    sd.querySelectorAll(".set-pane").forEach((p) => {
      const paneText = p.querySelector("h2")?.textContent || "";
      let paneHits = 0;
      p.querySelectorAll(".set-group").forEach((g) => {
        const head = `${paneText} ${g.querySelector(":scope > h3")?.textContent || ""} ${g.dataset.k || ""}`;
        const units = [...g.querySelectorAll("[data-k]")];
        let n = 0;
        if (units.length) {
          const all = hits(head, ws);
          for (const u of units) {
            // s-hit marks rows that match by their own words (not only because the card's title did).
            const own = hits(`${u.dataset.k} ${u.textContent}`, ws);
            const ok = all || hits(`${head} ${u.dataset.k} ${u.textContent}`, ws);
            u.classList.toggle("s-miss", !ok);
            u.classList.toggle("s-hit", own);
            n += ok ? 1 : 0;
          }
        } else n = hits(`${head} ${g.textContent}`, ws) ? 1 : 0;
        g.classList.toggle("s-miss", !n);
        paneHits += n;
      });
      p.classList.toggle("s-miss", !paneHits);
      tabs.find((t) => t.dataset.pane === p.dataset.pane)?.classList.toggle("hit", paneHits > 0);
      total += paneHits;
    });
    $("#set-noresults").classList.toggle("hidden", total > 0);
    $("#set-main").scrollTop = 0;
    // A quick fade when the set of results changes (not on every key press that keeps the same ones).
    const sig = [...sd.querySelectorAll(".s-miss")].length + ":" + total;
    if (sig !== runSearch.sig) Motion.enter($("#set-main"), { kind: "fade", speed: "fast" });
    runSearch.sig = sig;
  }
  search.oninput = runSearch;
  search.onkeydown = (e) => {
    if (e.key === "Escape" && search.value) { e.preventDefault(); e.stopPropagation(); const keep = current; clearSearch(); pane(keep); }
    if (e.key === "Enter") { const first = sd.querySelector(".set-pane:not(.s-miss) [data-k]:not(.s-miss) input, .set-pane:not(.s-miss) [data-k]:not(.s-miss) button"); first?.focus(); }
  };
  // Esc clears an active search first, then goes back to the editor. A dialog open on top (a confirm, the
  // plugins window) handles its own Esc.
  const dialogOnTop = () => !!document.querySelector("dialog[open]");
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || !settingsShown() || dialogOnTop() || e.defaultPrevented) return;
    e.preventDefault();
    if (search.value) { const keep = current; clearSearch(); pane(keep); search.focus(); return; }
    leaveSettings();
  });
  document.addEventListener("keydown", (e) => {
    if (!settingsShown() || dialogOnTop()) return;
    if ((e.ctrlKey && e.key.toLowerCase() === "f") || (e.key === "/" && !/^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName))) { e.preventDefault(); search.focus(); search.select(); }
  });
  // Leaving the Settings page: drop the search, stop the "Saved" note.
  const settingsLeft = () => { if (search.value) clearSearch(); onSaved = null; };

  // ---- "Saved" confirmation after a setting is written
  let savedT = 0;
  const showSaved = () => {
    const el = $("#set-saved");
    el.classList.add("on");
    clearTimeout(savedT);
    savedT = setTimeout(() => el.classList.remove("on"), 1400);
  };

  window.openSettings = (name = current) => {
    const s = cfg.settings;
    renderBrightness();
    $("#set-animations").checked = s.animations;
    $("#set-autostart").checked = s.startWithWindows;
    $("#set-startmin").checked = s.openEditorOnStart === false;
    $("#set-whatsnew").checked = s.showWhatsNew !== false;
    renderGlass();
    $("#set-motion").checked = Theme.reduceMotionSetting();
    $("#set-mono").checked = Theme.mono();
    syncUpdDeps();
    renderAdmin();
    renderAppearance();
    renderZoom();
    $("#set-datadir").textContent = boot.dataDir;
    $("#about").textContent = `Version ${version} · ${boot.portable ? "portable copy" : "installed"} · data in ${boot.dataDir}`;
    pane(name);
    const wasShown = settingsShown();
    // Always switch: Settings can still be on screen while it fades out after Esc, and a switch away that
    // is still running would otherwise hide it right after this reopened it.
    showView("settings");
    if (!wasShown) {
      // A hidden page keeps its old scroll, and pane() can't reset it while hidden: start at the top.
      $("#set-main").scrollTop = 0;
      tabs.find((t) => t.dataset.pane === name)?.scrollIntoView({ block: "nearest", inline: "nearest" });
    }
  };
  // Done (or Esc) goes back to the view you came from.
  const leaveSettings = () => showView(lastEditorView);
  window.openEditorView = (v) => showView(v);
  $("#set-done").onclick = leaveSettings;
  // "How often to check" only matters while LiteDock checks by itself.
  function syncUpdDeps() {
    const off = (cfg.settings.updateMode || (cfg.settings.autoUpdate === false ? "notify" : "auto")) === "off";
    const row = $("#upd-every-row");
    row.classList.toggle("dep-off", off);
    row.querySelectorAll("button").forEach((b) => (b.disabled = off));
    $("#upd-every-hint").textContent = off ? "Turned off: LiteDock won't check by itself. You can still check by hand above." : "Also checked shortly after LiteDock starts.";
  }
  document.querySelectorAll("#set-glass button").forEach((b) => (b.onclick = () => {
    const m = Theme.setGlass(b.dataset.glass);
    cfg.settings.glass = m; // config.json, so the tray menu and the next start use it too
    save(false);
    renderGlass();
    showSaved();
  }));
  // Live while dragging; the write to config.json is debounced by save().
  $("#set-strength").oninput = (e) => {
    const v = Theme.setGlassStrength(e.target.value);
    cfg.settings.glassStrength = v;
    $("#set-strength-val").textContent = v + "%";
    save(false);
  };
  $("#set-strength").onchange = () => showSaved();
  $("#set-motion").onchange = (e) => { Theme.setReduceMotion(e.target.checked); showSaved(); };
  $("#set-mono").onchange = (e) => { Theme.setMono(e.target.checked); showSaved(); };
  const setSetting = (k, v) => { cfg.settings[k] = v; save(false); };
  setupAppearance();
  setupZoom();
  $("#set-admin-btn").onclick = restartAsAdmin;
  $("#set-brightness").oninput = (e) => setBrightness(Number(e.target.value));
  $("#set-animations").onchange = (e) => setSetting("animations", e.target.checked);
  $("#set-autostart").onchange = (e) => setSetting("startWithWindows", e.target.checked);
  // "Start minimized" is the opposite of the stored openEditorOnStart, so existing choices carry over.
  $("#set-startmin").onchange = (e) => setSetting("openEditorOnStart", !e.target.checked);
  $("#set-whatsnew").onchange = (e) => setSetting("showWhatsNew", e.target.checked);
  document.querySelectorAll("#upd-modes input").forEach((r) => (r.onchange = async () => {
    cfg.settings.updateMode = r.value;
    cfg.settings.autoUpdate = r.value === "auto";
    syncUpdDeps();
    save(false);
    await flushSave();
    // Switching to a downloading mode with an update waiting starts the download.
    if ((r.value === "auto" || r.value === "download") && upd.state === "available") invoke("check_update").catch(() => {});
    setUpdStatus(await invoke("update_status"));
  }));
  document.querySelectorAll("#upd-every button").forEach((b) => (b.onclick = async () => {
    setSetting("updateEveryHours", +b.dataset.h);
    await flushSave();
    setUpdStatus(await invoke("update_status"));
  }));
  $("#upd-main").onclick = () => (upd.state === "available" || upd.state === "ready" ? installUpdate() : checkUpdate(true));
  $("#upd-notes").onclick = () => updateInfo && showReleaseNotes(updateInfo);
  $("#set-changelog").onclick = async () => showWhatsNew(await call("changelog"), { title: "Changelog", sub: `You have v${version}`, markSeen: false });
  const goKeyboard = () => showView("keyboard");
  $("#set-go-kbd").onclick = goKeyboard;
  $("#set-go-kbd2").onclick = goKeyboard;
  // Pick the keyboard log first, so the Troubleshooting page loads only that one.
  $("#set-dev-log").onclick = () => { document.querySelector('#log-pick button[data-log="device.log"]')?.click(); pane("logs"); };
  $("#set-pl-open").onclick = () => openPluginsDialog();
  $("#set-pl-folder").onclick = () => call("open_plugins_folder");
  $("#set-sd-import").onclick = () => $("#btn-import").click();
  $("#set-sd-copy").onclick = async () => {
    // call() already shows and logs a failure; don't let it surface again as an unhandled error
    try { const n = await call("copy_streamdock_plugins"); toast(n ? `Copied ${n} plugin(s) into LiteDock.` : "Nothing new to copy."); } catch { return; }
    await refreshPlugins().catch(() => {});
    renderPluginsPane();
  };
  $("#btn-export").onclick = async () => { await flushSave(); const p = await call("export_backup"); if (p) toast("Backup saved to " + p); };
  $("#btn-restore").onclick = async () => {
    if (!(await askConfirm({ title: "Restore a backup?", body: "Restoring replaces all your current scenes, pages and keys with the ones in the file. Consider saving a backup first.", ok: "Choose file and restore", danger: true }))) return;
    const r = await call("import_backup");
    if (r) { cfg = r.config; st = r.state; sel = { kind: "key", index: 0 }; syncTheme(); renderAll(); await loadPreviews(); toast("Backup restored."); }
  };
  $("#btn-datadir").onclick = () => call("open_data_folder");
  $("#btn-github").onclick = () => call("open_url", { url: "https://github.com/ISdook/LiteDock" });
  setupLogPane(boot);

  $("#btn-plugins").onclick = () => openPluginsDialog();
  // Switching views: the old view fades out (transform + opacity only), then the new one fades up into place.
  // The old view is hidden only after its exit has played, and every path ends with the shown view cleared of
  // scripted animations (Motion.clear), so it always rests fully visible. A newer switch takes over cleanly:
  // `viewSeq` drops the older one, and clicking back during an exit simply restores the view that was leaving.
  let viewSeq = 0;
  let viewMovingT = 0;
  const VIEWS = { deck: "#deck-view", keyboard: "#kb-view", settings: "#settings-view" };
  showView = async (v) => {
    if (!VIEWS[v]) v = "deck";
    const next = $(VIEWS[v]);
    const others = Object.keys(VIEWS).filter((k) => k !== v).map((k) => $(VIEWS[k]));
    const n = ++viewSeq;
    const wasSettings = settingsShown();
    document.querySelectorAll("#viewseg button").forEach((b) => { const on = b.dataset.view === v; if (b.classList.contains("on") !== on) b.classList.toggle("on", on); b.setAttribute("aria-selected", on); });
    if (v === "settings") onSaved = showSaved;
    else {
      store.set("view", v); // the editor reopens on the deck or the keyboard, never on Settings
      lastEditorView = v;
      if (wasSettings) settingsLeft();
    }
    if (!next.classList.contains("hidden")) {
      // Already the shown view, or one still fading out after a quick click away and back.
      Motion.clear(next);
      for (const o of others) if (!o.classList.contains("hidden")) { o.classList.add("hidden"); Motion.clear(o); }
      document.documentElement.classList.remove("view-moving");
      return;
    }
    const order = Object.keys(VIEWS);
    const from = others.findIndex((o) => !o.classList.contains("hidden"));
    const fwd = from < 0 || order.indexOf(v) > order.filter((k) => k !== v).map((k) => order.indexOf(k))[from];
    const leaving = others.filter((o) => !o.classList.contains("hidden"));
    // While views fade, glass panels skip their edge lens (an SVG filter redrawn every frame under a
    // moving layer); found by the stress test as stutter in Dark Liquid Glass. Back on when the switch ends.
    document.documentElement.classList.add("view-moving");
    clearTimeout(viewMovingT);
    if (leaving.length) {
      await Promise.all(leaving.map((o) => Motion.exit(o, { kind: "fade", speed: "exit" })));
      if (n !== viewSeq) return;
    }
    for (const o of leaving) { o.classList.add("hidden"); Motion.clear(o); } // drop held exit frames
    if (v !== "keyboard") window.LiteDockKeyboard?.hide();
    next.classList.remove("hidden");
    Motion.clear(next);
    if (v === "keyboard") window.LiteDockKeyboard?.show();
    const a = Motion.enter(next, { kind: fwd ? "next" : "prev", speed: "view" }); // from the side its tab is on
    const settle = () => { if (n === viewSeq) document.documentElement.classList.remove("view-moving"); };
    if (a) a.finished.then(settle, settle); else settle();
    viewMovingT = setTimeout(settle, 900); // backstop
  };
  document.querySelectorAll("#viewseg button").forEach((b) => (b.onclick = () => (b.dataset.view === "settings" ? window.openSettings() : showView(b.dataset.view))));
  if (store.get("view", "deck") === "keyboard") setTimeout(() => showView("keyboard"), 0);
  // The tray menu's Keyboard lighting and Settings items (also asked for before this window existed).
  const openView = (v) => (v === "settings" ? window.openSettings() : showView(v));
  listen("show-view", (e) => openView(e.payload));
  // Windows' Transparency effects switched while LiteDock runs: solid surfaces (or glass) right away.
  listen("os-transparency", (e) => { Theme.apply({ ...Theme.get(), transparency: !!e.payload }); if (window.settingsShown?.()) renderGlass(); });
  if (boot.openView) setTimeout(() => openView(boot.openView), 0);
  $("#pl-url-go").onclick = installFromLink;
  $("#pl-url").onkeydown = (e) => { if (e.key === "Enter") installFromLink(); };
  $("#pl-store-sd").onclick = () => call("open_store", { store: "streamdock" });
  $("#pl-store-elgato").onclick = () => call("open_store", { store: "elgato" });
  $("#pl-install").onclick = () => installPlugin(false);
  $("#pl-install-folder").onclick = () => installPlugin(true);
  $("#pl-folder").onclick = () => call("open_plugins_folder");
  $("#pl-copy").onclick = async () => { const n = await call("copy_streamdock_plugins"); toast(n ? `Copied ${n} plugin(s) into LiteDock.` : "Nothing new to copy."); await refreshPlugins(); };
  $("#lib-install").onclick = () => openPluginsDialog(true);
  $("#lib-more").onclick = () => call("open_store", { store: "streamdock" });

  const imp = $("#import-dlg");
  $("#sd-found").textContent = boot.streamdockFound ? "(found)" : "(not found on this PC)";
  $("#btn-import").onclick = () => {
    $("#import-form").classList.remove("hidden");
    $("#import-result").classList.add("hidden");
    $("#btn-do-import").classList.remove("hidden");
    imp.showModal();
  };
  $("#btn-do-import").onclick = async () => {
    await flushSave();
    const source = document.querySelector("input[name=src]:checked").value;
    const mode = document.querySelector("input[name=mode]:checked").value;
    const btn = $("#btn-do-import");
    btn.disabled = true;
    btn.textContent = "Importing…";
    try {
      const r = await call("import_streamdock", { source, mode, onlyK1: $("#only-k1").checked });
      if (!r) return;
      cfg = r.config;
      st = r.state;
      sel = { kind: "key", index: 0 };
      await refreshPlugins();
      renderAll();
      await loadPreviews();
      const rep = r.report;
      const res = $("#import-result");
      fill(res,
        h("p", {}, `Imported ${rep.scenes} scene(s), ${rep.pages} page(s) and ${rep.buttons} key(s).`),
        missingPluginsBox(rep.pluginActions),
        rep.warnings.length ? h("details", {}, h("summary", { class: "muted" }, `${rep.warnings.length} note(s)`), h("ul", {}, rep.warnings.map((u) => h("li", {}, u)))) : null,
        h("p", { class: "muted" }, "Tip: quit the Stream Dock app (and remove it from startup) so both apps don't fight over the keyboard."));
      $("#import-form").classList.add("hidden");
      res.classList.remove("hidden");
      btn.classList.add("hidden");
    } finally {
      btn.disabled = false;
      btn.textContent = "Import";
    }
  };
}

// Plugins an import needs that aren't installed, each with a button that finds it in the store.
function pluginOf(label) {
  const m = label.match(/^(.*?)\s*\(([^()]+)\)$/);
  return { name: m ? m[1] : "", uuid: m ? m[2] : label };
}
// Store search words for a plugin: "com.hotspot.streamdock.discord.mute" → "discord".
function storeQuery({ name, uuid }) {
  const skip = new Set(["com", "cn", "net", "org", "io", "dev", "pro", "hotspot", "streamdock", "mirabox", "elgato", "streamdeck", "plugin", "plugins", "sdplugin", "action", "actions"]);
  const parts = uuid.split(".").filter((p) => !skip.has(p.toLowerCase()));
  if (parts.length > 1) parts.pop(); // the last part names the action, not the plugin
  // What's left is usually "<developer>.<plugin>": search for the plugin part only.
  const words = (parts.pop() || "").replace(/([a-z])([A-Z])/g, "$1 $2").replace(/[-_]+/g, " ").trim();
  return words || name || uuid;
}
// Stream Dock's own built-in K1 Pro keys (com.hotspot.streamdock.device.*) that LiteDock
// doesn't know. They aren't plugins, so no store has them: they're only marked ⚠.
const isBuiltinDeviceKey = (uuid) => /^com\.hotspot\.streamdock\.device\./i.test(uuid || "");
// Why an action can't run here, or "" when it can (shown as ⚠ on keys and knobs).
function actionProblem(a) {
  if (!a || a.type !== "plugin" || findPluginAction(a.uuid)) return "";
  return isBuiltinDeviceKey(a.uuid) ? "Stream Dock built-in K1 Pro key that LiteDock doesn't support" : "Plugin not installed";
}
function knobProblem(k) {
  if (!k) return "";
  return [k.plugin ? { type: "plugin", ...k.plugin } : null, k.left, k.right, k.press].map(actionProblem).find(Boolean) || "";
}

function missingPluginsBox(labels) {
  const box = h("div", { class: "missing-box" });
  const render = () => {
    const missing = labels.map(pluginOf).filter((p) => !findPluginAction(p.uuid) && !isBuiltinDeviceKey(p.uuid));
    // One row per plugin (several actions can come from the same plugin).
    const rows = new Map();
    for (const p of missing) {
      const q = storeQuery(p);
      if (!rows.has(q)) rows.set(q, []);
      rows.get(q).push(p);
    }
    fill(box,
      labels.length ? h("p", { class: "muted" }, `${labels.length - missing.length} of ${labels.length} kinds of plugin action work with the plugins you have.`) : null,
      missing.length
        ? h("div", {},
            h("p", { class: "warn" }, "These keys need a plugin that isn't installed (marked ⚠ on the keys). Click Get to find it in the Stream Dock store — its Download button installs it straight into LiteDock:"),
            h("ul", { class: "missing-list" }, [...rows].map(([q, ps]) => h("li", {},
              h("div", { class: "grow" }, h("b", {}, q), h("div", { class: "muted small-text" }, ps.map((p) => p.name || p.uuid).join(", "))),
              h("button", { class: "small primary", onclick: () => call("open_store", { store: "streamdock", search: q }) }, "Get")))))
        : labels.length ? h("p", { class: "ok-text" }, "✓ Every plugin these keys use is installed.") : null);
  };
  render();
  // Re-check when a plugin gets installed (e.g. from the store window).
  onPluginsInstalled = render;
  return box;
}

// ------------------------------------------------------------ run as administrator
// Windows drops keys that a normal program sends to one running as administrator
// (many games and their anti-cheat do), so LiteDock's keys need it to run as admin too.
const restartAsAdmin = () => call("restart_as_admin");
async function renderAdmin() {
  const admin = await call("admin_status");
  $("#set-admin-state").textContent = admin
    ? "LiteDock is running as administrator — your keys work in every game."
    : "Needed only for games that run as administrator: Windows blocks keys sent to them from normal programs.";
  $("#set-admin-btn").classList.toggle("hidden", !!admin);
}
listen("input-blocked", (e) =>
  toast(`Windows blocked your key in ${e.payload.app} because it runs as administrator.`, true, { label: "Restart LiteDock as administrator", run: restartAsAdmin }));

// ------------------------------------------------------------ appearance (theme + accent)
const ACCENT_PRESETS = [
  ["#7389a9", "Steel blue (default)"], ["#7c5cff", "Violet"], ["#3b82f6", "Blue"], ["#06b6d4", "Cyan"], ["#10b981", "Green"], ["#84cc16", "Lime"],
  ["#f59e0b", "Amber"], ["#f97316", "Orange"], ["#ef4444", "Red"], ["#ec4899", "Pink"], ["#a855f7", "Purple"], ["#64748b", "Slate"],
];
const MODE_HINTS = {
  dark: "Deep navy glass with a soft warm glow behind the cards.",
  oled: "True black, with thin outlines between parts. In Liquid Glass the panels stay black with thin lit glass edges. Easiest on OLED screens.",
  glass: "Clear glass over a colourful backdrop that bends at the edges of every panel.",
};
const Theme = window.LiteDockTheme;
const GLASS_HINTS = {
  liquid: "Curved glass that bends the light along its edges, with lit rims and a soft shine under the pointer.",
  frosted: "Plain frosted glass, the look from LiteDock 0.5.5.",
  solid: "Solid surfaces with crisp outlines. Easiest to read, and the lightest on the graphics card.",
};
// Settings > Appearance > Material: Liquid Glass / Frosted / Solid.
function renderGlass() {
  const own = Theme.get().mode === "glass"; // the Liquid Glass theme is always Liquid Glass
  const m = own ? "liquid" : Theme.glass();
  document.querySelectorAll("#set-glass button").forEach((b) => {
    const on = b.dataset.glass === m;
    b.disabled = own && !on;
    b.classList.toggle("on", on);
    b.setAttribute("aria-checked", String(on));
  });
  // Glass strength only applies to Liquid Glass.
  const liquid = Theme.glassEffective() === "liquid";
  const sr = $("#set-strength"), sv = Theme.glassStrength();
  if (document.activeElement !== sr) sr.value = sv;
  sr.disabled = !liquid;
  $("#set-strength-row").classList.toggle("dep-off", !liquid);
  $("#set-strength-val").textContent = sv + "%";
  $("#set-strength-hint").textContent = liquid
    ? "How much Liquid Glass blurs, bends the light at its edges and glows. 50% is the standard look."
    : "Used with the Liquid Glass material.";
  $("#set-glass-hint").textContent = Theme.transparencyReduced()
    ? "Transparency effects are off in Windows, so LiteDock shows solid surfaces for now."
    : own ? "The Liquid Glass theme always uses Liquid Glass. Dark and OLED can use the others." : GLASS_HINTS[m] || "";
}
// Bring the page in line with the saved settings (after start-up, a backup restore…).
function syncTheme() {
  const s = cfg.settings;
  Theme.apply({ mode: Theme.MODES.includes(s.theme) ? s.theme : "dark", accent: s.accent || Theme.DEFAULT_ACCENT }); // old Light / System open as Dark
  // Material: config.json wins once one has been chosen; before that the old Glass effects switch counts.
  if (Theme.GLASS.includes(s.glass) && s.glass !== Theme.glass()) Theme.setGlass(s.glass);
  if (s.glassStrength != null && s.glassStrength !== Theme.glassStrength()) Theme.setGlassStrength(s.glassStrength);
}
function setTheme(mode, accent) {
  const s = cfg.settings;
  s.theme = mode;
  // The default colour is stored as "no custom colour".
  s.accent = accent && accent !== Theme.DEFAULT_ACCENT ? accent : null;
  Theme.apply({ mode, accent: accent || Theme.DEFAULT_ACCENT }); // instant, no reload
  save(false); // debounced write to config.json; the app also updates the window frame
  renderAppearance();
}
// Choosing a colour means wanting to see it: Mono glass (white controls) goes off.
function pickAccent(hex) {
  if (Theme.mono()) { Theme.setMono(false); $("#set-mono").checked = false; }
  setTheme(Theme.get().mode, hex);
}
function renderAppearance() {
  const t = Theme.get();
  document.querySelectorAll("#theme-modes .theme-mode").forEach((b) => b.classList.toggle("on", b.dataset.mode === t.mode));
  $("#theme-mode-hint").textContent = MODE_HINTS[t.mode] || "";
  renderGlass(); // the Liquid Glass theme fixes the material
  document.querySelectorAll("#accent-presets .accent-sw").forEach((b) => b.classList.toggle("on", !Theme.mono() && b.dataset.hex === t.accent));
  $("#accent-picker").value = t.accent;
  const hex = $("#accent-hex");
  if (document.activeElement !== hex) { hex.value = t.accent; hex.classList.remove("bad"); }
  $("#accent-reset").disabled = t.accent === Theme.DEFAULT_ACCENT;
}
// ---- zoom: the whole editor window bigger or smaller (WebView2's own zoom, saved in config.json)
const ZOOM_STEPS = [67, 75, 80, 90, 100, 110, 125, 140, 150];
const zoomNow = () => Math.min(150, Math.max(67, Number(cfg.settings.zoom) || 100));
function renderZoom() {
  const z = zoomNow();
  $("#zoom-val").replaceChildren(h("span", { class: "num-trim" }, z + "%"));
  $("#zoom-out").disabled = z <= ZOOM_STEPS[0];
  $("#zoom-in").disabled = z >= ZOOM_STEPS[ZOOM_STEPS.length - 1];
}
function setZoom(z, fromShortcut = false) {
  z = Math.min(150, Math.max(67, Math.round(z)));
  if (z === zoomNow()) { renderZoom(); return; }
  cfg.settings.zoom = z === 100 ? null : z;
  invoke("set_zoom", { percent: z }).catch(() => {});
  save(false);
  renderZoom();
  if (fromShortcut && !window.settingsShown?.()) toast(`Zoom ${z}%`);
}
function zoomStep(dir) {
  const z = zoomNow();
  const next = dir > 0 ? ZOOM_STEPS.find((s) => s > z) : [...ZOOM_STEPS].reverse().find((s) => s < z);
  if (next) setZoom(next, true);
}
function setupZoom() {
  $("#zoom-out").onclick = () => zoomStep(-1);
  $("#zoom-in").onclick = () => zoomStep(1);
  $("#zoom-val").onclick = () => setZoom(100);
  document.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey || e.defaultPrevented) return;
    if (document.activeElement?.classList.contains("recording")) return; // recording a hotkey for a key
    const k = e.key, c = e.code;
    const dir = k === "=" || k === "+" || c === "NumpadAdd" ? 1 : k === "-" || k === "_" || c === "NumpadSubtract" ? -1 : k === "0" || c === "Numpad0" ? 0 : null;
    if (dir == null) return;
    e.preventDefault();
    if (dir === 0) setZoom(100, true); else zoomStep(dir);
  });
  // Ctrl + wheel: one step per notch, however fast the wheel spins
  let wheelAt = 0;
  window.addEventListener("wheel", (e) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    const now = performance.now();
    if (now - wheelAt < 90 || !e.deltaY) return;
    wheelAt = now;
    zoomStep(e.deltaY < 0 ? 1 : -1);
  }, { passive: false });
  renderZoom();
}

function setupAppearance() {
  document.querySelectorAll("#theme-modes .theme-mode").forEach((b) => (b.onclick = () => setTheme(b.dataset.mode, Theme.get().accent)));
  fill($("#accent-presets"), ACCENT_PRESETS.map(([hex, name]) => h("button", { class: "accent-sw", "data-hex": hex, title: name, style: `background:${hex}`, onclick: () => pickAccent(hex) })));
  // The picker previews live while dragging; saving is debounced.
  $("#accent-picker").oninput = (e) => pickAccent(e.target.value.toLowerCase());
  const hex = $("#accent-hex");
  hex.oninput = () => {
    let v = hex.value.trim();
    if (v && !v.startsWith("#")) v = "#" + v;
    const ok = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.test(v) ? Theme.normalizeHex(v) : null;
    hex.classList.toggle("bad", !!hex.value.trim() && !ok);
    if (ok) pickAccent(ok);
  };
  hex.onblur = () => renderAppearance();
  hex.onkeydown = (e) => { if (e.key === "Enter") hex.blur(); };
  $("#accent-reset").onclick = () => setTheme(Theme.get().mode, Theme.DEFAULT_ACCENT);
  // The More menu can change the theme while Settings is open.
  Theme.onChange(() => { if (window.settingsShown?.()) renderAppearance(); });
}

// ------------------------------------------------------------ error log
let logName = "errors.log";
let logText = "";
let bootInfo = null;

function reportUrl(extra = "") {
  const title = encodeURIComponent("Problem: ");
  const body = encodeURIComponent(
    `**LiteDock version:** ${version} (${bootInfo?.portable ? "portable" : "installed"})\n\n` +
    `**What happened:**\n\n\n**Error log** (Settings → Error log → Copy, then paste here):\n\n` + (extra ? "```\n" + extra.slice(0, 1500) + "\n```\n" : ""));
  return `https://github.com/ISdook/LiteDock/issues/new?title=${title}&body=${body}`;
}

function colorLog(text) {
  return esc(text).split("\n").map((l) => {
    if (l.includes(" [CRASH] ")) return `<span class="l-crash">${l}</span>`;
    if (l.includes(" [ERROR] ")) return `<span class="l-err">${l}</span>`;
    if (l.includes(" [WARN] ")) return `<span class="l-warn">${l}</span>`;
    if (l.startsWith("=== ")) return `<span class="l-head">${l}</span>`;
    return l;
  }).join("\n");
}

async function loadLog() {
  let v;
  try { v = await invoke("read_log", { name: logName }); } catch (e) { toast(String(e), true); return; }
  logText = v.text;
  const view = $("#log-view");
  view.innerHTML = v.text.trim() ? colorLog(v.text) : `<span class="muted">${logName === "errors.log" ? "Nothing here — no errors or crashes so far." : "This log is empty."}</span>`;
  view.scrollTop = view.scrollHeight;
  if (logName !== "errors.log") return;
  const card = $("#log-card");
  const n = v.errors + v.crashes;
  card.className = "upd-card " + (v.crashes ? "err" : n ? "err" : "ok");
  $("#log-icon").replaceChildren(uiIcon(n ? "alert" : "check"));
  $("#log-title").textContent = v.crashes
    ? `${v.crashes} crash${v.crashes > 1 ? "es" : ""}${v.errors ? ` and ${v.errors} error${v.errors > 1 ? "s" : ""}` : ""} logged`
    : v.errors ? `${v.errors} error${v.errors > 1 ? "s" : ""} logged` : "No problems logged";
  $("#log-sub").textContent = v.bytes ? v.path : "Errors and crashes will be saved here so they can be fixed.";
}

function setupLogPane(boot) {
  bootInfo = boot;
  $("#set-log-dot").classList.toggle("hidden", !boot.lastCrash);
  document.querySelectorAll("#log-pick button").forEach((b) => (b.onclick = () => {
    logName = b.dataset.log;
    document.querySelectorAll("#log-pick button").forEach((x) => x.classList.toggle("on", x === b));
    loadLog();
  }));
  $("#log-refresh").onclick = loadLog;
  $("#log-open").onclick = () => call("open_log", { name: logName });
  $("#log-copy").onclick = async () => {
    const text = `LiteDock ${version} (${boot.portable ? "portable" : "installed"}) — ${logName}\n` + logText.split("\n").slice(-300).join("\n");
    try { await navigator.clipboard.writeText(text); toast("Log copied — paste it into your report."); }
    catch { const r = document.createRange(); r.selectNodeContents($("#log-view")); getSelection().removeAllRanges(); getSelection().addRange(r); toast("Press Ctrl+C to copy the selected log."); }
  };
  $("#log-clear").onclick = async () => {
    if (!(await askConfirm({ title: "Clear the error log?", body: "The saved errors and crashes are deleted. The keyboard and plugin logs stay.", ok: "Clear log", danger: true }))) return;
    await call("clear_error_log");
    $("#set-log-dot").classList.add("hidden");
    boot.lastCrash = null;
    if (logName === "errors.log") loadLog();
    toast("Error log cleared.");
  };
  $("#log-report").onclick = () => call("open_url", { url: reportUrl() });
}

/// Resolves when the notice is closed; true when the user went to the error log.
function showCrashNotice(c) {
  return new Promise((done) => {
    const d = $("#crash-dlg");
    let toLog = false;
    $("#crash-when").textContent = c.when ? `Last time, on ${c.when}.` : "";
    $("#crash-what").textContent = c.what || "";
    $("#crash-ok").onclick = () => d.close();
    $("#crash-log").onclick = () => { toLog = true; d.close(); };
    $("#crash-report").onclick = () => call("open_url", { url: reportUrl(c.what) });
    d.onclose = () => {
      invoke("crash_seen").catch(() => {});
      $("#set-log-dot").classList.add("hidden");
      if (toLog) window.openSettings("logs");
      done(toLog);
    };
    d.showModal();
  });
}

// ------------------------------------------------------------ what's new
const cmpVer = (a, b) => {
  const pa = String(a).split(".").map(Number), pb = String(b).split(".").map(Number);
  for (let i = 0; i < 3; i++) if ((pa[i] || 0) !== (pb[i] || 0)) return (pa[i] || 0) - (pb[i] || 0);
  return 0;
};
const esc = (t) => t.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const inlineMd = (t) => esc(t).replace(/\*\*(.+?)\*\*/g, "<b>$1</b>").replace(/`(.+?)`/g, "<code>$1</code>").replace(/(^|[^*])\*([^*]+?)\*/g, "$1<i>$2</i>");

function showWhatsNew(entries, { title, sub, markSeen }) {
  const body = $("#wn-body");
  body.innerHTML = "";
  for (const e of entries) {
    const sec = document.createElement("section");
    sec.className = "wn-ver";
    sec.innerHTML = `<div class="wn-vhead"><b>v${esc(e.version)}</b>${e.date ? `<span class="muted">${esc(e.date)}</span>` : ""}</div>` +
      `<ul>${e.items.map((i) => `<li>${inlineMd(i)}</li>`).join("")}</ul>`;
    body.append(sec);
  }
  $("#wn-title").textContent = title;
  $("#wn-sub").textContent = sub || "";
  $("#wn-ok").onclick = () => { $("#whatsnew-dlg").close(); };
  $("#whatsnew-dlg").onclose = () => { if (markSeen) invoke("changelog_seen").catch(() => {}); };
  $("#wn-all").onclick = async () => {
    const all = await call("changelog");
    showWhatsNew(all, { title: "Changelog", sub: "Every LiteDock version", markSeen });
  };
  if (!$("#whatsnew-dlg").open || $("#whatsnew-dlg")._closing) $("#whatsnew-dlg").showModal();
}

async function maybeShowWhatsNew(since) {
  if (since == null) return;
  if (cfg.settings.showWhatsNew === false) return invoke("changelog_seen").catch(() => {});
  const all = await call("changelog");
  // Everything newer than the version last seen (just this one on a first run).
  let list = since ? all.filter((e) => cmpVer(e.version, since) > 0 && cmpVer(e.version, version) <= 0) : all.filter((e) => e.version === version);
  if (!list.length) list = all.filter((e) => e.version === version);
  if (!list.length) return invoke("changelog_seen").catch(() => {});
  showWhatsNew(list, {
    title: since ? `Updated to v${version}` : `Welcome to LiteDock v${version}`,
    sub: since ? `Here's what changed since v${since}.` : "Here's what's in this version.",
    markSeen: true,
  });
}

// Notes of a version that isn't installed yet (from its GitHub release).
function showReleaseNotes(info) {
  const items = String(info.notes || "").split(/\r?\n/).map((l) => l.trim()).filter((l) => l.startsWith("- ") || l.startsWith("* ")).map((l) => l.slice(2));
  if (!items.length) return call("open_url", { url: info.page });
  showWhatsNew([{ version: info.latest, date: "", items }], { title: `LiteDock v${info.latest}`, sub: `Available now — you have v${info.current}.`, markSeen: false });
}

// ------------------------------------------------------------ boot
async function boot() {
  const b = await call("bootstrap");
  cfg = b.config;
  syncTheme();
  st = b.state;
  version = b.version;
  setDevice(b.device);
  setUpdate(b.update);
  setupDialogs(b);
  plugins = await call("list_plugins");
  syncPluginCount();

  document.querySelectorAll("#lib-tabs button").forEach((btn) => (btn.onclick = () => {
    libTab = btn.dataset.tab;
    document.querySelectorAll("#lib-tabs button").forEach((x) => x.classList.toggle("on", x === btn));
    renderLibrary("stagger");
  }));
  let libT = 0;
  $("#lib-search").oninput = (e) => {
    libSearch = e.target.value;
    clearTimeout(libT);
    libT = setTimeout(() => renderLibrary("fade"), libSearch ? 110 : 0); // redraw once typing pauses
  };
  $("#lib-search").onkeydown = (e) => { if (e.key === "Escape" && e.target.value) { clearTimeout(libT); e.target.value = ""; libSearch = ""; renderLibrary("fade"); } };

  $("#add-scene").onclick = addScene;
  $("#add-page").onclick = () => addPage();
  setupDeckBar();
  setupMenus();
  $("#btn-check-update").onclick = () => checkUpdate(true);
  $("#update-install").onclick = installUpdate;
  $("#update-notes").onclick = () => updateInfo && showReleaseNotes(updateInfo);
  $("#btn-whatsnew").onclick = async () => {
    showWhatsNew(await call("changelog"), { title: "Changelog", sub: `You have v${version}`, markSeen: false });
  };
  setTimeout(async () => {
    // A crash notice first; What's new waits for the next time if the user went to the log.
    if (b.lastCrash && (await showCrashNotice(b.lastCrash))) return;
    maybeShowWhatsNew(b.whatsNewSince);
  }, 600);

  await listen("location", async (e) => {
    if (e.payload.sceneId !== st.sceneId || e.payload.page !== st.page) {
      const was = st;
      st = e.payload;
      await showLocation(was);
    }
  });
  await listen("device", (e) => setDevice(e.payload));
  await listen("update", (e) => setUpdate(e.payload));
  await listen("update-status", (e) => setUpdStatus(e.payload));
  invoke("update_status").then(setUpdStatus).catch(() => {});
  setInterval(() => { if (window.settingsShown?.()) renderUpdPane(); }, 30000);
  await listen("check-update", () => checkUpdate(true));
  await listen("brightness", (e) => {
    cfg.settings.brightness = e.payload;
    renderBrightness(); // keep the sliders in step when a knob changes it
  });
  await listen("config", (e) => mergePluginState(e.payload));
  let refreshT = null;
  await listen("store-install", async (e) => {
    const r = e.payload;
    if (r.Ok) { await afterInstall(r.Ok); toast("Plugin installed from the store."); }
    else if (r.Err) linkMsg(r.Err, "err");
  });
  await listen("plugin-refresh", () => { clearTimeout(refreshT); refreshT = setTimeout(loadPreviews, 120); });
  await listen("input", (e) => {
    const p = e.payload;
    let el = null;
    if (p.kind === "key" && p.pressed) el = document.querySelector(`.key[data-i="${p.index}"]`);
    if (p.kind === "knobPress" || p.kind === "knobTurn") el = document.querySelector(`.knob[data-k="${p.knob}"]`);
    if (!el) return;
    el.classList.add("flash");
    if (p.kind === "knobTurn") { const cap = el.querySelector(".cap"); cap.style.transform = `rotate(${(cap._r = (cap._r || 0) + p.dir * 30)}deg)`; }
    setTimeout(() => el.classList.remove("flash"), 180);
  });
  await setupFileDrop();

  renderAll();
  renderLibrary();
  Motion.attach(document);
  Motion.ready();
  await loadPreviews();
}

window.addEventListener("beforeunload", () => { if (saveTimer) invoke("save_config", { config: cfg }); });
boot();
