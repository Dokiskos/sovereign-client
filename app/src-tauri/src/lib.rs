mod activity;
mod autostart;
mod chess;
mod clips;
mod voice;
mod commands;
mod discord;
mod logfile;
mod mcserver;
mod playit;
mod minecraft;
pub mod updater;

use std::sync::atomic::Ordering;
use std::sync::Mutex;

use aurum_library::{scan::steam::SteamScanner, LibraryStore};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent};

/// Tray and second-launch handlers run on the main thread, where building the webview can deadlock.
fn show_from_tray(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || commands::show_main(&app));
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut logger = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"));
    if let Some(f) = logfile::open() {
        logger.target(env_logger::Target::Pipe(Box::new(f)));
    }
    logger.format_timestamp_secs().init();
    log::info!("Sovereign Client {} started", env!("CARGO_PKG_VERSION"));
    // Release builds abort on panic: write what happened first.
    std::panic::set_hook(Box::new(|info| log::error!("crash: {info}")));
    tauri::Builder::default()
        // First: a second launch only brings this instance's window back, then exits.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| show_from_tray(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let appdata = std::env::var_os("APPDATA").ok_or("APPDATA is not set")?;
            let data_dir = std::path::PathBuf::from(appdata).join("Doki Launcher");
            std::fs::create_dir_all(&data_dir)?;
            // Not "$APPDATA/..." in tauri.conf.json: Tauri 2 resolves that under the app identifier.
            app.asset_protocol_scope().allow_directory(&data_dir, true)?;
            // FPS-profile changes left by a crash (power plan, frozen apps) are undone first.
            let journal = aurum_library::tune::Journal::new(commands::tune_journal(&data_dir));
            if aurum_library::tune::Engine::new(&aurum_library::tune::WindowsOps, &journal).recover_on_startup() {
                log::warn!("reverted FPS profile changes left from the last run");
            }
            let store = LibraryStore::load(&commands::store_path(&data_dir));
            // User-picked art can live anywhere; the dialog grants it for one session only.
            for art in store.art_overrides.values() {
                for p in art.hero.iter().chain(&art.logo) {
                    let _ = app.asset_protocol_scope().allow_file(p);
                }
            }
            if let Some(steam) = SteamScanner::detect() {
                let dir = steam.steam_root.join("appcache").join("librarycache");
                app.asset_protocol_scope().allow_directory(dir, true)?;
                app.asset_protocol_scope().allow_directory(steam.steam_root.join("config").join("avatarcache"), true)?;
            }
            let mc = minecraft::McState::new(data_dir.join("minecraft"));
            for art in mc.user_art() {
                let _ = app.asset_protocol_scope().allow_file(art);
            }
            app.manage(mc);
            app.manage(updater::Updater::default());
            app.manage(chess::Engine::default());
            app.manage(clips::Clips::default());
            app.manage(mcserver::McServer::default());
            app.manage(discord::start(store.discord_rpc));
            if store.start_with_windows {
                // Rewritten each start: the exe path could have moved.
                let _ = autostart::set(true);
            }
            let to_tray = std::env::args().any(|a| a == autostart::TRAY_ARG);
            app.manage(Mutex::new(commands::AppState {
                store,
                games: vec![],
                data_dir,
                scanning: false,
                running: None,
                last_played: None,
                window_geom: None,
            }));

            let show = MenuItem::with_id(app, "show", "Show Sovereign Client", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let mut tray = TrayIconBuilder::new()
                .tooltip("Sovereign Client")
                .menu(&Menu::with_items(app, &[&show, &quit])?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "show" => show_from_tray(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, e| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                        show_from_tray(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            if to_tray {
                // Started with Windows: no window, just the tray (HIDDEN keeps the app alive).
                if let Some(w) = app.get_webview_window("main") {
                    commands::HIDDEN.store(true, Ordering::SeqCst);
                    if w.destroy().is_err() {
                        commands::HIDDEN.store(false, Ordering::SeqCst);
                    }
                }
            }
            clips::supervise(app.handle().clone());
            commands::start_initial_scan(app.handle().clone());
            updater::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            chess::chess_engine_ready,
            chess::chess_engine_install,
            chess::chess_eval,
            chess::chess_bestmove,
            clips::clips_ready,
            clips::clips_install,
            clips::clips_list,
            clips::clips_folder,
            clips::clips_open_folder,
            clips::clip_rename,
            clips::clip_delete,
            clips::clips_test_sound,
            voice::voice_ready,
            voice::voice_install,
            voice::voice_listening,
            mcserver::mc_server_status,
            playit::playit_link,
            mcserver::mc_server_start,
            mcserver::mc_server_command,
            mcserver::mc_server_stop,
            mcserver::mc_server_new_address,
            mcserver::mc_servers,
            mcserver::mc_server_versions,
            mcserver::mc_server_create,
            mcserver::mc_server_delete,
            mcserver::mc_server_content,
            mcserver::mc_server_search,
            mcserver::mc_server_add,
            mcserver::mc_server_add_file,
            mcserver::mc_server_remove_content,
            mcserver::mc_server_open_folder,
            commands::discord_status,
            commands::list_games,
            commands::rescan,
            commands::hide_game,
            commands::library_meta,
            commands::set_favorite,
            commands::reset_art,
            commands::open_logs,
            commands::open_doc,
            commands::tune_get,
            commands::tune_set_profile,
            commands::tune_set_freeze_list,
            commands::ping_test,
            commands::hidden_games,
            commands::unhide_game,
            commands::launch_game,
            commands::game_status,
            commands::open_folder,
            commands::add_manual_game,
            commands::set_art_override,
            commands::get_profile,
            commands::get_settings,
            commands::set_settings,
            updater::update_status,
            updater::update_check,
            updater::update_apply,
            updater::update_later,
            minecraft::mc_profiles,
            minecraft::mc_versions,
            minecraft::mc_loader_versions,
            minecraft::mc_optional_mods,
            minecraft::mc_search_packs,
            minecraft::mc_create,
            minecraft::mc_retry,
            minecraft::mc_delete,
            minecraft::mc_update,
            minecraft::mc_search_mods,
            minecraft::mc_worlds,
            minecraft::mc_world_backup,
            minecraft::mc_world_restore,
            minecraft::mc_list_packs,
            minecraft::mc_cf_instances,
            minecraft::mc_add_pack,
            minecraft::mc_remove_pack,
            minecraft::mc_add_mod,
            minecraft::mc_toggle_mod,
            minecraft::mc_remove_mod,
            minecraft::mc_list_mods,
            minecraft::mc_undo,
            minecraft::mc_open_folder,
            minecraft::mc_launch,
            minecraft::mc_install_launcher,
            minecraft::mc_take_crash
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| match event {
            // The close we caused for a game, or any close with "keep in tray" on, keeps the app in the tray;
            // "Quit" (an explicit exit code) always quits.
            RunEvent::ExitRequested { code: None, api, .. } => {
                let to_tray = app.state::<commands::SharedState>().lock().is_ok_and(|s| s.store.close_to_tray);
                if commands::HIDDEN.swap(false, Ordering::SeqCst) || to_tray {
                    api.prevent_exit();
                }
            }
            // Quitting with an update waiting ("Later") installs it.
            RunEvent::Exit => {
                mcserver::stop_on_exit(app);
                clips::stop_on_exit(app);
                updater::apply_on_exit(app);
            }
            _ => {}
        });
}
