mod app_lock;
mod commands;
mod errors;
mod release_feed;
mod updater;

use tauri::Manager;
use tauri_plugin_store::StoreExt;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(commands::SecurityState::default())
        .manage(app_lock::LockState::default())
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_store::Builder::default().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .on_page_load(|webview, payload| {
            if let Some(state) = webview.try_state::<commands::SecurityState>() {
                state.record_page_load(webview.label(), payload.url().path());
            }
        })
        .setup(|app| {
            #[cfg(mobile)]
            app.handle().plugin(tauri_plugin_biometric::init())?;
            app.state::<app_lock::LockState>()
                .lock_if_enabled(app_lock::is_enabled(app.handle()));

            let store = app.store("config.json").ok();
            let saved_server_url = store
                .as_ref()
                .and_then(|s| s.get("server_url"))
                .and_then(|value| value.as_str().map(str::to_owned));

            if let Some(ref server_url) = saved_server_url {
                let _ = commands::grant_server_http_scope(app.handle(), server_url);
            }

            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                let auto_connect = store
                    .as_ref()
                    .and_then(|s| s.get("auto_connect"))
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false);
                let target = if saved_server_url.is_some() && auto_connect {
                    "main"
                } else {
                    "config"
                };
                if let Some(window) = app.get_webview_window(target) {
                    window.show()?;
                }
            }

            #[cfg(any(target_os = "android", target_os = "ios"))]
            {
                let auto_connect = store
                    .as_ref()
                    .and_then(|s| s.get("auto_connect"))
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false);
                if let Some(state) = app.try_state::<commands::SecurityState>() {
                    let initial_path = if saved_server_url.is_some() && auto_connect {
                        "/app.html"
                    } else {
                        commands::CONFIG_VIEW_PATH
                    };
                    state.record_page_load("main", initial_path);
                }
            }

            #[cfg(desktop)]
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;
            updater::spawn_startup_check(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_connection_settings,
            commands::proxy_api_request,
            commands::connect_server,
            commands::save_server_url,
            commands::clear_server_url,
            commands::activate_app_window,
            commands::open_config_window,
            commands::set_auto_connect,
            updater::check_for_update,
            updater::install_update,
            app_lock::get_app_lock_status,
            app_lock::unlock_app,
            app_lock::lock_app,
            app_lock::set_app_lock
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|error| eprintln!("error while running tauri application: {error}"));
}
