"use strict";
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (s) => document.querySelector(s);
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
let sel = { kind: "key", index: 0 }; // selection in the editor
let previews = [];
let updateInfo = null;
let version = "";

// ------------------------------------------------------------ helpers
function toast(msg, err = false) {
  const t = $("#toast");
  t.textContent = msg;
  t.className = "toast" + (err ? " err" : "");
  clearTimeout(toast.t);
  toast.t = setTimeout(() => t.classList.add("hidden"), err ? 6000 : 2600);
}
async function call(cmd, args) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    toast(String(e), true);
    throw e;
  }
}
const scene = () => cfg.scenes.find((s) => s.id === st.sceneId) || cfg.scenes[0];
const page = () => scene().pages[Math.min(st.page, scene().pages.length - 1)];
const newId = () => Array.from(crypto.getRandomValues(new Uint8Array(8)), (b) => b.toString(16).padStart(2, "0")).join("");
const defaultKnobs = () => [
  { title: "Scenes", left: { type: "prevScene" }, right: { type: "nextScene" }, press: { type: "none" } },
  { title: "Volume", left: { type: "media", key: "volumeDown" }, right: { type: "media", key: "volumeUp" }, press: { type: "media", key: "mute" } },
  { title: "Pages", left: { type: "prevPage" }, right: { type: "nextPage" }, press: { type: "none" } },
];
const newButton = () => ({ title: "", titleColor: "#ffffff", titlePos: "bottom", image: null, imageFit: "fit", bgColor: "#000000", action: { type: "none" } });

let saveTimer = null;
function save(refresh = true) {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(async () => {
    st = { ...st, ...(await call("save_config", { config: cfg })) };
    if (refresh) await loadPreviews();
  }, 250);
}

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
  ["none", "Nothing"],
  ["hotkey", "Hotkey / shortcut"],
  ["open", "Open app / file"],
  ["website", "Open website"],
  ["text", "Type text"],
  ["media", "Media / volume"],
  ["command", "Run command"],
  ["nextPage", "Next page"],
  ["prevPage", "Previous page"],
  ["goToPage", "Go to page…"],
  ["nextScene", "Next scene"],
  ["prevScene", "Previous scene"],
  ["goToScene", "Go to scene…"],
  ["brightness", "Key brightness"],
];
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
    default: return { type };
  }
}

function actionSummary(a) {
  if (!a) return "";
  switch (a.type) {
    case "hotkey": return a.combos.map(comboText).join(", ");
    case "open": return a.path.split(/[\\/]/).pop();
    case "website": return a.url.replace(/^https?:\/\//, "");
    case "unsupported": return "⚠ " + (a.name || a.uuid);
    default: return (ACTIONS.find((x) => x[0] === a.type) || [, ""])[1];
  }
}

// ------------------------------------------------------------ action editor
function actionEditor(action, onChange, label) {
  const box = h("div", { class: "box" }, label ? h("b", {}, label) : null);
  const typeSel = h("select", {}, ACTIONS.map(([v, n]) => h("option", { value: v, selected: action.type === v }, n)));
  if (action.type === "unsupported") typeSel.prepend(h("option", { value: "unsupported", selected: true }, "Stream Dock plugin (not supported)"));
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
        const del = h("button", { class: "icon small", title: "Remove step", onclick: () => { action.combos.splice(i, 1); onChange(action, true); } }, "✕");
        box.append(h("div", { class: "combo" }, rec, action.combos.length > 1 ? del : null), mods);
      });
      box.append(h("button", { class: "small", onclick: () => { action.combos.push({ ctrl: false, shift: false, alt: false, win: false, vk: 0 }); onChange(action, true); } }, "+ Add another shortcut after this one"));
      break;
    }
    case "open": {
      const inp = h("input", { value: action.path, placeholder: "C:\\Path\\to\\program.exe" });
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
      s.onchange = () => set("key", s.value);
      box.append(s);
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
    case "unsupported":
      box.append(h("p", { class: "warn" }, `“${action.name || action.uuid}” came from a Stream Dock plugin or device-only feature that LiteDock can't run. Pick another action to replace it.`));
      break;
  }
  if (!["none", "unsupported"].includes(action.type)) {
    box.append(h("button", { class: "small", onclick: () => call("test_action", { action }) }, "▶ Test"));
  }
  return box;
}

