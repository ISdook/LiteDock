"use strict";
// The editor's menus (what is in them; ui/menu.js draws them) and the bar under the deck.
// Loaded before app.js; everything here runs later, once app.js has started, and uses its helpers.

const Menu = window.LiteDockMenu;
let copied = null; // { kind: "key" | "knob", data } from Copy

// ------------------------------------------------------------ LCD brightness (bar, menus and Settings)
function renderBrightness() {
  const v = cfg.settings.brightness;
  for (const s of ["#deck-brightness", "#set-brightness"]) if (document.activeElement !== $(s) || !$(s).matches(":active")) $(s).value = v;
  $("#set-brightness-val").textContent = v + "%";
  $("#db-level-val").textContent = v + "%";
}
function setBrightness(v) {
  cfg.settings.brightness = v;
  renderBrightness();
  save(false);
}

function setupDeckBar() {
  $("#deck-brightness").oninput = (e) => setBrightness(Number(e.target.value));
  $("#db-prev").onclick = () => stepPage(-1);
  $("#db-next").onclick = () => stepPage(1);
  // The wheel over the page numbers steps through the pages.
  let wheelAt = 0;
  $("#deckbar").addEventListener("wheel", (e) => {
    if (e.ctrlKey || !e.deltaY || performance.now() - wheelAt < 180) return;
    wheelAt = performance.now();
    stepPage(e.deltaY > 0 ? 1 : -1);
  }, { passive: true });
  renderBrightness();
}

// ------------------------------------------------------------ keys and knobs
const redraw = () => { save(); renderDeck(); renderInspector(); };
function clearSlot(kind, i) {
  const list = kind === "key" ? page().keys : page().knobs, old = list[i];
  if (!old) return;
  list[i] = null;
  redraw();
  const name = kind === "key" ? `Key ${i + 1}` : `Knob ${i + 1}`;
  toast(kind === "key" ? `${name} cleared.` : `${name} turned off on this page.`, false, { label: "Undo", ms: 7000, run: () => { list[i] = old; redraw(); } });
}
function copySlot(kind, i) {
  const data = (kind === "key" ? page().keys : page().knobs)[i];
  if (!data) return;
  copied = { kind, data: clone(data) };
  toast(kind === "key" ? `Key ${i + 1} copied.` : `Knob ${i + 1} copied.`);
}
function pasteSlot(kind, i) {
  if (copied?.kind !== kind) return;
  (kind === "key" ? page().keys : page().knobs)[i] = clone(copied.data);
  sel = { kind, index: i };
  redraw();
  popSlot(kind, i);
}
function swapKeys(a, b) {
  const ks = page().keys;
  [ks[a], ks[b]] = [ks[b], ks[a]];
  [previews[a], previews[b]] = [previews[b], previews[a]];
  sel = { kind: "key", index: b };
  redraw();
}
const testAction = async (action, context) => { await flushSave(); call("test_action", { action, context }); };

function keyMenu(i) {
  sel = { kind: "key", index: i };
  renderDeck();
  renderInspector();
  const k = page().keys[i];
  const others = [0, 1, 2, 3, 4, 5].filter((j) => j !== i);
  const radio = (list, get, set) => list.map(([v, n]) => ({ label: n, radio: true, keep: true, check: () => get() === v, run: () => { set(v); redraw(); } }));
  return [
    { head: k ? `Key ${i + 1} · ${actionName(k.action)}` : `Key ${i + 1} is empty` },
    k && k.action.type !== "none" && { label: "Test action", run: () => testAction(k.action, contextOf("key", i)) },
    { label: k ? "Change action" : "Add action", sub: () => ACTIONS.filter(([t]) => t !== "none").map(([t, n]) => ({
      label: n, radio: true, check: k?.action.type === t,
      run: () => { if (k?.action.type === t) return; page().keys[i] = { ...(k || newButton()), action: defaultsFor(t) }; redraw(); popSlot("key", i); },
    })) },
    k && { sep: true },
    k && { label: "Choose image…", run: async () => { const n = await call("pick_image"); if (n) { k.image = n; redraw(); } } },
    k?.image && { label: k.action.type === "plugin" ? "Use plugin icon" : "Remove image", run: () => { k.image = null; redraw(); } },
    k && { label: "Image fit", sub: () => radio([["fit", "Fit"], ["fill", "Fill"], ["stretch", "Stretch"]], () => k.imageFit || "fit", (v) => (k.imageFit = v)) },
    k && { label: "Title position", sub: () => radio([["top", "Top"], ["middle", "Middle"], ["bottom", "Bottom"]], () => k.titlePos, (v) => (k.titlePos = v)) },
    { sep: true },
    { label: "Copy", key: "Ctrl+C", disabled: !k, run: () => copySlot("key", i) },
    { label: "Paste", key: "Ctrl+V", disabled: copied?.kind !== "key", run: () => pasteSlot("key", i) },
    k && { label: "Copy to", sub: () => others.map((j) => ({ label: `Key ${j + 1}`, key: page().keys[j] ? "" : "empty", run: () => { page().keys[j] = clone(k); redraw(); popSlot("key", j); } })) },
    { label: "Swap with", sub: () => others.map((j) => ({ label: `Key ${j + 1}`, key: page().keys[j] ? "" : "empty", run: () => swapKeys(i, j) })) },
    k && { sep: true },
    k && { label: "Clear key", key: "Del", danger: true, run: () => clearSlot("key", i) },
  ];
}

