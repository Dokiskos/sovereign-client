mod commands;
pub mod installer;


pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::setup_info,
            commands::pick_dir,
            commands::run_install,
            commands::run_update,
            commands::launch_installed,
            commands::run_uninstall,
            commands::close
        ])
        .run(tauri::generate_context!())
        .expect("Sovereign Client Setup failed to start");
}
