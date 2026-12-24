// Stand-in for LiteDock's Tauri backend, so the UI can be rendered in a plain browser for screenshots
// (tools/ui-shots/shots.mjs). Answers the commands the start-up screens ask for with sample data.
(function(){
  const D = window.__LD_DATA;
  window.__errs = [];
  window.addEventListener("error", (e) => window.__errs.push(String(e.message) + " @" + (e.filename||"") + ":" + e.lineno));
  window.addEventListener("unhandledrejection", (e) => window.__errs.push("rejection: " + (e.reason && (e.reason.stack || e.reason))));
  const effects = [["static","Static"],["gradual","Gradient"],["breathing","Breathing"],["wave","Wave"],["freely","Ripple"],["windmill","Windmill"],["fountain","Fountain"],["fireworks","Fireworks"]];
  const answers = {
    bootstrap: () => ({ config: D.cfg, state: { ...D.state, sceneId: D.cfg.scenes[0].id }, version: "1.1.0", device: "K1 Pro", update: { state: "latest", lastChecked: 0 }, dataDir: "C:\\Users\\me\\AppData\\Roaming\\LiteDock", portable: false, streamdockFound: false, whatsNewSince: null, lastCrash: null }),
    list_plugins: () => window.__LD_PLUGINS || ({ plugins: [], hasNode: true }),
    previews: (a) => window.__LD_PREVIEWS?.(window.__saved || D.cfg, a) || Array(6).fill(null).map(()=>""),
    kbd_state: () => ({ connected: true, info: { effect: 3, speed: 3, brightness: 80, mac: false, firmware: "V3.K1_PRO.03.006", customColor: false, hsv: null, sleep: 300, sleepKnown: true }, effects, sleepChoices: [60,300,600,900,1800] }),
    kbd_layer: () => [],
    admin_status: () => false,
    audio_targets: () => ({ devices: [], apps: [] }),
    update_status: () => ({ state: "latest", lastChecked: 0 }),
    changelog: () => window.__LD_CHANGELOG || [],
    read_log: () => ({ text: "", errors: 0, crashes: 0 }),
    save_config: (a) => { window.__saved = a.config; return { ...D.state, sceneId: a.config.scenes[0].id }; },
    set_location: (a) => ({ ...D.state, ...a }),
    tray_info: () => ({ version: "1.1.0", device: "K1 Pro", scenes: D.cfg.scenes.map((s) => ({ id: s.id, name: s.name, pages: s.pages.length })), sceneId: D.cfg.scenes[0].id, page: 0, brightness: 80, update: null }),
  };
  window.__calls = [];
  // Backend events the screenshots can fake, e.g. window.__setDevice(null) for an unplugged keyboard.
  window.__listeners = {};
  window.__setDevice = (name) => (window.__listeners.device || []).forEach((cb) => cb({ payload: name }));
  const invoke = (cmd, args) => new Promise((res) => setTimeout(() => { window.__calls.push(cmd); const f = answers[cmd]; res(f ? f(args || {}) : null); }, 5));
  window.__TAURI__ = {
    core: { invoke, convertFileSrc: (p) => p },
    event: { listen: (name, cb) => { (window.__listeners[name] ||= []).push(cb); return Promise.resolve(() => {}); }, emit: () => Promise.resolve() },
    webviewWindow: { getCurrentWebviewWindow: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }) },
    window: { getCurrentWindow: () => ({ onDragDropEvent: () => Promise.resolve(() => {}), setSize(){}, hide(){} }) },
    dpi: { LogicalSize: function(){} },
  };
})();
