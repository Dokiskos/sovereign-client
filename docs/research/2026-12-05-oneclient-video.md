# OneClient showcase notes (video: "Is OneClient Better Than Lunar Client?", 26mph, youtu.be/7SH3gKK-td4)

Watched 0:21–10:10 locally (frames). Reference for ideas only; nothing copied.

## Launcher (desktop app)
- Window floats over the desktop wallpaper (translucent/blurred backdrop). Top nav: Home · Versions · Browse · Wardrobe; right: friends, notifications (badge), account avatar, window buttons.
- **Home:** big hero of the last-played instance ("26.3 Fabric · OneClient · Wilderness Bound", "Folder in use"), row of recent instance tiles with art + a grid button for all.
- **Versions:** tabs All / OneClient / Custom / Modpacks, search, filter, list/grid toggle; cards grouped by MC version; right detail panel (art, name, Minecraft/Loader/Last played, update description, Launch + settings + folder buttons).
- **Launch progress toast** top-right: "Launching 1.8.9 Fabric — Downloading Minecraft" with a progress bar → "Complete".
- **Settings sidebar:** Launcher settings, Java, Storage, Appearance, APIs, Language · Game: Minecraft settings, Accounts · About: Developer options, Changelog. Footer shows client version, Windows build, CPU, total RAM. Search box for settings.
  - Launcher settings rows (icon + title + description + control + per-row reset): Crash Reporting (On), Start Maximized, Terms & Privacy (Review), While Playing (Keep visible ▾), Open Game Log on Launch, When Closed (Exit ▾), Show Tray Icon.
  - Appearance: accent color themes (seen switching to a full green theme).
- **Accounts:** 3D skin preview ("Drag to rotate"), active account card, Add Microsoft / Add offline, account list with default badge, refresh/edit/delete.
- **Wardrobe:** Cosmetics / Outfits / Skins tabs, categories (Popular, New, Cape, Back, Wings, Glove, Hat, Aura, Boots, Shoulder), sort, cart, outfit presets (Outfit #1 ◀ ▶ +), large 3D preview; "ANIMATED" tags; free items.

## In-game
- **First-run setup wizard inside Minecraft** ("Continuing with Mods"): one card per feature with a preview image, one-line description, sliders/toggles (e.g. Fire Overlay height/fade, Wavey Capes on/off, 3D Skin Layers depth), an FPS-cost badge, step dots, Back / Skip setup / Next, and "Where to change this later" screens showing the exact settings path.
- **Custom main menu:** top nav Play · Wardrobe · Marketplace · Social · Stats · News; Discord, notifications, settings, account. Left column: FPS + frame time, **music widget controlling the system's now-playing media**, "Press Enter to open Social", profile. Right: Singleplayer/Multiplayer switch, featured server card (icon, online players, ping), big Play button, Recent servers row, "All 36". Prompt "Prefer vanilla Minecraft? Keep OneClient / Use vanilla".
- **Toasts:** "Welcome to OneConfig! Press Right Shift…", **party invite with Accept/Deny**.
- **HUD editor:** drag-and-drop previews of every HUD element (screenshot preview, party list, inventory HUD, title/subtitle, chat preview, keyboard shortcuts, sound subtitles, keystrokes WASD/LMB/RMB, FPS, CPS, scoreboard).
- Showcase FPS ~1000 on 1.8.9 with a strong PC.

## Second, denser pass (6:17–10:05, 10:10–20:10)
- **Server connect dialog** restyled: server icon, name, address, step text ("Downloading terrain"), progress bar, Cancel — over a blurred world.
- **In-game Mods menu (Right Shift):** left sidebar "Mods & Options" (Mods, Profiles, Keybinds, Screenshots), "OneClient" (General, Cosmetics, Lobby, Main menu, Party…), bottom "Edit HUD" + account. Top: search, back/forward, category chips (All, Favorites, Hypixel, Visuals, HUD, Utility, Quality of Life, Other). Grid of mod cards (icon + name bar; blue bar = enabled, grey = disabled; hover shows favorite/visibility icons). Mods seen: Old Animations, Screens, Screenshots, Chat Visuals, Overlays, Shake Tweaks, Block Highlight, Better Screens, Freelook, Snaplook, Auto Text, Custom Crosshair, FOV Changer.
- **Music player HUD** (top-right): cover, title/artist (e.g. "Midnight City — M83"), prev/pause/next, progress — controls whatever plays on the PC. **Lyrics HUD**: "word by word as you listen, synced to your music".
- **HUD library panel:** "Click to add · Drag to place it yourself", search, guided tour bubbles (Add HUDs — Skip tour / Back / Next). HUDs: Player Preview, Potion Effects, Inventory, Lyrics, Keystrokes (WASD/LMB/RMB), analog Clock, Digital Clock, Reach, Armor Status, CPS, **Weather (real local weather, "Partly Cloudy, 21°C")**, FPS, Combo, Block Above, counters, Ping, party list, screenshot preview, sound subtitles.
- **HUD element settings panel:** tabs Settings / Style / Layout. FPS HUD: format string with tokens `#fps #avg #p50 #p95 #p99 #low1 #low01 #cst` (average, median, 95th/99th percentile, 1% and 0.1% lows, consistency), update rate slider, accuracy, trailing zeros, prefix/suffix. Selected element shows a small toolbar (move, hide, lock, delete) and its size.
- Right-edge vertical quick-action buttons in the HUD editor.
- Gameplay part (10:10–20:10): Bedwars on 1.8.9 with keystrokes + FPS (≈1,100–2,000 FPS) + CPS + ping HUDs; no new features.

## Ideas for Doki (to discuss)
1. Launch progress toast with steps (downloading / installing / launching / complete).
2. Settings page restructure: sidebar categories + search + per-row reset + system info footer.
3. Appearance: accent/theme picker (ties into the aurora / sunset theme request).
4. Home hero = last played + recent tiles (Doki library already close).
5. In-game first-run wizard and HUD editor → needs our own Fabric mod (Doki Client mod), later phase.
6. Music widget (system media controls) → fits the Spotify roadmap item.
7. Party invites / social in-game → social phase.
8. Wardrobe/cosmetics → needs server; social phase.
9. Doki's own FPS readout (launcher side, FPS Profiles / Akıcılık): show avg, 1% low and 0.1% low like OneClient's FPS HUD tokens — far more meaningful than a single FPS number.
10. Styled "connecting / downloading" dialogs with server icon + progress (our install/launch flows).
11. Guided first-run tours (bubbles with Skip / Back / Next) for the Minecraft page and the New Profile modal.