function knobMenu(i) {
  markKnobHintSeen();
  sel = { kind: "knob", index: i };
  renderDeck();
  renderInspector();
  const k = page().knobs[i];
  const ctx = contextOf("knob", i);
  const set = (v) => { page().knobs[i] = v; redraw(); popSlot("knob", i); };
  return [
    { head: k ? `Knob ${i + 1} · ${k.title || "no name"}` : `Knob ${i + 1} is off` },
    k && !k.plugin && { label: "Test", sub: () => [["left", "Turn left"], ["right", "Turn right"], ["press", "Press"]].map(([s, n]) => ({ label: n, disabled: k[s].type === "none", run: () => testAction(k[s], ctx) })) },
    { label: "Preset", sub: () => KNOB_PRESETS.map((p) => ({ label: p.name, run: () => set({ ...p.knob(), plugin: null }) })) },
    { sep: true },
    { label: "Copy", key: "Ctrl+C", disabled: !k, run: () => copySlot("knob", i) },
    { label: "Paste", key: "Ctrl+V", disabled: copied?.kind !== "knob", run: () => pasteSlot("knob", i) },
    { label: "Swap with", sub: () => [0, 1, 2].filter((j) => j !== i).map((j) => ({ label: `Knob ${j + 1}`, run: () => swapKnobs(i, j) })) },
    k && { label: "Use on every page", run: () => { for (const s of cfg.scenes) for (const p of s.pages) p.knobs[i] = clone(k); save(false); toast(`Knob ${i + 1} copied to every page.`); } },
    k && { sep: true },
    k && { label: "Turn off on this page", key: "Del", danger: true, run: () => clearSlot("knob", i) },
  ];
}

// ------------------------------------------------------------ scenes, pages, actions
const sceneChoices = () => cfg.scenes.map((s) => ({ label: s.name, radio: true, check: s.id === st.sceneId, key: s.pages.length > 1 ? `${s.pages.length} pages` : "", run: () => go(s.id, 0) }));
const pageChoices = () => scene().pages.map((_, i) => ({ label: `Page ${i + 1}`, radio: true, check: i === st.page, run: () => go(st.sceneId, i) }));

