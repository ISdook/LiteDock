# LiteDock

A lightweight replacement for the Mirabox **Stream Dock** app, made for the **Mirabox K1 Pro** keyboard (6 LCD keys + 3 knobs).

Why it exists:

1. **Stream Dock uses a lot of CPU.** It runs a Qt + Chromium (CEF) UI, a Node.js plugin host and a GIF loop that wakes up every 3 ms, even when the window is closed.
2. **Stream Dock forgets where you were.** After closing/restarting it goes back to the first page.

LiteDock fixes both:

- **~0% CPU when idle.** The keyboard thread blocks until a key is pressed, a GIF frame is due, or a heartbeat is needed (every 10 s). Key images are rendered once and cached, not re-encoded every time.
- **No browser running in the background.** The editor window is a small WebView2 page that only exists while it's open. Close it and LiteDock stays in the tray with just the tiny native background process.
- **Remembers your scene and page** on every change, so after a restart (or a PC reboot) you're exactly where you left off.
- **Imports your Stream Dock setup**: scenes, pages, key images (including GIFs), titles, hotkeys, apps, websites and knob functions — straight from Stream Dock's folder on your PC, from a copied folder, or from an exported/backup file.
- **Check for updates** button and **automatic updates** from this repo's GitHub releases (SHA-256 verified).

## Install

1. Download `LiteDock_x.y.z_x64-setup.exe` from [Releases](https://github.com/ISdook/LiteDock/releases/latest) and run it (installs for your user, no admin needed).
2. **Quit Stream Dock** (tray icon → Exit) and turn off its autostart (Task Manager → Startup apps). Only one app can drive the keyboard's screens at a time.
3. Open LiteDock → **Import from Stream Dock** → *Stream Dock on this PC* → **Import**.

**Portable version:** download `LiteDock_x.y.z_x64-portable.zip` instead, unzip it anywhere (e.g. a USB stick) and run `LiteDock.exe`. Nothing is installed; settings live in the `data` folder next to the exe, and updates replace the exe in place. Needs the WebView2 Runtime (built into Windows 11). The portable copy doesn't add itself to Windows startup unless you turn that on.

The installed version starts with Windows (in the tray) by default — you can change that in ⚙ Settings.

## Using it

- Click a scene on the left, a page tab on top, then click a key or knob to edit it. Everything saves automatically.
- Drag keys onto each other to swap them.
- Default knobs (same as Stream Dock): **knob 1** switches scenes, **knob 2** is volume (press = mute), **knob 3** switches pages.
- Pressing a physical key/knob flashes it in the editor, so you always know which is which.

### Actions

Hotkey (including sequences), open app/file/shortcut, open website, type text, media & volume keys, run a command, next/previous/go-to page, next/previous/go-to scene, key brightness.

### What isn't imported

Stream Dock **plugins** (weather, OBS, Spotify, etc.) and the K1 Pro's **keyboard-RGB keys** (LED mode/speed/brightness, Win/Mac switch) can't run in LiteDock. They are imported with their image and marked ⚠ so you can replace them. The keyboard's own Fn shortcuts for RGB still work.

## Backups

⚙ Settings → **Save backup…** writes a `.zip` with all your scenes and images. **Restore backup…** loads it back (e.g. on a new PC).

Your data lives in `%APPDATA%\LiteDock` (`config.json`, `state.json`, `images\`). The portable version keeps it in the `data` folder next to `LiteDock.exe`.

## Updates

- **Check for updates** (top bar or tray menu) looks at the latest GitHub release.
- With *Install updates automatically* on (default), LiteDock checks every few hours and updates itself silently while the editor window is closed. If the window is open you get an **Install now** banner instead.
- Downloads (installer or portable zip) are verified against `SHA256SUMS.txt` from the same release before they run.

## Publishing a new version (maintainers)

1. Bump `version` in `src-tauri/Cargo.toml` (e.g. `0.1.1`).
2. Commit and push to `main`.
3. GitHub Actions builds the installer and, because that version has no release yet, publishes release `v0.1.1` with the installer and `SHA256SUMS.txt`. Every LiteDock install picks it up (pushes that don't change the version just build).

## Build from source

Requirements: Rust (stable), Node.js 20+, Windows 10/11 with WebView2 (preinstalled on Windows 11).

```sh
npm ci
npx tauri build        # installer in target/release/bundle/nsis/
cargo test -p litedock-core
```

Layout:

- `core/` – platform-independent logic: K1 Pro HID protocol, config model, scene/page engine, Stream Dock importer, key image rendering (all unit-tested).
- `src-tauri/` – the Windows app: HID connection thread, Windows actions (SendInput/ShellExecute), tray, updater.
- `ui/` – the editor (plain HTML/CSS/JS, no framework).

## Credits

Protocol details come from Mirabox's official [StreamDock-Device-SDK](https://github.com/MiraboxSpace/StreamDock-Device-SDK) (K1 Pro: VID `0x6603`, PID `0x1015`, report id 4, 64×64 JPEG keys) and the reverse-engineering work in [mirajazz](https://github.com/4ndv/mirajazz). LiteDock is not affiliated with Mirabox.

## License

MIT
