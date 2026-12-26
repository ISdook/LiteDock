# Changelog

Shown in LiteDock's "What's new" panel after an update, and used as the GitHub release notes.
Newest first. Each version: `## x.y.z — date`, then one `- ` line per change.

## 1.1.1 — 2026-12-26
- **New tray icon.** Six clear keys that show on the taskbar, with a dot: green when the keyboard is connected, red (and grey keys) when it isn't, blue when an update is ready.
- **Knobs show their level.** Turn a volume or brightness knob and the icon becomes a ring, with a small card showing the number.
- **Hover card.** Pointing at the icon shows the keyboard, scene and page in your LiteDock style, instead of Windows' plain tooltip.

## 1.1.0 — 2026-12-24
- **Three styles: Dark, OLED and Liquid Glass.** Each has its own look. Pick one in **Settings → Appearance & style** or in the ⋯ menu.
- **Liquid Glass glows in the colours of your keys.** Clear glass floats over a soft light made from the key pictures of the page you're on, and it changes when you switch page. A slider sets how strong the glass is.
- **New layout.** Scenes, keyboard, key settings and actions are floating panels, with a new font and springy animations.
- **Right-click menus** on keys, knobs, scenes, pages, actions and the keyboard: copy, paste, swap, duplicate, move and more. Undo brings back what you cleared. The ⋯ button has everything else.
- **White controls.** Buttons and switches can be plain white instead of the accent colour.
- The Liquid Glass / Frosted / Solid choice is gone: Dark and OLED have their own panels, and Liquid Glass is a style now.
- Updates, dropped shortcuts and "Restart as administrator" no longer use hidden PowerShell or command windows.
- Fixed: starting a portable copy turned off "Start with Windows" for the installed LiteDock.

## 1.0.1 — 2026-12-24
- Fixed: after an update, the desktop, Start menu and taskbar shortcuts could keep showing the old icon. They now switch to the new one.

## 1.0.0 — 2026-12-24
- **LiteDock 1.0.** The first full release, with everything below on top of 0.5.5.
- **Liquid Glass.** A new glass material with light-bending edges. Choose Liquid Glass, Frosted or Solid in **Settings → Appearance & style**, and set how strong the glass is.
- **Settings is now a page** inside the main window, with grouped sections and search. The tray menu has a Settings item.
- **Zoom** the editor from 67% to 150% with Ctrl + / Ctrl - / Ctrl 0, Ctrl + mouse wheel or Settings.
- **New app icon,** a title bar that follows the theme, and numbers that sit centred on keys and badges.
- Fixed: settings LiteDock couldn't read are now kept as a copy instead of being overwritten by defaults.
- Fixed: plugin keys stopped working after installing or removing a plugin until you switched page, and a plugin could start twice.
- Fixed: quick changes could leave the keyboard showing the previous page; importing the same Stream Dock setup twice mixed up plugin keys.
- Fixed: a failed update download stayed on "Downloading…"; restarting as administrator left plugins running.
- Fixed: restoring an unrelated zip could wipe your scenes; a failed backup could destroy the older one; some non-English plugin file names could crash LiteDock.

## 0.5.5 — 2026-12-13
- **New frosted look.** LiteDock has a new design: deep navy glass panels with a soft warm glow, a steel-blue accent, pill-shaped buttons and switches, and status pills with a coloured dot. Settings now has a floating sidebar and its options sit in separate cards.
- **Side navigation.** The views and tools moved from the top bar to a sidebar on the left, with the number of scenes and plugins next to their names. On narrow windows it shrinks to an icon bar.
- **Dark and OLED only.** Pick Dark or OLED (true black, no glow) with the switch at the bottom of the sidebar. The Light and System themes are gone: if you used one, LiteDock now opens in Dark.
- The Windows 11 title bar, the tray menu and plugin settings pages use the same colours.
- Fixed: LiteDock could reopen to an empty Keyboard view when you closed it there; helper text and the pressed button colour were a little too dim to read; restoring a backup from a Light or System theme could open in OLED instead of Dark; Check for updates showed no sign it was working in the narrow sidebar and could start twice.