function sceneMenu(sc) {
  const i = cfg.scenes.indexOf(sc);
  return [
    { label: "Open", key: "Enter", disabled: sc.id === st.sceneId, run: () => go(sc.id, 0) },
    { label: "Rename", key: "F2", run: () => renameScene(sc) },
    { label: "Duplicate", run: () => duplicateScene(sc) },
    { sep: true },
    { label: "Move up", key: "Alt+↑", disabled: i === 0, run: () => moveScene(i, i - 1) },
    { label: "Move down", key: "Alt+↓", disabled: i === cfg.scenes.length - 1, run: () => moveScene(i, i + 1) },
    { sep: true },
    { label: "Delete scene", danger: true, disabled: cfg.scenes.length === 1, run: () => deleteScene(sc) },
  ];
}
function pageMenu(i) {
  const n = scene().pages.length;
  return [
    { head: `Page ${i + 1} of ${n}` },
    { label: "Open", disabled: i === st.page, run: () => go(st.sceneId, i) },
    { label: "Duplicate page", run: () => addPage(i) },
    { label: "Add empty page", run: () => addPage() },
    { sep: true },
    { label: "Move left", disabled: i === 0, run: () => movePage(i, -1) },
    { label: "Move right", disabled: i === n - 1, run: () => movePage(i, 1) },
    { sep: true },
    { label: "Delete page", danger: true, disabled: n === 1, run: () => deletePage(i) },
  ];
}
function actionMenu(it) {
  const knob = it.kind === "knobPreset" || libTab === "knob";
  const kind = knob ? "knob" : "key", n = knob ? 3 : 6, name = knob ? "Knob" : "Key";
  const slots = knob ? page().knobs : page().keys;
  return [
    { head: it.name },
    sel.kind === kind && { label: `Put on ${name.toLowerCase()} ${sel.index + 1}`, run: () => applyItem(it, sel) },
    { label: "Put on", sub: () => Array.from({ length: n }, (_, i) => ({ label: `${name} ${i + 1}`, key: slots[i] ? "" : "empty", run: () => applyItem(it, { kind, index: i }) })) },
  ];
}
function groupMenu(id) {
  const all = libraryItems().map((g) => g.id);
  const set = (f) => { f(); store.set("collapsed", [...collapsed]); renderLibrary("fade"); };
  return [
    { label: collapsed.has(id) ? "Open group" : "Close group", run: () => set(() => (collapsed.has(id) ? collapsed.delete(id) : collapsed.add(id))) },
    { sep: true },
    { label: "Open all groups", run: () => set(() => all.forEach((g) => collapsed.delete(g))) },
    { label: "Close all groups", run: () => set(() => all.forEach((g) => collapsed.add(g))) },
  ];
}

// ------------------------------------------------------------ the main menu (⋯ and right-click on empty space)
function mainMenu() {
  const view = () => document.querySelector("#viewseg button.on")?.dataset.view;
  const onDeck = view() === "deck";
  const pickGlass = (m) => { cfg.settings.glass = Theme.setGlass(m); save(false); renderGlass(); };
  const pickStrength = (v) => { cfg.settings.glassStrength = Theme.setGlassStrength(v); save(false); renderGlass(); };
  const pickMotion = () => { Theme.setReduceMotion(!Theme.reduceMotionSetting()); $("#set-motion").checked = Theme.reduceMotionSetting(); };
  const pickMono = () => { Theme.setMono(!Theme.mono()); $("#set-mono").checked = Theme.mono(); };
  return [
    { label: "View", sub: () => [["deck", "LCD keys & knobs"], ["keyboard", "Keyboard"], ["settings", "Settings"]].map(([v, n]) => ({ label: n, radio: true, check: view() === v, run: () => (v === "settings" ? window.openSettings() : window.openEditorView(v)) })) },
    onDeck && { label: "Scene", sub: () => [...sceneChoices(), { sep: true }, { label: "Add scene", run: addScene }] },
    onDeck && { label: "Page", sub: () => [...pageChoices(), { sep: true }, { label: "Add page", run: () => addPage() }, { label: "Duplicate this page", run: () => addPage(st.page) }, { label: "Delete this page", danger: true, disabled: scene().pages.length === 1, run: () => deletePage(st.page) }] },
    { sep: true },
    { label: "Theme", sub: () => [["glass", "Liquid Glass"], ["oled", "OLED"], ["dark", "Dark"]].map(([m, n]) => ({ label: n, radio: true, keep: true, check: () => Theme.get().mode === m, run: () => setTheme(m, Theme.get().accent) })) },
    { label: "Glass", sub: () => [
      ...[["liquid", "Liquid Glass"], ["frosted", "Frosted"], ["solid", "Solid"]].map(([m, n]) => ({ label: n, radio: true, keep: true, disabled: Theme.get().mode === "glass" && m !== "liquid", check: () => (Theme.get().mode === "glass" ? "liquid" : Theme.glass()) === m, run: () => Theme.get().mode !== "glass" && pickGlass(m) })),
      { sep: true },
      { range: { label: "Strength", value: () => Theme.glassStrength(), on: pickStrength } },
      { sep: true },
      { label: "Mono glass", keep: true, check: () => Theme.mono(), run: pickMono },
      { label: "Reduce motion", keep: true, check: () => Theme.reduceMotionSetting(), run: pickMotion },
    ] },
    { label: "Accent colour", sub: () => ACCENT_PRESETS.map(([hex, name]) => ({ label: name, swatch: hex, radio: true, keep: true, check: () => !Theme.mono() && Theme.get().accent === hex, run: () => pickAccent(hex) })) },
    { label: "Zoom", sub: () => [
      { label: "Zoom in", key: "Ctrl +", keep: true, run: () => zoomStep(1) },
      { label: "Zoom out", key: "Ctrl −", keep: true, run: () => zoomStep(-1) },
      { sep: true },
      ...ZOOM_STEPS.map((z) => ({ label: z + "%", radio: true, key: z === 100 ? "Ctrl 0" : "", check: () => zoomNow() === z, run: () => setZoom(z) })),
    ] },
    { sep: true },
    { label: "Plugins…", key: plugins.plugins.length ? String(plugins.plugins.length) : "", run: () => openPluginsDialog() },
    { label: "Import from Stream Dock…", run: () => $("#btn-import").click() },
    { label: "Check for updates", run: () => checkUpdate(true) },
    { label: "What's new", run: () => $("#btn-whatsnew").click() },
    view() !== "settings" && { sep: true },
    view() !== "settings" && { label: "Settings", run: () => window.openSettings() },
  ];
}