// ------------------------------------------------------------ rendering
function renderScenes() {
  const ul = $("#scene-list");
  ul.replaceChildren();
  cfg.scenes.forEach((sc, i) => {
    const li = h("li", { class: sc.id === st.sceneId ? "active" : "" });
    const name = h("span", { class: "name" }, sc.name);
    const rename = () => {
      const inp = h("input", { value: sc.name });
      const done = () => { sc.name = inp.value.trim() || sc.name; save(false); renderScenes(); };
      inp.onkeydown = (e) => { if (e.key === "Enter") inp.blur(); if (e.key === "Escape") { inp.value = sc.name; inp.blur(); } };
      inp.onblur = done;
      name.replaceWith(inp);
      inp.focus();
      inp.select();
    };
    const tools = h("span", { class: "tools" },
      h("button", { title: "Move up", onclick: (e) => { e.stopPropagation(); if (i > 0) { [cfg.scenes[i - 1], cfg.scenes[i]] = [cfg.scenes[i], cfg.scenes[i - 1]]; save(false); renderScenes(); } } }, "↑"),
      h("button", { title: "Rename", onclick: (e) => { e.stopPropagation(); rename(); } }, "✎"),
      h("button", { title: "Duplicate", onclick: (e) => { e.stopPropagation(); const copy = JSON.parse(JSON.stringify(sc)); copy.id = newId(); copy.name += " copy"; copy.pages.forEach((p) => (p.id = newId())); cfg.scenes.splice(i + 1, 0, copy); save(false); renderScenes(); } }, "⧉"),
      h("button", { title: "Delete", class: "danger", onclick: (e) => {
        e.stopPropagation();
        if (cfg.scenes.length === 1) return toast("You need at least one scene.");
        if (!confirm(`Delete scene “${sc.name}”?`)) return;
        cfg.scenes.splice(i, 1);
        if (sc.id === st.sceneId) st.sceneId = cfg.scenes[0].id;
        save(); go(st.sceneId, 0);
      } }, "🗑"));
    li.append(name, tools);
    li.onclick = () => go(sc.id, 0);
    li.ondblclick = rename;
    ul.append(li);
  });
}

function renderPages() {
  const tabs = $("#page-tabs");
  tabs.replaceChildren();
  scene().pages.forEach((p, i) => {
    const x = h("span", { class: "x", title: "Delete page", onclick: (e) => {
      e.stopPropagation();
      if (scene().pages.length === 1) return toast("A scene needs at least one page.");
      if (!confirm(`Delete page ${i + 1}?`)) return;
      scene().pages.splice(i, 1);
      save();
      go(st.sceneId, Math.max(0, Math.min(st.page, scene().pages.length - 1)));
    } }, "✕");
    tabs.append(h("div", { class: "tab" + (i === st.page ? " active" : ""), onclick: () => go(st.sceneId, i) }, "Page " + (i + 1), x));
  });
}

