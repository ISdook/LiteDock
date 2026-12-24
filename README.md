<p align="center"><img src="src-tauri/icons/128x128.png" width="96" alt=""></p>
<h1 align="center">LiteDock</h1>
<p align="center">A light replacement for the Mirabox <b>Stream Dock</b> app, made for the <b>Mirabox K1 Pro</b> keyboard (6 LCD keys + 3 knobs).</p>
<p align="center">
  <a href="https://github.com/ISdook/LiteDock/releases/latest"><b>Download for Windows</b></a> ·
  <a href="CHANGELOG.md">What's new</a> ·
  <a href="LICENSE">MIT</a>
</p>

![LiteDock 1.1 in the Liquid Glass theme: scenes on the left, the keyboard in the middle, actions on the right](docs/screenshots/editor-glass.png)

## Why LiteDock

- **About 0% CPU when idle.** The keyboard thread sleeps until a key is pressed, a GIF frame is due or a heartbeat is needed (every 10 s). Key images are drawn once and cached.
- **No browser running in the background.** The editor is a WebView2 window that only exists while it's open. Close it and LiteDock stays in the tray.
- **It remembers where you were.** Your scene and page are saved on every change, so a restart brings you back to the same place.
- **Brings your Stream Dock setup with you.** Scenes, pages, key images (GIFs too), titles, hotkeys, apps, websites and knob functions, from Stream Dock's folder, a copy of it, or an export file.
- **Updates itself** from this repo's releases, checked against SHA-256 sums.

## New in 1.1

- **Three styles:** Dark, OLED and Liquid Glass, each with its own look.
- **Liquid Glass** is clear glass over a soft glow in the colours of your own keys. Switch page and the light changes with it.
- **A new layout** of floating panels with springy animations.
- **Right-click menus** on keys, knobs, scenes, pages, actions and the keyboard, with copy, paste, swap and undo.

The full list is in the [changelog](CHANGELOG.md).

## Pictures

| Dark | OLED |
| --- | --- |
| ![The editor in the Dark theme](docs/screenshots/editor-dark.png) | ![The editor in the OLED theme](docs/screenshots/editor-oled.png) |