function settingsMenu() {
  const tabs = [...document.querySelectorAll(".set-tabs [data-pane]")];
  return [
    { label: "Back to the editor", key: "Esc", run: () => $("#set-done").click() },
    { label: "Search settings", key: "Ctrl+F", run: () => $("#set-search").focus() },
    { sep: true },
    ...tabs.map((t) => ({ label: t.querySelector("span").textContent, radio: true, check: t.classList.contains("on"), run: () => t.click() })),
  ];
}

function setupMenus() {
  if (!Menu) return;
  $("#btn-more").onclick = () => Menu.open(mainMenu(), { anchor: $("#btn-more"), place: "below" });
  $("#db-scene").onclick = () => Menu.open([...sceneChoices(), { sep: true }, { label: "Rename scene", key: "F2", run: () => renameScene(scene()) }, { label: "Add scene", run: addScene }], { anchor: $("#db-scene"), place: "above" });
  $("#db-level").onclick = () => Menu.open([
    { range: { label: "LCD key brightness", value: () => cfg.settings.brightness, on: setBrightness } },
    { sep: true },
    ...[100, 75, 50, 25, 0].map((v) => ({ label: v ? v + "%" : "Off", radio: true, check: () => cfg.settings.brightness === v, run: () => setBrightness(v) })),
  ], { anchor: $("#db-level"), place: "above" });

  Menu.context("#keys .key", (el) => keyMenu(Number(el.dataset.i)));
  Menu.context("#knobs .knob", (el) => knobMenu(Number(el.dataset.k)));
  Menu.context("#scene-list li", (el) => { const sc = cfg.scenes.find((s) => s.id === el.dataset.id); return sc && sceneMenu(sc); });
  Menu.context("#page-tabs .tab", (el) => pageMenu([...el.parentNode.querySelectorAll(".tab")].indexOf(el)));
  Menu.context("#lib-groups .lib-item", (el) => el._item && actionMenu(el._item));
  Menu.context("#lib-groups .lib-head", (el) => groupMenu(el.dataset.g));
  Menu.context("#kb-view", (el, e) => window.LiteDockKeyboard?.menu(e.target) || mainMenu());
  Menu.context("#settings-view", settingsMenu);
  Menu.context("body", mainMenu);

  // Copy, paste and clear the selected key or knob from the keyboard.
  document.addEventListener("keydown", (e) => {
    if (e.defaultPrevented || $("#deck-view").classList.contains("hidden") || document.querySelector("dialog[open]")) return;
    if (/^(INPUT|TEXTAREA|SELECT)$/.test(document.activeElement?.tagName) || document.activeElement?.closest?.("#scene-list, .combo") || String(getSelection())) return;
    const k = e.key.toLowerCase();
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && k === "c") copySlot(sel.kind, sel.index);
    else if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && k === "v") pasteSlot(sel.kind, sel.index);
    else if (e.key === "Delete" && !e.ctrlKey) clearSlot(sel.kind, sel.index);
    else return;
    e.preventDefault();
  });
}