function renderDeck() {
  const keys = $("#keys");
  keys.replaceChildren();
  page().keys.forEach((k, i) => {
    const img = previews[i];
    const el = h("div", { class: "key" + (k ? "" : " empty") + (sel.kind === "key" && sel.index === i ? " selected" : ""), draggable: !!k, "data-i": i, title: k ? actionSummary(k.action) : "Empty key" },
      img ? h("img", { src: img }) : null,
      h("span", { class: "badge" }, i + 1),
      k && k.action.type === "unsupported" ? h("span", { class: "warnbadge", title: "Not supported" }, "⚠") : null);
    el.onclick = () => { sel = { kind: "key", index: i }; renderDeck(); renderInspector(); };
    el.ondragstart = (e) => e.dataTransfer.setData("text/plain", String(i));
    el.ondragover = (e) => { e.preventDefault(); el.classList.add("drop"); };
    el.ondragleave = () => el.classList.remove("drop");
    el.ondrop = (e) => {
      e.preventDefault();
      const from = Number(e.dataTransfer.getData("text/plain"));
      const ks = page().keys;
      [ks[from], ks[i]] = [ks[i], ks[from]];
      [previews[from], previews[i]] = [previews[i], previews[from]];
      sel = { kind: "key", index: i };
      save();
      renderDeck();
      renderInspector();
    };
    keys.append(el);
  });
  const knobs = $("#knobs");
  knobs.replaceChildren();
  page().knobs.forEach((k, i) => {
    knobs.append(h("div", { class: "knob" + (sel.kind === "knob" && sel.index === i ? " selected" : ""), "data-k": i, onclick: () => { sel = { kind: "knob", index: i }; renderDeck(); renderInspector(); } },
      h("div", { class: "cap" }), h("div", { class: "label" }, (k && k.title) || "Knob " + (i + 1))));
  });
}

function renderInspector() {
  const box = $("#inspector");
  box.replaceChildren();
  const pg = page();
  if (sel.kind === "key") {
    const i = sel.index;
    const k = pg.keys[i];
    box.append(h("h3", {}, `Key ${i + 1}`));
    if (!k) {
      box.append(h("p", { class: "muted" }, "This key is empty."),
        h("button", { class: "primary", onclick: () => { pg.keys[i] = newButton(); save(); renderAll(); } }, "Set up this key"));
      return;
    }
    const prev = h("img", { class: "preview", src: previews[i] || "" });
    const refreshPreview = async () => { prev.src = await call("preview_button", { button: k }); };
    const changed = (rerender) => { save(); if (rerender) renderInspector(); else refreshPreview(); };

    const title = h("input", { value: k.title, placeholder: "Title (optional)" });
    title.oninput = () => { k.title = title.value; changed(false); };
    const tColor = h("input", { type: "color", value: k.titleColor || "#ffffff" });
    tColor.oninput = () => { k.titleColor = tColor.value; changed(false); };
    const tPos = h("select", {}, [["top", "Top"], ["middle", "Middle"], ["bottom", "Bottom"]].map(([v, n]) => h("option", { value: v, selected: k.titlePos === v }, n)));
    tPos.onchange = () => { k.titlePos = tPos.value; changed(false); };
    const fit = h("select", {}, [["fit", "Fit (whole image)"], ["fill", "Fill (crop edges)"], ["stretch", "Stretch"]].map(([v, n]) => h("option", { value: v, selected: (k.imageFit || "fit") === v }, n)));
    fit.onchange = () => { k.imageFit = fit.value; changed(false); };
    const bg = h("input", { type: "color", value: k.bgColor || "#000000" });
    bg.oninput = () => { k.bgColor = bg.value; changed(false); };

    box.append(prev,
      h("div", { class: "inline" },
        h("button", { onclick: async () => { const n = await call("pick_image"); if (n) { k.image = n; changed(false); } } }, "Choose image…"),
        k.image ? h("button", { class: "ghost", onclick: () => { k.image = null; changed(true); } }, "Remove image") : null),
      ...(k.image ? [h("div", { class: "field" }, h("span", {}, "Image"), fit)] : []),
      h("div", { class: "field" }, h("span", {}, "Title"), title),
      h("div", { class: "inline" }, h("div", { class: "field" }, h("span", {}, "Text"), tColor), h("div", { class: "field" }, h("span", {}, "Position"), tPos), h("div", { class: "field" }, h("span", {}, "Background"), bg)),
      actionEditor(k.action, (a, rerender) => { k.action = a; save(false); if (rerender) renderInspector(); }, "When pressed"),
      h("button", { class: "ghost danger", onclick: () => { pg.keys[i] = null; save(); renderAll(); } }, "Clear key"));
  } else {
    const i = sel.index;
    let k = pg.knobs[i];
    box.append(h("h3", {}, `Knob ${i + 1}`));
    if (!k) {
      box.append(h("p", { class: "muted" }, "This knob does nothing on this page."),
        h("button", { class: "primary", onclick: () => { pg.knobs[i] = defaultKnobs()[i]; save(); renderAll(); } }, "Use default"),
        h("button", { onclick: () => { pg.knobs[i] = { title: "", left: { type: "none" }, right: { type: "none" }, press: { type: "none" } }; save(); renderAll(); } }, "Set up from scratch"));
      return;
    }
    const title = h("input", { value: k.title, placeholder: "Name" });
    title.oninput = () => { k.title = title.value; save(false); renderDeck(); };
    box.append(h("div", { class: "field" }, h("span", {}, "Name"), title));
    for (const [slot, label] of [["left", "Turn left"], ["right", "Turn right"], ["press", "Press"]]) {
      box.append(actionEditor(k[slot], (a, rerender) => { k[slot] = a; save(false); if (rerender) renderInspector(); }, label));
    }
    box.append(
      h("button", { class: "ghost", onclick: () => { for (const s of cfg.scenes) for (const p of s.pages) p.knobs[i] = JSON.parse(JSON.stringify(k)); save(false); toast(`Knob ${i + 1} copied to every page.`); } }, "Use on every page"),
      h("button", { class: "ghost danger", onclick: () => { pg.knobs[i] = null; save(); renderAll(); } }, "Disable on this page"));
  }
}