| Liquid Glass takes the colours of the page | Right-click menus |
| --- | --- |
| ![Another page in Liquid Glass, with a red and green glow from its keys](docs/screenshots/page-glow.png) | ![A key's right-click menu with the list of actions open](docs/screenshots/menu.png) |

| Keyboard lighting | Settings |
| --- | --- |
| ![The Keyboard view with the lighting effects](docs/screenshots/keyboard.png) | ![The Appearance & style page with the three themes](docs/screenshots/settings.png) |

<p align="center">
  <img src="docs/screenshots/tray-dark.png" width="250" alt="Tray menu in Dark">
  <img src="docs/screenshots/tray-oled.png" width="250" alt="Tray menu in OLED">
  <img src="docs/screenshots/tray-glass.png" width="250" alt="Tray menu in Liquid Glass">
</p>

*The pictures show the real interface with sample data.*

## Install

1. Download `LiteDock_x.y.z_x64-setup.exe` from [Releases](https://github.com/ISdook/LiteDock/releases/latest) and run it (installs for your user, no admin needed).
2. **Quit Stream Dock** (tray icon → Exit) and turn off its autostart (Task Manager → Startup apps). Only one app can drive the keyboard's screens at a time.
3. Open LiteDock → **Import** → *Stream Dock on this PC* → **Import**.

**Portable:** download `LiteDock_x.y.z_x64-portable.zip`, unzip it anywhere and run `LiteDock.exe`. Settings live in the `data` folder next to it, and updates replace the exe in place. It needs the WebView2 Runtime (built into Windows 11).

LiteDock isn't code signed yet, so Windows may warn about a new version. Every release lists the SHA-256 sums of its files in `SHA256SUMS.txt`, and GitHub Actions builds them from this source.

The installed version starts with Windows, in the tray. You can change that in **Settings → Startup & games**.

## Using it

Scenes are on the left, the keyboard in the middle, the selected key's settings underneath and the action library on the right.

- **Drag actions** onto a key or knob, or click one to put it on the selected key.
- **Drag apps, shortcuts, files or browser links** from your desktop onto a key.
- **Drag keys onto each other** to swap them, and drag scenes to reorder them.
- **Right-click anything** (keys, knobs, scenes, pages, actions, the keyboard) for its menu. The ⋯ button at the top right has everything else.
- Everything saves automatically.
- Default knobs: **knob 1** switches scenes, **knob 2** is volume (press to mute), **knob 3** switches pages.

### Actions

- **Built in:** hotkeys and hotkey sequences, open an app or file, open a website, type text, media and volume (whole PC, one app, one device or the microphone), mouse-wheel scroll, run a command, multi actions, page and scene switching, key brightness, keyboard lighting.
- **Knob presets:** volume, app volume, scenes, pages, tracks, brightness, zoom, undo/redo, scrolling, browser tabs, or your own left, right and press actions.
- **Shortcut packs:** Word, Excel, PowerPoint, Photoshop, Premiere Pro, Illustrator, After Effects.

### Plugins (Stream Dock and Stream Deck)

LiteDock runs plugins made for Mirabox Stream Dock and Elgato Stream Deck (same SDK): Discord, OBS, Spotify, Twitch and so on.

- Plugins installed in Stream Dock are picked up from its folder. **Copy Stream Dock's plugins** keeps them if you uninstall it.
- **Install from a link:** a Stream Dock store page, a GitHub repository, a direct `.streamDeckPlugin` / `.zip` link, or an Elgato Marketplace page (opens in the store window).
- **Install from a file or folder** you already downloaded.
- Browse either store inside LiteDock. Elgato's own "Open in Stream Deck" button only works with Elgato's app, so use a direct download for those.
- A plugin only runs while one of its actions is on your keyboard. Node.js plugins use Stream Dock's Node if present, or a one-click download.

Stream Dock built-in K1 Pro keys that LiteDock doesn't know stay on their key marked ⚠ and do nothing.

## Keyboard

The **Keyboard** view sets up the K1 Pro itself, and the settings are stored in the keyboard.

- **Lighting:** effects with a live preview, speed, brightness, rainbow or one colour.
- **Key mapping:** turn any key into another key, a media key, a shortcut or a lighting control, on 4 layers.
- **Key test:** press keys, LCD keys and knobs and see their codes and hold time.
- **System:** Windows or macOS layout, lights-off timer, firmware version, clock sync and factory reset.

## Look

Pick a style in **Settings → Appearance & style** or in the ⋯ menu.

- **Dark:** deep navy panels with a soft warm glow.
- **OLED:** true black with black panels, so unlit pixels stay off.
- **Liquid Glass:** clear glass that bends the light at its edges, over a glow made from the key pictures of the page you're on. A slider sets how strong the glass is.

You can also choose an accent colour or plain white controls, zoom from 67% to 150% (`Ctrl` `+` / `-` / `0`) and turn on Reduce motion. With Windows' transparency effects off, every style uses solid panels.

## Backups, updates and problems

- **Backup:** Settings → *Backup & data* saves your scenes and images to a `.zip` and restores it. Data lives in `%APPDATA%\LiteDock`, or `data` next to a portable copy.
- **Updates:** automatic by default, installed while the editor is closed. You can also check by hand.
- **Problems:** Settings → *Troubleshooting* shows the error, device and plugin logs and lets you report an issue. Please include the log.

## Build from source

Requirements: Rust (stable), Node.js 20+, Windows 10/11 with WebView2.

```sh
npm ci
npx tauri build            # installer in target/release/bundle/nsis/
cargo test                 # all tests
```

- `core/`: platform-free logic (K1 Pro protocol, config, scene and page engine, importer, key images)
- `src-tauri/`: the Windows app (keyboard connection, plugin host, actions, tray, updater)
- `ui/`: the editor (plain HTML, CSS and JavaScript)
- `tools/`: picture, stress and centring checks. `node tools/ui-shots/readme.mjs` renders the pictures above.

## Publishing a new version

1. Add a `## x.y.z — date` section with `- ` lines to `CHANGELOG.md`. It becomes the release notes and the What's new panel.
2. Set `version` in `src-tauri/Cargo.toml` (and `package.json`).
3. Push to `main`. GitHub Actions builds and publishes the release if that version doesn't exist yet.

## Credits

Protocol details come from Mirabox's [StreamDock-Device-SDK](https://github.com/MiraboxSpace/StreamDock-Device-SDK) and [mirajazz](https://github.com/4ndv/mirajazz). LiteDock is not affiliated with Mirabox.
