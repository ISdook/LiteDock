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

The editor is laid out like Stream Dock: scenes on the left, the keyboard in the middle, the selected key's settings underneath, and the action library on the right.

- **Drag actions** from the library (Key / Knob tabs, with search) onto a key or knob, or click an action to put it on the selected key.
- **Drag apps, shortcuts, files or browser links** from your desktop or Explorer onto a key — LiteDock uses the app's own icon.
- **Drag keys onto each other** to swap them.
- Everything saves automatically.
- Default knobs (same as Stream Dock): **knob 1** switches scenes, **knob 2** is volume (press = mute), **knob 3** switches pages.
- Pressing a physical key/knob flashes it in the editor, so you always know which is which.

### Actions

- **Built in:** hotkey (including sequences), open app/file/shortcut, open website, type text, media & volume keys, mouse-wheel scroll, run a command, next/previous/go-to page, next/previous/go-to scene, key brightness.
- **Knob presets:** volume, scenes, pages, tracks, brightness, zoom, undo/redo, scrolling (mouse wheel, sideways or arrow keys), browser tabs, or your own left/right/press actions.
- **Shortcut packs:** Word, Excel, PowerPoint, Photoshop, Premiere Pro, Illustrator, After Effects.

### Plugins (Stream Dock & Stream Deck)

LiteDock runs plugins made for Mirabox **Stream Dock** and Elgato **Stream Deck** (same SDK): Discord (mute, deafen, screen share, camera, channels…), OBS, Spotify, Twitch, Premiere, Soundpad, webcam control and so on.

- Plugins you installed in Stream Dock are picked up automatically from its folder. **Plugins → Copy Stream Dock's plugins into LiteDock** keeps them even if you uninstall Stream Dock.
- **Install from a link:** paste a link into **Plugins** and press Install. It understands
  - Stream Dock store pages (`https://space.key123.vip/product/…`) — free plugins install straight away,
  - GitHub repositories (installs the newest release's `.streamDeckPlugin`) and direct `.streamDeckPlugin` / `.zip` links,
  - Elgato Marketplace pages (opened in the store window, see below).
- **Browse Stream Dock store / Browse Elgato Marketplace** open the store inside LiteDock. Press a plugin's **Get** / **Download** there and LiteDock installs it — no Stream Dock app needed. Paid Stream Dock plugins are bought in that window first. Elgato's own "Open in Stream Deck" button only talks to Elgato's app, so for Elgato plugins use a direct download (many plugins link one on GitHub or their website).
- **From file… / From folder…** take `.streamDeckPlugin` / `.sdPlugin` / `.zip` packages you already downloaded.
- A plugin only starts when one of its actions is on your keyboard, and stops when you remove it — unused plugins cost no CPU.
- Plugin settings pages open in the panel under the keyboard, just like in Stream Dock.
- Plugins written in Node.js use Stream Dock's bundled Node if it's installed; otherwise LiteDock offers a one-click download of the official Node.js runtime.
- Imported Stream Dock keys that use a plugin keep working with their settings.

### What isn't supported

Stream Dock's own K1 Pro keys for lighting (mode, speed, brightness) and the Win/Mac switch import as LiteDock's keyboard actions. Any other Stream Dock built-in K1 Pro key that LiteDock doesn't know stays on its key, marked ⚠, and does nothing; the import summary lists it.

## Keyboard settings

Switch the editor to **Keyboard** (top bar) to set up the K1 Pro's keyboard itself:

- **Lighting** – 16 effects with a live preview on the on-screen keyboard, speed, brightness, rainbow or one colour (presets + recent colours).
- **Key mapping** – click any key and make it another key, a media/system key, a shortcut (Ctrl/Shift/Alt/Win + key) or a lighting control, on any of the 4 layers. "Restore default" undoes it.
- **Key test** – press keys (and the LCD keys/knobs) and watch them light up green, with the key code, HID usage and how long it was held.
- **System** – Windows/macOS layout, lights-off timer, firmware version, clock sync (automatic on connect) and factory reset.

The tray menu has a **Keyboard lighting** page too (effect, brightness, speed, colour).

Everything is stored in the keyboard, so it keeps working without LiteDock running. The commands are the ones Mirabox's own keyboard page sends (same HID interface as the LCD keys).

## Backups

⚙ Settings → **Save backup…** writes a `.zip` with all your scenes and images. **Restore backup…** loads it back (e.g. on a new PC).

Your data lives in `%APPDATA%\LiteDock` (`config.json`, `state.json`, `images\`). The portable version keeps it in the `data` folder next to `LiteDock.exe`.

## Updates

- **Check for updates** (top bar or tray menu) looks at the latest GitHub release.
- With *Install updates automatically* on (default), LiteDock checks every few hours and updates itself silently while the editor window is closed. If the window is open you get an **Install now** banner instead.
- Downloads (installer or portable zip) are verified against `SHA256SUMS.txt` from the same release before they run.

## Problems and crashes

LiteDock writes errors and crashes to `errors.log` in its data folder (`%APPDATA%\LiteDock`, or the `data` folder next to a portable copy). Open **Settings → Error log** to read it, copy it, or report a problem on GitHub — please include the log. The same page shows `device.log` (keyboard connection) and `plugins.log` (plugins). If LiteDock crashed, it says so the next time you open it.

## Publishing a new version (maintainers)

Add a `## x.y.z — date` section with `- ` lines to `CHANGELOG.md` (`cargo test -p litedock-core` fails without it). That text is shown in LiteDock's What's new panel and used as the GitHub release notes.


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
- `src-tauri/` – the Windows app: HID connection thread, plugin host (Stream Deck SDK WebSocket protocol), Windows actions (SendInput/ShellExecute), tray, updater.
- `ui/` – the editor (plain HTML/CSS/JS, no framework).

## Credits

Protocol details come from Mirabox's official [StreamDock-Device-SDK](https://github.com/MiraboxSpace/StreamDock-Device-SDK) (K1 Pro: VID `0x6603`, PID `0x1015`, report id 4, 64×64 JPEG keys) and the reverse-engineering work in [mirajazz](https://github.com/4ndv/mirajazz). LiteDock is not affiliated with Mirabox.

## License

MIT