## 0.5.4 — 2026-12-13
- **Fixed: the window went black after switching views.** In 0.5.3, switching between LCD keys & knobs and Keyboard could leave the whole area below the top bar black once the fade finished. Views now always stay visible, also when you click back and forth quickly.
- **One Test button.** The key editor has a single ▶ Test button next to Clear key.
- **Clearer theme button.** The theme switch in the top bar shows an icon and the theme's name instead of a small dot.
- Fixed: titles imported from Stream Dock with short (#fff) or see-through (#ffffff80) colours showed as black; a scene or page could stay invisible if deleting it was called off while it faded out; the theme message named the old theme instead of the new one.

## 0.5.3 — 2026-12-13
- **Tab highlights follow you again.** The highlight on the top switcher, the Settings sidebar, the Keyboard tabs and every other switcher now slides to the tab you pick, instead of staying on the first one. LiteDock also stays fully idle while nothing changes.
- **Drag scenes to reorder them.** Grab a scene in the list and drop it where you want it. The new order is saved straight away and the scene knob follows it. You can also use Alt+Up / Alt+Down.
- **Stronger glass look.** With Glass effects on, panels are more see-through and blurred, with thin bright edges, and the selected tab sits on a sliding glass pill. Switching views fades in gently, unless Reduce motion is on.
- **Tidier key editor.** Everything in the key editor fits without scrolling at the normal window size, and Title colour and Background are now colour swatches.
- Fixed: the plus buttons next to Scenes and Page 1 were off-centre, and the theme button showed a plain dot in OLED mode instead of an icon.

## 0.5.2 — 2026-12-13
- **Drop browser links on keys.** Drag a link from Chrome, Edge or another browser onto a key and it becomes an Open website key.
- **Mouse-wheel scrolling.** A new **Scroll (mouse wheel)** action scrolls up, down or sideways. The knob's scrolling preset now uses the mouse wheel; sideways scrolling and the old arrow-key scrolling are presets too.
- **Better Key test.** The LCD keys and knobs now show their code and how long you held them, like the other keys.
- **Clearer Stream Dock imports.** Stream Dock's built-in K1 Pro keys that LiteDock doesn't know stay on their key marked ⚠ with a note, instead of asking you to install a plugin. Knobs show the ⚠ mark too.
- **Even lighter on the CPU.** LiteDock now waits for the keyboard to send something instead of checking it every second.

## 0.5.1 — 2026-12-12
- **Smoother motion everywhere.** Dialogs, menus and messages now slide and fade in, and fade out before they close (also with Esc). Switching views, tabs and Settings sections is quicker and never shows a blank frame, the selected tab's highlight slides to the one you pick, and lists like the action library and plugins appear one row after another.
- **Livelier buttons and switches.** Buttons, keys, switches and checkboxes react to hover and press with a small, quick movement, and the update progress bars fill smoothly.
- **Reduce motion.** A new **Reduce motion** switch in **Settings → Appearance** swaps sliding and zooming for quick fades. LiteDock also does this by itself when Windows' animation effects are off.

## 0.5.0 — 2026-12-12
- **A fresh new look.** LiteDock has a new glass design: soft see-through panels, thin borders, gentle shadows and smoother hovers across the editor, dialogs, tray menu and keyboard view. Prefer solid panels? Turn off **Glass effects** in **Settings → Appearance**.
- **Darker Dark, truly black OLED.** The Dark theme is deeper, and OLED is now pure black with very dark panels. A new **theme button** in the top bar switches between Dark, OLED, Light and System with one click, and LiteDock opens in your theme with no flash.
- **Settings, reorganised.** Settings now has clear sections (General, Appearance, Keys & device, Updates, Backup & data, Troubleshooting, About) and a **search box**: type a word and only matching settings show. Changes show a small **Saved** badge, risky buttons like **Restore backup** and **Clear log** sit in a Danger zone and ask first, and you can move around with the arrow keys. All your settings are kept.
- **Faster.** The action library, dragging, key previews and the keyboard view do less work, so the editor feels quicker, especially on big plugin lists.
- **Safer plugin installs.** Plugin files from a website other than the Stream Dock or Elgato store now ask before they install.
- Fixed: deleting a page while turning a knob could remove the wrong page; dropping several files on a key lost them all if one failed; a drag could get stuck after Alt+Tab; clicking inside a scene's name box while renaming switched scenes; and **Reset keyboard** cleared LiteDock's copy of your key mapping even if the reset failed.

## 0.4.2 — 2026-12-03
- **Hotkeys now work in games and emulators.** LCD keys and knobs set to a shortcut (Insert, Delete, Home, End, Page Up / Down, arrows, letters, F-keys…) now press the key like a real keyboard does — with its hardware scan code and held down for a moment — so games and emulators that ignored them before now see them. Insert / Delete / Home / End / Page Up / Down no longer turn into number-pad keys in games.
- Fast knob turns send their shortcuts one after another instead of mixing them up.
- **Games that run as administrator**: Windows blocks keys sent to them from normal programs. LiteDock now tells you when that happens, with a **Restart LiteDock as administrator** button — also in **Settings → General**.

## 0.4.1 — 2026-12-03
- **Themes!** New **Settings → Appearance** with four looks: **System** (follows Windows' light / dark setting and switches by itself), **Light**, **Dark** and **OLED** (true black, easiest on OLED screens). The tray menu follows it too.
- **Pick your accent colour**: 11 presets, any colour with the picker or a hex code, and **Reset to default**. Buttons, switches, highlights and focus outlines all follow it, and text on coloured buttons turns black or white by itself so it's always readable — even with yellow, cyan or very dark colours.
- Changes show instantly, are saved, and LiteDock opens in your theme straight away next time (no flash of the wrong colours). The window's title bar and scrollbars match too.
- Fixed the volume **Sound of** list not filling in (it broke in 0.4.0).

## 0.4.0 — 2026-12-03
- **Stream Dock's built-in keys now work in LiteDock.** Keys that showed ⚠ "needs a plugin" after an import because they were part of the Stream Dock app itself now just work: the K1 Pro **LED+ / LED−**, **LED speed + / −**, **LED mode change**, the **Win / Mac** switch, **Multimedia** and **Multi Action** keys. Setups you already imported are fixed automatically — no need to import again.
- New **Multi action**: one key runs several actions in a row (open an app, press a shortcut, change the lights…), with a pause you choose between steps.
- New **K1 Pro keyboard** actions in the library: lighting brighter / dimmer, next / previous effect, effect faster / slower and Windows / Mac layout — plus a **Keyboard lighting** knob preset.
- For plugins that really are missing, the import window and the key's settings now have a **Get** button that opens the Stream Dock store already searched for that plugin. Its Download button installs it straight into LiteDock, and the list updates by itself.
- After an update, LiteDock now **opens its window by itself** so you can see what's new — even if you start it minimized.
- Fixed a stray "null" line in the import window.

## 0.3.9 — 2026-12-03
- **Knobs are easier to spot and set up.** The editor now shows the knobs above the LCD keys, like on the keyboard. Each knob has a ✎ edit badge and a ring around it; hover a knob and turn arrows appear. Click it to choose what turning left, turning right and pressing it does.
- Until you click a knob for the first time, the rings pulse gently so you know they can be changed.
- A knob that's turned off on a page now looks dimmed and says "off".
- The keys and knobs shrink a little on small windows so everything fits.

## 0.3.8 — 2026-12-01
- **Choose whose volume a knob changes.** For Volume up, Volume down and Mute there's a new **Sound of** choice: the whole PC, the **app in front**, the **microphone**, a specific **output device** (speakers, headphones…) or a specific **app** like Spotify, Discord or a game. Changing it on one part of a knob updates the rest of that knob too.
- Pick how big each volume step is: 2 %, 5 % or 10 %.
- New knob preset in the library: **Volume of the app in front**.

## 0.3.7 — 2026-11-30
- New **Start minimized** switch in Settings → General: LiteDock starts in the tray without opening its window. Click the tray icon whenever you need it. (It replaces the old "Open the editor when I start LiteDock" switch, and your current choice is kept.)

## 0.3.6 — 2026-11-28
- **Error log**: LiteDock now writes errors and crashes to `errors.log` in its data folder. See it in the new **Settings → Error log**, with buttons to open it, copy it and report a problem on GitHub. The keyboard-connection and plugin logs are there too.
- If LiteDock crashes, it tells you the next time you open it, with what went wrong.
- When a plugin stops on its own, the log says which one and shows the last thing it printed.
- If a settings file is ever damaged, LiteDock keeps a copy of it before starting with defaults, so your setup can be recovered.

## 0.3.5 — 2026-11-27
- **Swap knobs**: drag a knob onto another knob to swap everything they do (turn left, turn right, press, plugin and name). Or use the new **⇄ Knob 1/2/3** buttons when a knob is selected.
- Dragging keys or knobs no longer selects text by accident.

## 0.3.4 — 2026-11-27
- **New Settings**: a bigger window with sections for General, LCD keys, Updates, Backup and About, with clear on/off switches.
- **Better auto-updater**: choose *Automatically* (downloads in the background and installs when you're not using LiteDock — your keys keep working), *Download, then ask me*, *Only tell me* or *Never check*, and how often to check (hourly, every 6 h or daily).
- Updates show their download progress, and once ready a **Restart now** button installs them in seconds.
- New options: open the editor when you start LiteDock, and show What's new after updates.

## 0.3.3 — 2026-11-27
- **What's new panel**: after every update LiteDock shows what changed. Open it again any time from Settings → What's new.
- The update banner's **Release notes** now shows the new version's changes inside LiteDock.

## 0.3.2 — 2026-11-27
- **Key test** no longer runs the LCD keys' and knobs' actions while you test them. They work again as soon as you leave the Key test tab, switch view, minimise or close the editor.

## 0.3.1 — 2026-11-27
- Tray menu: new **Keyboard lighting** page — effect, brightness, speed and colour without opening the editor.
- Keyboard section: new **Key test** tab. Pressed keys light up green with key code, HID usage and hold time; LCD keys and knobs count too.
- Fixed the tray menu sometimes closing right after it opened.

## 0.3.0 — 2026-11-27
- New **Keyboard** section for the K1 Pro's keyboard: 16 lighting effects with a live preview, speed, brightness, rainbow or one colour.
- **Key mapping** on 4 layers: make any key another key, a media key, a shortcut or a lighting control. Saved in the keyboard itself.
- **System**: Windows/macOS layout, lights-off timer, firmware version, clock sync and factory reset.

## 0.2.3 — 2026-11-27
- New dark tray menu: keyboard status, scene and page switching, key brightness, updates and quit.

## 0.2.2 — 2026-11-27
- Fixed the app freezing when web-based plugins (OBS, Time, Weather…) were put on a key.
- Plugin sign-in windows work (Discord, Spotify, Twitch…).
- The Test button now presses plugin keys.

## 0.2.1 — 2026-11-27
- Install plugins from a link: Stream Dock store pages, GitHub and direct `.streamDeckPlugin` files.
- Browse the Stream Dock store and Elgato Marketplace inside LiteDock; Get / Download installs straight away.

## 0.2.0 — 2026-11-26
- New editor: scenes, a drag-and-drop action library and a settings panel like Stream Dock's.
- Drag apps and files from the desktop onto keys.
- Stream Deck / Stream Dock plugins run in LiteDock.

## 0.1.3 — 2026-11-26
- Fixed garbled key images.

## 0.1.2 — 2026-11-26
- Fixed misplaced key images and cropped logos.

## 0.1.1 — 2026-11-26
- Portable version (no install).

## 0.1.0 — 2026-11-26
- First release: low-CPU replacement for Stream Dock, remembers your page, imports Stream Dock scenes and backups, updates itself from GitHub.
