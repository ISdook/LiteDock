# LiteDock: handover notes

LiteDock is a light Windows replacement for the Mirabox Stream Dock app, for the K1 Pro keyboard (LCD keys,
knobs, key lighting and remapping). Rust + Tauri 2, WebView2, plain-JS UI.

## Layout
- `core/`: platform-free logic (`litedock-core`): config model (`model.rs`), key image rendering
  (`render.rs`), title bar colours per theme (`frame.rs`), engine, importer. Unit tests live here.
- `src-tauri/`: the Windows app (`litedock`): `main.rs` (commands, windows, tray, zoom, title bar colours),
  `plugins.rs` (Stream Dock plugin host, needs Node.js),
  `tray.rs` (tray icon state and the card by it; the icon is drawn in `core/src/trayicon.rs`), `updater.rs`, `store.rs`, `errlog.rs`, `dragdrop.rs`.
  `icons/` holds the app icon in every size (made by `tools/icons/make-icons.py` from `icons/source.png`).
- `ui/`: the editor (`index.html`, `app.js`, `style.css` with the tokens and parts, `glass.css` with the floating
  layout, menus and Liquid Glass material), tray menu (`tray.html`), tray hover / knob card (`traycard.html`), `theme.js` (Dark / OLED / Liquid Glass, accent, White
  controls, glass strength), `liquid-glass.js` (Liquid Glass lens and sheen), `key-glow.js` (the glow behind it), `motion.js` (springs, sliding pills, the
  hover lens, draggable switches), `menu.js` (glass menus, also used for every `<select>`), `app-menus.js` (what is in
  each menu, copy / paste / undo), `keyboard.js` (Keyboard view), `assets/fonts/` (Source Serif 4, OFL),
  `check-contrast.mjs` (WCAG check of every theme and accent).
- `tools/ui-shots/`: Playwright scripts with a stand-in backend (`mock.js`, `data.json`): `shots.mjs`
  (pictures), `stress.mjs` (stress test; `stress.mjs <dir> glass` runs one theme), `centering.mjs` (checks every
  number is centred in its box, on the drawn pixels). `sample.mjs` opens the UI with a tidy sample setup for
  `readme.mjs` (README pictures), `menus.mjs` (every menu, page and dialog) and `film.mjs` (a smooth video).
  `tools/win-shots/shots.ps1` pictures the real built app on Windows.
- `CHANGELOG.md`: shown in the app's What's new panel and used as the GitHub release notes.

## Build and test
- Core tests (any OS): `cargo test -p litedock-core`
- UI checks: `for f in ui/*.js; do node --check "$f"; done` and `node ui/check-contrast.mjs`
- App tests and build (Windows): `cargo test -p litedock`, then `npm ci` and `npx tauri build`
- CI (`.github/workflows/build.yml`): every push and PR runs the tests and the Windows build.
  Starting it by hand (workflow_dispatch) also runs the picture, stress and centring jobs and a Windows Defender scan
  of the build (`compare_run` scans an earlier run's build too, `scan_run` only scans a finished run); the centring check
  only reports and doesn't fail the run.
- **Releases**: a push to `main` publishes a GitHub release only when the version in `src-tauri/Cargo.toml`
  has no release yet. Users get it through the in-app updater, so bump the version and add a CHANGELOG entry
  only when a release is wanted.

## Rules the owner has set
- Three separate themes: Dark, OLED and Liquid Glass (Light and System were removed on purpose). Liquid Glass is a
  theme of its own, never a material on top of Dark or OLED.
- OLED stays burn-in friendly: true black canvas, only a faint glow close to panels.
- Settings is a page inside the main window, never a pop-up or separate window.
- The title bar follows the theme (pure black in OLED).
- The app's icon, name and version appear once (the version lives in Settings > About).
- Test builds are handed over as ready-to-run exes. No merge, version bump or release without the owner's word.

## State at 1.0.0 (Dec 2026)
1.0.0 ships Round 1 (Liquid Glass / Frosted / Solid materials with a strength slider), Round 2 (Settings as an
in-window page, themed title bar, window zoom, new app icon, centred numbers) and a bug-check pass.
README pictures come from `tools/ui-shots/readme.mjs`.

1.1.0: the window was rebuilt as floating Liquid Glass panes with a serif font, spring
animations and right-click menus, after a template the owner picked. Liquid Glass became a third theme (`theme: "glass"`:
clear panes over a soft glow made from the page's key pictures, `ui/key-glow.js`, after AniTrack) and the Liquid Glass / Frosted / Solid material picker was removed: Dark has frosted
panels, OLED black ones, and all are solid while Windows' transparency effects are off.

Still open:
- At zoom steps between 100% (80, 90, 110, 125%) a few numbers sit up to about one screen pixel off,
  from text snapping to whole pixels.
- One picture of the real app in Dark Liquid Glass on a CI machine without a GPU showed a small dark speck;
  not seen elsewhere and not confirmed on a real PC.
- Lighting, key mapping and factory reset have not been tested against a real keyboard in CI.
