// Keyboard settings view: lighting, key remapping and system options for the K1 Pro's keyboard.
(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;

  // ---------------------------------------------------------------- layout (HID usages)
  // [label, usage, width in key units, macLabel?]; null usage = not remappable; {gap} = spacer.
  const G = (w) => ({ gap: w });
  const ROWS = [
    [["Esc", 41], G(0.5), ["F1", 58], ["F2", 59], ["F3", 60], ["F4", 61], G(0.5), ["F5", 62], ["F6", 63], ["F7", 64], ["F8", 65], G(0.5), ["F9", 66], ["F10", 67], ["F11", 68], ["F12", 69]],
    [["`", 53], ["1", 30], ["2", 31], ["3", 32], ["4", 33], ["5", 34], ["6", 35], ["7", 36], ["8", 37], ["9", 38], ["0", 39], ["-", 45], ["=", 46], ["Backspace", 42, 2]],
    [["Tab", 43, 1.5], ["Q", 20], ["W", 26], ["E", 8], ["R", 21], ["T", 23], ["Y", 28], ["U", 24], ["I", 12], ["O", 18], ["P", 19], ["[", 47], ["]", 48], ["\\", 49, 1.5]],
    [["Caps", 57, 1.75], ["A", 4], ["S", 22], ["D", 7], ["F", 9], ["G", 10], ["H", 11], ["J", 13], ["K", 14], ["L", 15], [";", 51], ["'", 52], ["Enter", 40, 2.25]],
    [["Shift", 225, 2.25], ["Z", 29], ["X", 27], ["C", 6], ["V", 25], ["B", 5], ["N", 17], ["M", 16], [",", 54], [".", 55], ["/", 56], ["Shift", 229, 2.75]],
    [["Ctrl", 224, 1.25], ["Win", 227, 1.25, "Opt"], ["Alt", 226, 1.25, "Cmd"], ["Space", 44, 6.25], ["Alt", 230, 1.25, "Cmd"], ["Menu", 101, 1.25], ["Fn", null, 1.25], ["Ctrl", 228, 1.25]],
  ];

  // Remap targets.
  const KEYS = [
    ...[..."ABCDEFGHIJKLMNOPQRSTUVWXYZ"].map((c, i) => [c, 4 + i]),
    ...["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"].map((c, i) => [c, 30 + i]),
    ...Array.from({ length: 12 }, (_, i) => [`F${i + 1}`, 58 + i]),
    ...Array.from({ length: 12 }, (_, i) => [`F${i + 13}`, 104 + i]),
    ["Esc", 41], ["Tab", 43], ["Caps Lock", 57], ["Enter", 40], ["Backspace", 42], ["Space", 44], ["Delete", 76], ["Insert", 73],
    ["Home", 74], ["End", 77], ["Page Up", 75], ["Page Down", 78], ["↑ Up", 82], ["↓ Down", 81], ["← Left", 80], ["→ Right", 79],
    ["Print Screen", 70], ["Scroll Lock", 71], ["Pause", 72], ["Menu", 101],
    ["`", 53], ["-", 45], ["=", 46], ["[", 47], ["]", 48], ["\\", 49], [";", 51], ["'", 52], [",", 54], [".", 55], ["/", 56],
    ["Left Ctrl", 224], ["Left Shift", 225], ["Left Alt", 226], ["Left Win", 227], ["Right Ctrl", 228], ["Right Shift", 229], ["Right Alt", 230], ["Right Win", 231],
    ...["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"].map((c, i) => [`Num ${c}`, i === 0 ? 98 : 88 + i]),
    ["Num Lock", 83], ["Num /", 84], ["Num *", 85], ["Num -", 86], ["Num +", 87], ["Num Enter", 88], ["Num .", 99],
  ];
  const MEDIA = [
    ["Volume up", 233], ["Volume down", 234], ["Mute", 226], ["Play / pause", 205], ["Next track", 181], ["Previous track", 182], ["Stop", 183],
    ["Screen brighter", 111], ["Screen dimmer", 112], ["Media player", 387], ["Calculator", 402], ["This PC", 404], ["Mail", 394],
    ["Browser home", 547], ["Browser back", 548], ["Browser forward", 549], ["Browser refresh", 551], ["Browser search", 545], ["Favorites", 554],
  ];
  const LIGHT = [
    ["Next lighting effect", 220], ["Lighting brightness −", 221], ["Lighting brightness +", 222], ["Lighting speed −", 223], ["Lighting speed +", 224], ["Next lighting colour", 225],
  ];
  const nameOf = (list, v) => (list.find((x) => x[1] === v) || [])[0];

  const PRESETS = ["#ff3b30", "#ff9500", "#ffd60a", "#34c759", "#00c7be", "#0a84ff", "#5e5ce6", "#bf5af2", "#ff2d92", "#ffffff"];
  const ICONS = {
    static: "M4 12h16", gradual: "M4 17c4-10 12-10 16 0", breathing: "M4 12c3-6 5-6 8 0s5 6 8 0", wave: "M2 12c2.5-5 5-5 7.5 0s5 5 7.5 0 5-5 5-5",
    freely: "M12 12m-2 0a2 2 0 1 0 4 0a2 2 0 1 0-4 0M12 12m-6 0a6 6 0 1 0 12 0a6 6 0 1 0-12 0", windmill: "M12 12 5 5M12 12l7-7M12 12l7 7M12 12l-7 7",
    fountain: "M12 20V9M12 9c-3-4-7-3-8 1M12 9c3-4 7-3 8 1", fireworks: "M12 3v4M12 17v4M3 12h4M17 12h4M6 6l2.5 2.5M15.5 15.5 18 18M6 18l2.5-2.5M15.5 8.5 18 6",
    band: "M3 8h18M3 12h18M3 16h18", pixel: "M5 5h4v4H5zM15 5h4v4h-4zM10 10h4v4h-4zM5 15h4v4H5zM15 15h4v4h-4z", flash: "M13 2 4 14h7l-1 8 9-12h-7z",
    halo: "M12 12m-8 0a8 8 0 1 0 16 0a8 8 0 1 0-16 0", rush: "M4 7h10M7 12h13M4 17h10", grid: "M4 4h16v16H4zM4 12h16M12 4v16",
    ripple: "M12 12m-3 0a3 3 0 1 0 6 0a3 3 0 1 0-6 0M12 12m-8 0a8 8 0 1 0 16 0", game: "M6 12h4M8 10v4M15 11h.01M18 13h.01M3 8h18v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
  };
  const svg = (d) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="${d}"/></svg>`;

  // ---------------------------------------------------------------- state
  let view = { connected: false, info: {}, effects: [], sleepChoices: [] };
  let tab = "light";
  let layer = 0;
  let selected = null; // usage of the key being remapped
  const maps = new Map(); // `${layer}:${usage}` -> action
  const changed = new Map(); // layer -> Set(usage)
  let color = { custom: true, hex: "#7c5cff" };
  const recent = (() => { try { const v = JSON.parse(localStorage.getItem("kbdRecent") || "[]"); return Array.isArray(v) ? v : []; } catch { return []; } })();
  let keyEls = [];
  let anim = null;
  // key test
  const tested = new Set();
  const testedExtra = new Set(); // LCD keys "k0".."k5", knobs "n0".."n2"
  const down = new Set();
  let lastKey = null;
  const testTab = () => tab === "test";

  const $k = (s) => document.querySelector(s);
  const el = (tag, attrs = {}, ...kids) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) {
      if (k === "class") e.className = v;
      else if (k === "html") e.innerHTML = v;
      else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
      else if (v !== false && v != null) e.setAttribute(k, v === true ? "" : v);
    }
    for (const c of kids.flat()) if (c != null) e.append(c instanceof Node ? c : document.createTextNode(c));
    return e;
  };
  const set = (payload) => invoke("kbd_set", { set: payload }).catch((e) => window.toast?.(String(e), true));
  const debounce = (fn, ms) => { let t; return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); }; };

  // colour helpers
  const hexToRgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const rgbToHex = (r, g, b) => "#" + [r, g, b].map((x) => Math.round(x).toString(16).padStart(2, "0")).join("");
  function rgbToHsv([r, g, b]) {
    r /= 255; g /= 255; b /= 255;
    const max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min;
    let h = 0;
    if (d) h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
    return [Math.round(((h * 60) + 360) % 360), Math.round(max ? (d / max) * 100 : 0), Math.round(max * 100)];
  }
  function hsvToRgb(h, s, v) {
    s /= 100; v /= 100;
    const f = (n) => { const k = (n + h / 60) % 6; return v - v * s * Math.max(0, Math.min(k, 4 - k, 1)); };
    return [f(5) * 255, f(3) * 255, f(1) * 255];
  }

  // ---------------------------------------------------------------- render
  function keyboardEl() {
    keyEls = [];
    const rows = ROWS.map((row, r) =>
      el("div", { class: "kb-row" + (r === 0 ? " fn" : "") }, row.map((k) => {
        if (k.gap) return el("span", { class: "kb-gap", style: `flex:${k.gap}` });
        const [label, usage, w = 1, macLabel] = k;
        const mac = view.info.mac;
        const lbl = mac && macLabel ? macLabel : label;
        const key = el("button", {
          class: "kb-key" + (usage == null ? " fixed" : "") + (selected === usage && usage != null ? " sel" : ""),
          style: `flex:${w}`,
          title: usage == null ? "Fn can't be remapped" : "",
          onclick: () => { if (usage != null && tab === "keys") { selected = usage; render(); } },
        }, el("span", { class: "kb-label" }, lbl));
        if (usage != null && changed.get(layer)?.has(usage)) {
          const a = maps.get(`${layer}:${usage}`);
          key.classList.add("mapped");
          key.append(el("span", { class: "kb-map" }, a ? short(a) : "•"));
        }
        if (usage != null) key.dataset.usage = usage;
        if (testTab() && usage != null) {
          if (tested.has(usage)) key.classList.add("tested");
          if (down.has(usage)) key.classList.add("down");
        }
        keyEls.push(key);
        return key;
      }))
    );
    const lcd = el("div", { class: "kb-side" },
      el("div", { class: "kb-knobs" }, [0, 1, 2].map((i) => el("span", { class: "kb-knob" + (testTab() && testedExtra.has("n" + i) ? " tested" : ""), "data-knob": i }, el("i")))),
      el("div", { class: "kb-lcd" }, Array.from({ length: 6 }, (_, i) => el("span", { "data-lcd": i, class: testTab() && testedExtra.has("k" + i) ? "tested" : "" }))),
      el("div", { class: "kb-arrows" },
        el("span", { class: "kb-gap" }), arrow("↑", 82), el("span", { class: "kb-gap" }),
        arrow("←", 80), arrow("↓", 81), arrow("→", 79)));
    return el("div", { class: "kb-board" }, el("div", { class: "kb-main" }, rows), lcd);
  }
  function arrow(label, usage) {
    const key = el("button", { class: "kb-key" + (selected === usage ? " sel" : ""), onclick: () => { if (tab === "keys") { selected = usage; render(); } } }, el("span", { class: "kb-label" }, label));
    key.dataset.usage = usage;
    if (testTab() && tested.has(usage)) key.classList.add("tested");
    if (changed.get(layer)?.has(usage)) {
      key.classList.add("mapped");
      const a = maps.get(`${layer}:${usage}`);
      key.append(el("span", { class: "kb-map" }, a ? short(a) : "•"));
    }
    keyEls.push(key);
    return key;
  }
  function short(a) {
    if (a.type === "key") return (nameOf(KEYS, a.usage) || "#" + a.usage).replace(/^(Left|Right) /, "");
    if (a.type === "media") return "♪";
    if (a.type === "combo") return "⌨";
    if (a.type === "light") return "☀";
    return "•";
  }
  function describe(a) {
    if (!a) return "Default";
    if (a.type === "key") return nameOf(KEYS, a.usage) || `Key #${a.usage}`;
    if (a.type === "media") return nameOf(MEDIA, a.usage) || `Media #${a.usage}`;
    if (a.type === "light") return nameOf(LIGHT, a.code) || "Lighting";
    if (a.type === "combo") {
      const m = [];
      if (a.mods & 1) m.push("Ctrl"); if (a.mods & 2) m.push("Shift"); if (a.mods & 4) m.push("Alt"); if (a.mods & 8) m.push(view.info.mac ? "Cmd" : "Win");
      return [...m, nameOf(KEYS, a.usage) || "?"].join(" + ");
    }
    return "?";
  }

  function lightingPanel() {
    const info = view.info;
    const fx = info.effect ?? 0;
    const tiles = el("div", { class: "fx-grid" }, view.effects.map(([id, name], i) =>
      el("button", { class: "fx" + (i === fx ? " on" : ""), onclick: () => { view.info.effect = i; set({ type: "effect", index: i }); render(); } },
        el("span", { class: "fx-ic", html: svg(ICONS[id] || ICONS.static) }), el("span", {}, name))));
    const speed = info.speed ?? 3;
    const bright = info.brightness ?? 80;
    const speedIn = el("input", { type: "range", min: 0, max: 5, step: 1, value: speed });
    const speedVal = el("b", {}, String(speed));
    speedIn.oninput = () => { speedVal.textContent = speedIn.value; view.info.speed = +speedIn.value; sendSpeed(+speedIn.value); };
    const brIn = el("input", { type: "range", min: 0, max: 100, step: 1, value: bright });
    const brVal = el("b", {}, bright + "%");
    brIn.oninput = () => { brVal.textContent = brIn.value + "%"; view.info.brightness = +brIn.value; sendBright(+brIn.value); };

    const picker = el("input", { type: "color", value: color.hex, class: "kb-color" });
    picker.oninput = () => applyColor(picker.value, false);
    picker.onchange = () => applyColor(picker.value, true);
    const modeSeg = el("div", { class: "seg kb-seg", "data-ind": "kb-colour" },
      el("button", { class: color.custom ? "" : "on", onclick: () => { color.custom = false; sendColor(); render(); } }, "Rainbow"),
      el("button", { class: color.custom ? "on" : "", onclick: () => { color.custom = true; sendColor(); render(); } }, "One colour"));
    const swatches = (list) => el("div", { class: "swatches" }, list.map((c) =>
      el("button", { class: "sw" + (color.custom && c.toLowerCase() === color.hex.toLowerCase() ? " on" : ""), style: `background:${c}`, title: c, onclick: () => applyColor(c, true) })));

    return el("div", { class: "kb-panel kbp-light" },
      el("section", { class: "kb-card fx-card" }, el("h3", {}, "Effect"), tiles),
      el("div", { class: "kb-col" },
        el("section", { class: "kb-card" },
          el("div", { class: "kb-slider" }, el("label", {}, "Speed"), speedVal), speedIn,
          el("div", { class: "kb-slider" }, el("label", {}, "Brightness"), brVal), brIn),
        el("section", { class: "kb-card" + (color.custom ? "" : " dim") },
          el("div", { class: "kb-slider" }, el("label", {}, "Colour")), modeSeg,
          el("div", { class: "kb-colorrow" + (color.custom ? "" : " off") }, picker, el("code", {}, color.hex.toUpperCase())),
          el("label", { class: "kb-sub" }, "Presets"), swatches(PRESETS),
          recent.length ? [el("label", { class: "kb-sub" }, "Recent"), swatches(recent)] : null)));
  }
  const sendSpeed = debounce((v) => set({ type: "speed", level: v }), 60);
  const sendBright = debounce((v) => set({ type: "brightness", value: v }), 60);
  const sendColorSoon = debounce(() => sendColor(), 80);
  function sendColor() {
    const rgb = hexToRgb(color.hex);
    const [hue, sat, val] = rgbToHsv(rgb);
    set({ type: "color", custom: color.custom, rgb, hue, sat, val });
  }
  function applyColor(hex, final) {
    color = { custom: true, hex };
    localStorage.setItem("kbdColor", hex);
    if (final) {
      const i = recent.findIndex((c) => c.toLowerCase() === hex.toLowerCase());
      if (i >= 0) recent.splice(i, 1);
      recent.unshift(hex);
      recent.splice(10);
      localStorage.setItem("kbdRecent", JSON.stringify(recent));
      sendColor();
      render();
    } else {
      sendColorSoon();
      const code = document.querySelector(".kb-colorrow code");
      if (code) code.textContent = hex.toUpperCase();
    }
  }

  function keysPanel() {
    const layers = el("div", { class: "seg kb-layers", "data-ind": "kb-layers" }, [0, 1, 2, 3].map((l) =>
      el("button", { class: l === layer ? "on" : "", onclick: () => { layer = l; selected = null; loadLayer(); render(); } }, `Layer ${l + 1}`)));
    let body;
    if (selected == null) {
      body = el("div", { class: "kb-empty" }, el("b", {}, "Click a key on the keyboard above"), el("span", {}, "to change what it does on this layer. Changes are saved in the keyboard itself, so they work on any PC."));
    } else {
      const cur = maps.get(`${layer}:${selected}`);
      const label = (ROWS.flat().find((k) => k && k[1] === selected) || [])[0] || nameOf(KEYS, selected) || selected;
      const kind = el("select", {}, ["key", "media", "combo", "light"].map((t) =>
        el("option", { value: t, selected: (cur?.type || "key") === t }, { key: "Another key", media: "Media / system", combo: "Shortcut", light: "Lighting control" }[t])));
      const area = el("div", { class: "kb-target" });
      const fill = () => {
        area.innerHTML = "";
        const t = kind.value;
        if (t === "combo") {
          const mods = cur?.type === "combo" ? cur.mods : 1;
          const boxes = [["Ctrl", 1], ["Shift", 2], ["Alt", 4], [view.info.mac ? "Cmd" : "Win", 8]].map(([n, b]) => {
            const c = el("input", { type: "checkbox", checked: !!(mods & b) });
            c.dataset.bit = b;
            return el("label", { class: "kb-mod" }, c, n);
          });
          const key = el("select", {}, KEYS.filter((k) => k[1] < 224).map(([n, u]) => el("option", { value: u, selected: cur?.type === "combo" && cur.usage === u }, n)));
          const apply = el("button", { class: "primary", onclick: () => {
            const m = boxes.reduce((s, l) => s | (l.querySelector("input").checked ? +l.querySelector("input").dataset.bit : 0), 0);
            bind({ type: "combo", mods: m, usage: +key.value });
          } }, "Apply");
          area.append(el("div", { class: "kb-mods" }, boxes), el("div", { class: "kb-row2" }, key, apply));
        } else {
          const list = t === "key" ? KEYS : t === "media" ? MEDIA : LIGHT;
          const curVal = cur?.type === t ? (t === "light" ? cur.code : cur.usage) : null;
          area.append(el("div", { class: "kb-choices" }, list.map(([n, v]) =>
            el("button", { class: "chip" + (curVal === v ? " on" : ""), onclick: () => bind(t === "light" ? { type: t, code: v } : { type: t, usage: v }) }, n))));
        }
      };
      kind.onchange = fill;
      fill();
      body = el("div", { class: "kb-edit" },
        el("div", { class: "kb-edit-head" },
          el("div", {}, el("span", { class: "muted" }, `Layer ${layer + 1} · `), el("b", {}, label), el("span", { class: "muted" }, " → "), el("b", {}, describe(cur))),
          el("div", { class: "spacer" }),
          el("button", { class: "ghost", disabled: !cur && !changed.get(layer)?.has(selected), onclick: () => bind(null) }, "Restore default"),
          el("button", { class: "icon small", title: "Close", "aria-label": "Close", html: '<svg class="ico" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8"/></svg>', onclick: () => { selected = null; render(); } })),
        el("div", { class: "kb-row2" }, el("span", { class: "muted" }, "Make it"), kind), area);
    }
    return el("div", { class: "kb-panel kbp-keys" },
      el("div", { class: "kb-keys-head" }, layers, el("span", { class: "hint" }, "Layer 1 is the normal layer. Purple keys are remapped.")), body);
  }
  function bind(action) {
    const u = selected;
    if (action) {
      maps.set(`${layer}:${u}`, action);
      if (!changed.has(layer)) changed.set(layer, new Set());
      changed.get(layer).add(u);
    } else {
      maps.delete(`${layer}:${u}`);
      changed.get(layer)?.delete(u);
    }
    invoke("kbd_bind", { layer, usage: u, action }).catch((e) => window.toast?.(String(e), true));
    render();
  }

  // Browser key codes → HID usages (what the keyboard sends).
  const CODE = {
    Escape: 41, Backquote: 53, Minus: 45, Equal: 46, Backspace: 42, Tab: 43, BracketLeft: 47, BracketRight: 48, Backslash: 49,
    CapsLock: 57, Semicolon: 51, Quote: 52, Enter: 40, ShiftLeft: 225, ShiftRight: 229, ControlLeft: 224, ControlRight: 228,
    MetaLeft: 227, MetaRight: 231, OSLeft: 227, OSRight: 231, AltLeft: 226, AltRight: 230, Space: 44, ContextMenu: 101,
    Comma: 54, Period: 55, Slash: 56, ArrowUp: 82, ArrowDown: 81, ArrowLeft: 80, ArrowRight: 79, IntlBackslash: 100,
    Delete: 76, Insert: 73, Home: 74, End: 77, PageUp: 75, PageDown: 78, PrintScreen: 70, ScrollLock: 71, Pause: 72,
  };
  for (let i = 0; i < 26; i++) CODE["Key" + String.fromCharCode(65 + i)] = 4 + i;
  for (let i = 1; i <= 9; i++) CODE["Digit" + i] = 29 + i;
  CODE.Digit0 = 39;
  for (let i = 1; i <= 12; i++) CODE["F" + i] = 57 + i;
  const BOARD_USAGES = [...ROWS.flat().filter((k) => k && !k.gap && k[1] != null).map((k) => k[1]), 82, 80, 81, 79];

  function testPanel() {
    const total = BOARD_USAGES.length;
    const done = BOARD_USAGES.filter((u) => tested.has(u)).length;
    const pct = Math.round((done / total) * 100);
    const readout = lastKey
      ? el("div", { class: "kt-last" },
          el("div", { class: "kt-big" }, lastKey.name),
          el("div", { class: "kt-meta" },
            el("span", {}, "code ", el("b", {}, lastKey.code)),
            el("span", {}, "HID usage ", el("b", {}, lastKey.usage == null ? "—" : String(lastKey.usage))),
            lastKey.ms != null ? el("span", {}, "held ", el("b", {}, lastKey.ms + " ms")) : null))
      : el("div", { class: "kt-last idle" }, el("div", { class: "kt-big" }, "Press any key"), el("div", { class: "kt-meta" }, el("span", {}, "Keys you press light up green on the keyboard above.")));
    return el("div", { class: "kb-panel kbp-test" },
      el("section", { class: "kb-card" }, el("h3", {}, "Last key"), readout),
      el("section", { class: "kb-card" },
        el("h3", {}, "Progress"),
        el("div", { class: "kt-progress" }, el("div", { class: "kt-bar", style: `--p:${pct / 100}` })),
        el("div", { class: "kt-count" }, el("b", {}, `${done} / ${total}`), el("span", { class: "muted" }, " keys work" + (done === total ? " — all keys tested ✓" : ""))),
        el("div", { class: "kt-count" }, el("b", {}, `${testedExtra.size} / 9`), el("span", { class: "muted" }, " LCD keys and knobs (press them, turn the knobs)")),
        el("button", { class: "ghost", onclick: () => { tested.clear(); testedExtra.clear(); down.clear(); lastKey = null; render(); } }, "Start over")),
      el("p", { class: "hint kt-hint" }, "While this page is open the LCD keys and knobs only light up here — their actions are paused and come back when you leave Key test. Windows keeps a few shortcuts for itself (Win key combos, Alt+Tab, Ctrl+Alt+Del), and Fn is handled inside the keyboard, so those can't show here. Remapped keys show what they send now."));
  }
  const isTesting = () => tab === "test" && !$k("#kb-view")?.classList.contains("hidden");
  const keyName = (e) => {
    const u = CODE[e.code];
    const lbl = (ROWS.flat().find((k) => k && k[1] === u) || [])[0];
    if (e.code.startsWith("Arrow")) return { ArrowUp: "↑ Up", ArrowDown: "↓ Down", ArrowLeft: "← Left", ArrowRight: "→ Right" }[e.code];
    if (e.code.endsWith("Left") || e.code.endsWith("Right")) return e.code.replace(/(Left|Right)$/, " $1").replace("Control", "Ctrl").replace("Meta", "Win");
    return lbl || (e.key.length === 1 ? e.key.toUpperCase() : e.key) || e.code;
  };
  const pressedAt = new Map();
  window.addEventListener("keydown", (e) => {
    if (!isTesting()) return;
    e.preventDefault();
    e.stopPropagation();
    const u = CODE[e.code];
    if (!pressedAt.has(e.code)) pressedAt.set(e.code, performance.now());
    lastKey = { name: keyName(e), code: e.code || e.key, usage: u ?? null, ms: null };
    if (u != null) {
      down.add(u);
      const fresh = !tested.has(u);
      tested.add(u);
      document.querySelectorAll(`.kb-key[data-usage="${u}"]`).forEach((k) => k.classList.add("down", "tested"));
      if (fresh) refreshTestPanel();
    }
    refreshLast();
  }, true);
  window.addEventListener("keyup", (e) => {
    if (!isTesting()) return;
    e.preventDefault();
    const u = CODE[e.code];
    const t = pressedAt.get(e.code);
    pressedAt.delete(e.code);
    if (lastKey && lastKey.code === (e.code || e.key) && t != null) lastKey.ms = Math.round(performance.now() - t);
    if (u != null) {
      down.delete(u);
      document.querySelectorAll(`.kb-key[data-usage="${u}"]`).forEach((k) => k.classList.remove("down"));
    }
    refreshLast();
  }, true);
  window.addEventListener("blur", () => { down.clear(); pressedAt.clear(); document.querySelectorAll(".kb-key.down").forEach((k) => k.classList.remove("down")); });
  const refreshLast = () => {
    const box = document.querySelector(".kbp-test .kb-card");
    if (!box) return;
    const fresh = testPanel().querySelector(".kb-card");
    box.replaceWith(fresh);
  };
  const refreshTestPanel = () => {
    const panel = document.querySelector(".kbp-test");
    if (panel) panel.replaceWith(testPanel());
  };
  // LCD keys and knobs come from LiteDock's own device connection.
  // Their codes in the K1 Pro's input report (Mirabox SDK / litedock-core protocol.rs).
  const LCD_CODE = [0x05, 0x03, 0x01, 0x06, 0x04, 0x02];
  const KNOB_PRESS_CODE = [0x25, 0x30, 0x31];
  const KNOB_TURN_CODE = [[0x50, 0x51], [0x60, 0x61], [0x90, 0x91]];
  const hex = (n) => "0x" + n.toString(16).toUpperCase().padStart(2, "0");
  const devDown = new Map(); // "k0" / "n1" -> press time
  listen("input", (e) => {
    if (!isTesting()) return;
    const p = e.payload;
    let node = null, id = null, code = null;
    if (p.kind === "key") { id = "k" + p.index; node = document.querySelector(`.kb-lcd [data-lcd="${p.index}"]`); code = LCD_CODE[p.index]; }
    else {
      id = "n" + p.knob;
      node = document.querySelector(`.kb-knob[data-knob="${p.knob}"]`);
      code = p.kind === "knobTurn" ? (KNOB_TURN_CODE[p.knob] || [])[p.dir > 0 ? 1 : 0] : KNOB_PRESS_CODE[p.knob];
    }
    if (!node) return;
    const fresh = !testedExtra.has(id);
    testedExtra.add(id);
    node.classList.add("tested");
    let ms = null;
    if (p.kind === "knobTurn") {
      node.classList.add("down");
      setTimeout(() => node.classList.remove("down"), 180);
      const cap = node.querySelector("i");
      if (cap) cap.style.transform = `rotate(${(cap._r = (cap._r || 0) + p.dir * 30)}deg)`;
    } else if (p.pressed) {
      devDown.set(id, performance.now());
      node.classList.add("down");
    } else {
      const t = devDown.get(id);
      devDown.delete(id);
      if (t != null) ms = Math.round(performance.now() - t);
      node.classList.remove("down");
    }
    const what = p.kind === "key" ? `LCD key ${p.index + 1}` : `Knob ${p.knob + 1} ${p.kind === "knobTurn" ? (p.dir > 0 ? "turned right" : "turned left") : p.pressed ? "pressed" : "released"}`;
    // The LCD keys and knobs aren't keyboard keys, so they have no HID usage; their code is the one in the device's report.
    lastKey = { name: what, code: code == null ? p.kind : hex(code), usage: null, ms };
    if (fresh) refreshTestPanel(); else refreshLast();
  });

  function systemPanel() {
    const info = view.info;
    const mac = !!info.mac;
    const sleepSel = el("select", {}, [...view.sleepChoices.map((s) => [s, s < 3600 ? `${s / 60} minute${s === 60 ? "" : "s"}` : `${s / 3600} h`]), [0, "Never"]].map(([v, n]) =>
      el("option", { value: v, selected: info.sleepKnown ? (info.sleep ?? 0) === v : v === 300 }, n)));
    sleepSel.onchange = () => { const v = +sleepSel.value; view.info.sleep = v || null; set({ type: "sleep", seconds: v || null }); };
    return el("div", { class: "kb-panel kbp-sys" },
      el("section", { class: "kb-card" }, el("h3", {}, "Layout"),
        el("div", { class: "seg kb-seg", "data-ind": "kb-os" },
          el("button", { class: mac ? "" : "on", onclick: () => { view.info.mac = false; set({ type: "os", mac: false }); render(); } }, "Windows"),
          el("button", { class: mac ? "on" : "", onclick: () => { view.info.mac = true; set({ type: "os", mac: true }); render(); } }, "macOS")),
        el("p", { class: "hint" }, "macOS swaps Win/Alt to Option/Command and changes the F-row functions.")),
      el("section", { class: "kb-card" }, el("h3", {}, "Lights off when idle"), el("div", { class: "kb-row2" }, el("span", { class: "muted" }, "After"), sleepSel),
        el("p", { class: "hint" }, "Keyboard lighting turns off after this long without typing.")),
      el("section", { class: "kb-card" }, el("h3", {}, "Keyboard"),
        el("div", { class: "kb-facts" },
          el("span", { class: "muted" }, "Firmware"), el("b", {}, info.firmware || "—"),
          el("span", { class: "muted" }, "Clock"), el("span", {}, "Synced automatically when connected ", el("button", { class: "link", onclick: () => { set({ type: "clock" }); window.toast?.("Clock synced"); } }, "Sync now")))),
      el("section", { class: "kb-card danger-card" }, el("h3", {}, "Factory reset"),
        el("p", { class: "hint" }, "Puts all remapped keys and lighting back to how the keyboard came. The LCD keys keep showing LiteDock."),
        el("button", { class: "danger", onclick: factoryReset }, "Reset keyboard…")));
  }
  async function factoryReset() {
    const ask = window.askConfirm || ((o) => Promise.resolve(confirm(o.body)));
    const yes = await ask({ title: "Reset the keyboard?", body: "All remapped keys and lighting on the keyboard go back to factory defaults. This can't be undone.", ok: "Reset keyboard", danger: true });
    if (!yes) return;
    const ok = await invoke("kbd_set", { set: { type: "factoryReset" } }).then(() => true, (e) => { window.toast?.(String(e), true); return false; });
    if (!ok) return;
    // Forget the old mapping only once the keyboard has actually reset, then show its new state.
    maps.clear();
    changed.clear();
    window.toast?.("Keyboard reset");
    refresh().catch(() => render());
  }

  let testMode = false;
  function setTestMode(on) {
    if (on === testMode) return;
    testMode = on;
    invoke("kbd_test_mode", { on }).catch(() => {});
  }
  window.addEventListener("beforeunload", () => setTestMode(false));
  document.addEventListener("visibilitychange", () => setTestMode(!document.hidden && isTesting()));

  let shownTab = null; // the section on screen, so a change of section can animate
  function render() {
    const root = $k("#kb-view");
    if (!root || root.classList.contains("hidden")) return setTestMode(false);
    setTestMode(tab === "test" && view.connected);
    const scrollTop = root.querySelector(".kb-bottom")?.scrollTop || 0;
    root.innerHTML = "";
    if (!view.connected) {
      root.append(el("div", { class: "kb-off" }, el("b", {}, "Keyboard not connected"), el("span", { class: "muted" }, "Plug in the K1 Pro to change its lighting, keys and settings.")));
      stopAnim();
      return;
    }
    const tabs = el("div", { class: "kb-tabs", "data-ind": "kb-tabs", role: "tablist", "aria-label": "Keyboard settings" }, [["light", "Lighting"], ["keys", "Key mapping"], ["test", "Key test"], ["sys", "System"]].map(([id, n]) =>
      el("button", { class: tab === id ? "on" : "", role: "tab", "aria-selected": String(tab === id), onclick: () => { tab = id; if (id === "keys") loadLayer(); render(); } }, n)));
    const bottom = el("div", { class: "kb-bottom" }, tab === "light" ? lightingPanel() : tab === "keys" ? keysPanel() : tab === "test" ? testPanel() : systemPanel());
    root.append(el("div", { class: "kb-top" + (tab === "keys" ? " picking" : "") + (tab === "test" ? " testing" : "") }, keyboardEl()), tabs, bottom);
    bottom.scrollTop = scrollTop;
    // Sliding pills on the segmented controls; a short rise when a different section opens.
    window.LiteDockMotion?.attach(root);
    if (shownTab && shownTab !== tab) window.LiteDockMotion?.enter(bottom, { kind: "view", speed: "view" });
    shownTab = tab;
    layoutKeys();
    startAnim();
  }

  // ---------------------------------------------------------------- live lighting preview
  function layoutKeys() {
    const board = $k(".kb-board");
    if (!board) return;
    const b = board.getBoundingClientRect();
    for (const k of keyEls) {
      const r = k.getBoundingClientRect();
      k._x = (r.left + r.width / 2 - b.left) / b.width;
      k._y = (r.top + r.height / 2 - b.top) / b.height;
      k._r = Math.random();
    }
  }
  // Reduced motion (Windows setting or LiteDock's own switch; theme.js sets data-motion for both).
  const still = () => document.documentElement.getAttribute("data-motion") === "reduce";
  function startAnim() {
    if (anim || tab === "keys" || tab === "test") { if (tab === "keys" || tab === "test") stopAnim(true); return; }
    // Reduced motion: one still frame of the effect instead of a moving preview.
    if (still()) { paint(0); return; }
    const t0 = performance.now();
    let last = 0;
    const step = (now) => {
      if (still()) { stopAnim(); paint(0); return; }
      anim = requestAnimationFrame(step);
      if (now - last < 33) return; // ~30 fps is plenty for a preview
      last = now;
      paint((now - t0) / 1000);
    };
    anim = requestAnimationFrame(step);
  }
  function stopAnim(clear) {
    if (anim) cancelAnimationFrame(anim);
    anim = null;
    if (clear) for (const k of keyEls) k.style.removeProperty("--glow");
  }
  function paint(t) {
    const info = view.info;
    const id = (view.effects[info.effect ?? 0] || ["static"])[0];
    const sp = 0.25 + (info.speed ?? 3) * 0.35;
    const br = (info.brightness ?? 80) / 100;
    const base = color.custom ? rgbToHsv(hexToRgb(color.hex)) : null;
    const T = t * sp;
    for (const k of keyEls) {
      const x = k._x, y = k._y;
      let hue = (x * 360 + T * 60) % 360, lvl = 1;
      switch (id) {
        case "static": hue = x * 300; break;
        case "gradual": hue = (T * 50) % 360; break;
        case "breathing": hue = (Math.floor(T / 3) * 70) % 360; lvl = 0.15 + 0.85 * (0.5 - 0.5 * Math.cos((T / 3) * Math.PI * 2)); break;
        case "wave": hue = (x * 360 - T * 120) % 360; break;
        case "windmill": hue = ((Math.atan2(y - 0.5, x - 0.5) * 180) / Math.PI + T * 90) % 360; break;
        case "fountain": hue = (y * 300 + T * 90) % 360; break;
        case "band": lvl = 0.2 + 0.8 * Math.max(0, Math.sin((x - T * 0.4) * Math.PI * 3)); hue = (x * 200) % 360; break;
        case "rush": lvl = Math.max(0.1, 1 - Math.abs(((x - T * 0.5) % 1 + 1) % 1 - 0.5) * 4); hue = (y * 240 + T * 30) % 360; break;
        case "grid": lvl = ((Math.floor(x * 10) + Math.floor(y * 6) + Math.floor(T * 2)) % 2) ? 1 : 0.15; hue = (T * 40) % 360; break;
        case "halo": case "freely": case "ripple": {
          const d = Math.hypot(x - 0.45, (y - 0.5) * 0.45);
          lvl = Math.max(0.12, Math.sin((d * 9 - T * 3) % (Math.PI * 2)) * 0.5 + 0.5); hue = (d * 500 + T * 40) % 360; break;
        }
        case "pixel": case "flash": case "fireworks": {
          const ph = (T * 0.9 + k._r * 7) % 1;
          lvl = ph < 0.3 ? 1 - ph / 0.3 : 0.08; hue = (k._r * 360 + Math.floor(T) * 37) % 360; break;
        }
        case "game": lvl = ["W", "A", "S", "D", "↑", "↓", "←", "→", "Space", "Shift", "Ctrl"].includes(k.textContent) ? 1 : 0.18; hue = 200; break;
      }
      let rgb;
      if (base && id !== "game") rgb = hsvToRgb(base[0], base[1], base[2] * lvl);
      else rgb = hsvToRgb(((hue % 360) + 360) % 360, 90, 100 * lvl);
      const a = br * (0.35 + 0.65 * lvl);
      k.style.setProperty("--glow", `rgba(${rgb.map((c) => Math.round(c)).join(",")},${a.toFixed(3)})`);
    }
  }

  // ---------------------------------------------------------------- data
  async function refresh() {
    view = await invoke("kbd_state");
    const saved = localStorage.getItem("kbdColor");
    if (view.info.hsv && view.info.customColor) color.hex = rgbToHex(...hsvToRgb(view.info.hsv[0], view.info.hsv[1], Math.max(view.info.hsv[2], 1)));
    else if (saved) color.hex = saved;
    if (view.info.customColor != null) color.custom = view.info.customColor;
    render();
  }
  async function loadLayer() {
    const known = await invoke("kbd_layer", { layer }).catch(() => []);
    for (const k of known) {
      maps.set(`${layer}:${k.usage}`, k.action);
      if (!changed.has(layer)) changed.set(layer, new Set());
      changed.get(layer).add(k.usage);
    }
    render();
  }

  listen("kbd-info", (e) => { view.info = e.payload; if (e.payload.customColor != null) color.custom = e.payload.customColor; render(); });
  listen("kbd-layer", (e) => {
    const { layer: l, changed: list } = e.payload;
    changed.set(l, new Set(list));
    for (const key of [...maps.keys()]) if (key.startsWith(`${l}:`) && !list.includes(+key.split(":")[1])) maps.delete(key);
    if (l === layer) render();
  });
  listen("kbd-key", (e) => {
    const { layer: l, usage, action } = e.payload;
    if (action) maps.set(`${l}:${usage}`, action); else maps.delete(`${l}:${usage}`);
    if (l === layer && tab === "keys") render();
  });
  const shown = () => !$k("#kb-view")?.classList.contains("hidden");
  // Only ask the keyboard for its state while this view is open; show() refreshes anyway.
  listen("device", (e) => { view.connected = !!e.payload; if (view.connected && shown()) setTimeout(refresh, 600); else render(); });
  // Key positions only change with the window size: measure once per frame at most.
  let resizeFrame = 0;
  window.addEventListener("resize", () => {
    if (resizeFrame) return;
    resizeFrame = requestAnimationFrame(() => { resizeFrame = 0; layoutKeys(); });
  });

  // Right-click menu of this view: its sections and the lighting, or the key under the pointer.
  function menu(target) {
    const section = (id) => { tab = id; if (id === "keys") loadLayer(); render(); };
    const sections = [["light", "Lighting"], ["keys", "Key mapping"], ["test", "Key test"], ["sys", "System"]].map(([id, n]) => ({ label: n, radio: true, check: tab === id, run: () => section(id) }));
    if (!view.connected) return null;
    const key = target?.closest?.(".kb-key[data-usage]");
    const usage = key ? +key.dataset.usage : null;
    const setNow = (k, v, send) => { view.info[k] = v; send(v); };
    return [
      usage != null && { head: key.querySelector(".kb-label").textContent },
      usage != null && { label: "Change this key…", run: () => { selected = usage; section("keys"); } },
      usage != null && { label: "Restore default", disabled: !changed.get(layer)?.has(usage), run: () => { selected = usage; bind(null); } },
      usage != null && { sep: true },
      ...sections,
      { sep: true },
      { label: "Effect", sub: () => view.effects.map(([, name], i) => ({ label: name, radio: true, keep: true, check: () => (view.info.effect ?? 0) === i, run: () => { view.info.effect = i; set({ type: "effect", index: i }); render(); } })) },
      { label: "Colour", sub: () => [
        { label: "Rainbow", radio: true, keep: true, check: () => !color.custom, run: () => { color.custom = false; sendColor(); render(); } },
        { sep: true },
        ...[["Red", 0], ["Orange", 1], ["Yellow", 2], ["Green", 3], ["Teal", 4], ["Blue", 5], ["Indigo", 6], ["Purple", 7], ["Pink", 8], ["White", 9]].map(([n, i]) => ({ label: n, swatch: PRESETS[i], radio: true, keep: true, check: () => color.custom && color.hex.toLowerCase() === PRESETS[i], run: () => applyColor(PRESETS[i], true) })),
      ] },
      { range: { label: "Brightness", value: () => view.info.brightness ?? 80, on: (v) => { setNow("brightness", v, sendBright); renderSoon(); } } },
      { range: { label: "Speed", max: 5, unit: "", value: () => view.info.speed ?? 3, on: (v) => { setNow("speed", v, sendSpeed); renderSoon(); } } },
    ];
  }
  const renderSoon = debounce(() => render(), 120);

  window.LiteDockKeyboard = {
    menu,
    show() { refresh(); },
    hide() { stopAnim(); setTestMode(false); },
  };
  // LiteDock may have reopened on this view before this script ran (the start-up restore found no
  // LiteDockKeyboard yet): load its data now, so it never stays empty.
  if (shown()) refresh();
})();