function renderAll() {
  renderScenes();
  renderPages();
  renderDeck();
  renderInspector();
}

async function loadPreviews() {
  previews = await call("previews", { sceneId: st.sceneId, page: st.page });
  renderDeck();
  const prev = $("#inspector .preview");
  if (prev && sel.kind === "key" && previews[sel.index]) prev.src = previews[sel.index];
}

async function go(sceneId, pageIdx) {
  await flushSave();
  st = await call("set_location", { sceneId, page: pageIdx });
  renderAll();
  await loadPreviews();
}

async function flushSave() {
  if (saveTimer) {
    clearTimeout(saveTimer);
    saveTimer = null;
    st = { ...st, ...(await call("save_config", { config: cfg })) };
  }
}

// ------------------------------------------------------------ device / updates
function setDevice(name) {
  $("#device-pill").className = "pill " + (name ? "on" : "off");
  $("#device-text").textContent = name ? `${name} connected` : "Keyboard not found";
}

function setUpdate(info) {
  updateInfo = info;
  const show = info && info.available;
  $("#update-banner").classList.toggle("hidden", !show);
  document.body.classList.toggle("has-banner", !!show);
  if (show) $("#update-text").textContent = `LiteDock ${info.latest} is available (you have ${info.current}).`;
}

async function checkUpdate(manual) {
  $("#btn-check-update").textContent = "Checking…";
  try {
    const info = await invoke("check_update");
    setUpdate(info);
    if (manual && !info.available) toast(`You're up to date (v${info.current}).`);
  } catch (e) {
    if (manual) toast(String(e), true);
  } finally {
    $("#btn-check-update").textContent = "Check for updates";
  }
}

async function installUpdate() {
  $("#update-install").disabled = true;
  $("#update-install").textContent = "Downloading…";
  try {
    await invoke("install_update");
  } catch (e) {
    toast(String(e), true);
    $("#update-install").disabled = false;
    $("#update-install").textContent = "Install now";
  }
}

