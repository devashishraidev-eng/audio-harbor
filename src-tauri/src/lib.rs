mod commands;
mod error;
mod license;
mod logging;
mod models;
mod redact;
mod repository;
mod secure_fs;
mod services;
mod state;
mod usage;

use state::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    secure_fs::set_restrictive_umask();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let state = AppState::new(app.handle())?;
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_engine_status,
            commands::get_settings,
            commands::set_settings,
            commands::get_free_usage,
            commands::choose_download_dir,
            commands::get_license_status,
            commands::activate_license,
            commands::validate_license,
            commands::deactivate_license,
            commands::open_checkout_url,
            commands::open_source_url,
            commands::probe_url,
            commands::probe_playlist,
            commands::start_download,
            commands::cancel_download,
            commands::list_tasks,
            commands::list_history,
            commands::clear_history,
            commands::reveal_path,
            commands::open_download_dir,
            commands::update_ytdlp,
            commands::open_engine_page,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        if matches!(event, tauri::RunEvent::Exit) {
            if let Some(state) = app_handle.try_state::<AppState>() {
                services::download::shutdown_all(&state.inner);
            }
        }
    });
}
