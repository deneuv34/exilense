pub mod commands;
pub mod db;
pub mod gamedata;
pub mod hotkey;
pub mod overlay;

use commands::AppState;
use db::DatabaseManager;
use gamedata::GameDataManager;
use hotkey::{ArboardClipboardReader, HotkeyAction, HotkeyController, ShortcutEdge};
use overlay::{set_webview_low_memory_target, OverlayTimerState};
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::ShortcutState;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HotkeyPayloadEvent {
    request_id: String,
    text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HotkeyErrorEvent {
    request_id: String,
    code: String,
    message: String,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let shortcut_plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _shortcut, event| {
            let edge = match event.state() {
                ShortcutState::Pressed => ShortcutEdge::Pressed,
                ShortcutState::Released => ShortcutEdge::Released,
            };

            let action = {
                let state = app.state::<AppState>();
                let result = match state.hotkey.lock() {
                    Ok(mut hk) => hk.handle_shortcut_event(edge),
                    Err(_) => return,
                };
                result
            };

            if let Some(main_win) = app.get_webview_window("main") {
                match action {
                    HotkeyAction::Payload { request_id, text } => {
                        let _ = main_win.emit("hotkey-payload", HotkeyPayloadEvent { request_id, text });
                    }
                    HotkeyAction::ReadFailed {
                        request_id,
                        code,
                        message,
                    } => {
                        let _ = main_win.emit(
                            "hotkey-read-failed",
                            HotkeyErrorEvent {
                                request_id,
                                code,
                                message,
                            },
                        );
                    }
                    HotkeyAction::Oversize {
                        request_id,
                        code,
                        message,
                    } => {
                        let _ = main_win.emit(
                            "hotkey-oversize",
                            HotkeyErrorEvent {
                                request_id,
                                code,
                                message,
                            },
                        );
                    }
                    HotkeyAction::RejectedBusy {
                        request_id,
                        code,
                        message,
                    } => {
                        let _ = main_win.emit(
                            "hotkey-rejected-busy",
                            HotkeyErrorEvent {
                                request_id,
                                code,
                                message,
                            },
                        );
                    }
                    HotkeyAction::Ignored
                    | HotkeyAction::IgnoredRepeat
                    | HotkeyAction::IgnoredDisabled => {}
                }
            }
        })
        .build();

    tauri::Builder::default()
        .plugin(shortcut_plugin)
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("exilense"));
            let app_local_data_dir = app.path().app_local_data_dir().ok();
            let resource_dir = app.path().resource_dir().ok();
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf));
            let cwd = std::env::current_dir().ok();
            let gamedata_candidates = GameDataManager::resolve_candidates(
                Some(app_data_dir.as_path()),
                app_local_data_dir.as_deref(),
                resource_dir.as_deref(),
                exe_dir.as_deref(),
                cwd.as_deref(),
            );
            let gamedata = GameDataManager::open(gamedata_candidates);
            let db = DatabaseManager::open_at(&app_data_dir);
            let initial_shortcut = db
                .get_settings()
                .map(|s| s.shortcut)
                .unwrap_or_else(|_| "Alt+D".to_string());

            app.manage(AppState {
                db: Mutex::new(db),
                gamedata: Mutex::new(gamedata),
                hotkey: Mutex::new(HotkeyController::new(ArboardClipboardReader, initial_shortcut)),
                overlay_timer: OverlayTimerState::default(),
            });

            if let Some(main_win) = app.get_webview_window("main") {
                set_webview_low_memory_target(&main_win);
                let main_clone = main_win.clone();
                main_win.on_window_event(move |event| match event {
                    tauri::WindowEvent::Resized(_) => {
                        if main_clone.is_minimized().unwrap_or(false) {
                            set_webview_low_memory_target(&main_clone);
                        }
                    }
                    tauri::WindowEvent::CloseRequested { .. } => {
                        if let Some(overlay) =
                            main_clone.app_handle().get_webview_window("overlay")
                        {
                            let _ = overlay.close();
                        }
                    }
                    _ => {}
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_profiles,
            commands::save_profile,
            commands::delete_profile,
            commands::set_active_profile,
            commands::get_settings,
            commands::update_settings,
            commands::get_db_status,
            commands::list_backups,
            commands::restore_backup,
            commands::factory_reset,
            commands::get_hotkey_status,
            commands::enable_hotkey_session,
            commands::disable_hotkey_session,
            commands::update_hotkey_shortcut,
            commands::complete_hotkey_request,
            commands::show_overlay_summary,
            commands::hide_overlay,
            commands::get_gamedata_status,
            commands::reload_gamedata,
            commands::list_gamedata_waystone_mods,
            commands::search_gamedata_catalog,
            commands::list_gamedata_snapshots,
            commands::list_gamedata_history,
            commands::list_patch_changelogs,
            commands::get_patch_changelog,
        ])
        .run(tauri::generate_context!())
        .expect("error while running ExiLense");
}