// ------------------------------------------------------------ dialogs
function setupDialogs(boot) {
  document.querySelectorAll("dialog [data-close]").forEach((b) => (b.onclick = () => b.closest("dialog").close()));

  const sd = $("#settings-dlg");
  $("#btn-settings").onclick = () => {
    const s = cfg.settings;
    $("#set-brightness").value = s.brightness;
    $("#set-brightness-val").textContent = s.brightness + "%";
    $("#set-animations").checked = s.animations;
    $("#set-autostart").checked = s.startWithWindows;
    $("#set-autoupdate").checked = s.autoUpdate;
    $("#about").textContent = `LiteDock v${version}${boot.portable ? " (portable)" : ""} · data in ${boot.dataDir}`;
    sd.showModal();
  };
  $("#set-brightness").oninput = (e) => { cfg.settings.brightness = Number(e.target.value); $("#set-brightness-val").textContent = e.target.value + "%"; save(false); };
  $("#set-animations").onchange = (e) => { cfg.settings.animations = e.target.checked; save(false); };
  $("#set-autostart").onchange = (e) => { cfg.settings.startWithWindows = e.target.checked; save(false); };
  $("#set-autoupdate").onchange = (e) => { cfg.settings.autoUpdate = e.target.checked; save(false); };
  $("#btn-export").onclick = async () => { await flushSave(); const p = await call("export_backup"); if (p) toast("Backup saved to " + p); };
  $("#btn-restore").onclick = async () => {
    if (!confirm("Restoring replaces all your current scenes. Continue?")) return;
    const r = await call("import_backup");
    if (r) { cfg = r.config; st = r.state; sel = { kind: "key", index: 0 }; renderAll(); await loadPreviews(); toast("Backup restored."); }
  };
  $("#btn-datadir").onclick = () => call("open_data_folder");
  $("#btn-github").onclick = () => call("open_url", { url: "https://github.com/ISdook/LiteDock" });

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
      renderAll();
      await loadPreviews();
      const rep = r.report;
      const res = $("#import-result");
      res.replaceChildren(
        h("p", {}, `Imported ${rep.scenes} scene(s), ${rep.pages} page(s) and ${rep.buttons} key(s).`),
        rep.unsupported.length ? h("div", {}, h("p", { class: "warn" }, "These Stream Dock plugin actions can't run in LiteDock (marked ⚠ on the keys):"), h("ul", {}, rep.unsupported.map((u) => h("li", {}, u)))) : null,
        rep.warnings.length ? h("details", {}, h("summary", { class: "muted" }, `${rep.warnings.length} note(s)`), h("ul", {}, rep.warnings.map((u) => h("li", {}, u)))) : null,
        h("p", { class: "muted" }, "Tip: close the Stream Dock app (and remove it from startup) so both apps don't fight over the keyboard."));
      $("#import-form").classList.add("hidden");
      res.classList.remove("hidden");
      btn.classList.add("hidden");
    } finally {
      btn.disabled = false;
      btn.textContent = "Import";
    }
  };
}

// ------------------------------------------------------------ boot
async function boot() {
  const b = await call("bootstrap");
  cfg = b.config;
  st = b.state;
  version = b.version;
  setDevice(b.device);
  setUpdate(b.update);
  setupDialogs(b);
  $("#add-scene").onclick = () => {
    const pageObj = { id: newId(), keys: Array(6).fill(null), knobs: defaultKnobs() };
    const sc = { id: newId(), name: "Scene " + (cfg.scenes.length + 1), pages: [pageObj] };
    cfg.scenes.push(sc);
    save(false);
    go(sc.id, 0);
  };
  $("#add-page").onclick = () => {
    // New pages keep the knob setup of the current page.
    scene().pages.push({ id: newId(), keys: Array(6).fill(null), knobs: JSON.parse(JSON.stringify(page().knobs)) });
    save(false);
    go(st.sceneId, scene().pages.length - 1);
  };
  $("#btn-check-update").onclick = () => checkUpdate(true);
  $("#update-install").onclick = installUpdate;
  $("#update-notes").onclick = () => updateInfo && call("open_url", { url: updateInfo.page });

  await listen("location", async (e) => {
    if (e.payload.sceneId !== st.sceneId || e.payload.page !== st.page) {
      st = e.payload;
      renderAll();
      await loadPreviews();
    }
  });
  await listen("device", (e) => setDevice(e.payload));
  await listen("update", (e) => setUpdate(e.payload));
  await listen("check-update", () => checkUpdate(true));
  await listen("brightness", (e) => { cfg.settings.brightness = e.payload; });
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

  renderAll();
  await loadPreviews();
}

window.addEventListener("beforeunload", () => { if (saveTimer) invoke("save_config", { config: cfg }); });
boot();
