# Doki Launcher

A lightweight Windows game launcher that puts all your PC games in one place. Built with Rust and Tauri 2.

> The source code is currently private. This repository is the project's public page.

## What it does today (v0.2.1)

- **One library for all your games.** Doki finds installed games from Steam, Epic Games, GOG, EA, Ubisoft Connect, Battle.net, Xbox, Riot and Roblox automatically. Other games can be added by hand.
- **Cover art.** Covers come from the Steam cache and store, and optionally from SteamGridDB. When there is no cover, the game's own icon is used.
- **Stays out of the way.** When a game starts, Doki closes its window and waits in the tray, freeing its memory. It comes back when the game ends.
- **Native and light.** Rust back end with a small web UI. Free, with no ads, no accounts and no telemetry.

## In development: Minecraft

- Separate Minecraft instances for any version, with vanilla, Fabric, Forge or NeoForge.
- **Doki Client** instances: a ready-made Fabric performance and HUD bundle for Minecraft 1.16.5 to 26.3.
- Mod and modpack browser for Modrinth and CurseForge, with automatic dependency handling and one-click undo.
- Mods are always downloaded from their original source (Modrinth CDN or the CurseForge API/CDN), so every download counts for the author. Mods whose authors disabled third-party distribution are not downloaded. The user is sent to the mod's page instead.
- Requires a legitimate copy of Minecraft: Java Edition.

## Platform

Windows 10 and 11 (x64). Requires the WebView2 runtime, which ships with Windows 11.

## Not affiliated

Doki Launcher is not affiliated with Mojang, Microsoft, CurseForge, Overwolf, Modrinth, Valve, Epic Games or any other platform it supports.
