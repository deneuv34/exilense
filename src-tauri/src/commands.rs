use crate::db::{AppSettings, BackupEntry, DatabaseManager, DbStatus, Profile, SaveProfilePayload, SettingsPatch};
use crate::hotkey::{ArboardClipboardReader, HotkeyController, HotkeyStatus};
use crate::overlay::{
    close_passive_overlay, ensure_overlay_window, hide_passive_overlay, show_passive_overlay,
    OverlayCorner, OverlaySummary, OverlayTimerState,
};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

pub struct AppState {
    pub db: Mutex<DatabaseManager>,
    pub hotkey: Mutex<HotkeyController<ArboardClipboardReader>>,
    pub overlay_timer: OverlayTimerState,
}

fn require_main_window(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("UNAUTHORIZED_WINDOW".to_string());
    }
    Ok(())
}

#[tauri::command]
pub fn list_profiles(window: WebviewWindow, state: State<'_, AppState>) -> Result<Vec<Profile>, String> {
    require_main_window(&window)?;
    let db = state.db.lock().map_err(|_| "DB_LOCK_ERROR".to_string())?;
    db.list_profiles().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn save_profile(
    window: WebviewWindow,
    state: State<'_, AppState>,
    payload: SaveProfilePayload,
) -> Result<Profile, String> {
    require_main_window(&window)?;
    let mut db = state.db.lock().map_err(|_| "DB_LOCK_ERROR".to_string())?;
    db.save_profile(payload).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn delete_profile(window: WebviewWindow, state: State<'_, AppState>, id: String) -> Result<(), String> {
    require_main_window(&window)?;
    let mut db = state.db.lock().map_err(|_| "DB_LOCK_ERROR".to_string())?;
    db.delete_profile(&id).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn set_active_profile(
    window: WebviewWindow,
    state: State<'_, AppState>,
    id: Option<String>,
) -> Result<AppSettings, String> {
    require_main_window(&window)?;
    let mut db = state.db.lock().map_err(|_| "DB_LOCK_ERROR".to_string())?;
    db.set_active_profile(id).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn get_settings(window: WebviewWindow, state: State<'_, AppState>) -> Result<AppSettings, String> {
    require_main_window(&window)?;
    let db = state.db.lock().map_err(|_| "DB_LOCK_ERROR".to_string())?;
    db.get_settings().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    patch: SettingsPatch,
) -> Result<AppSettings, String> {
    require_main_window(&window)?;
    let updated = {
        let mut db = state.db.lock().map_err(|_| "DB_LOCK_ERROR".to_string())?;
        db.update_settings(patch).map_err(|err| err.to_string())?
    };
    if updated.display_mode == "window" {
        close_passive_overlay(&app, &state.overlay_timer);
    }
    Ok(updated)
}

#[tauri::command]
pub fn get_db_status(window: WebviewWindow, state: State<'_, AppState>) -> Result<DbStatus, String> {
    require_main_window(&window)?;
    let db = state.db.lock().map_err(|_| "DB_LOCK_ERROR".to_string())?;
    Ok(db.status())
}

#[tauri::command]
pub fn list_backups(window: WebviewWindow, state: State<'_, AppState>) -> Result<Vec<BackupEntry>, String> {
    require_main_window(&window)?;
    let db = state.db.lock().map_err(|_| "DB_LOCK_ERROR".to_string())?;
    db.list_backups().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn restore_backup(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    filename: String,
) -> Result<DbStatus, String> {
    require_main_window(&window)?;
    let status = {
        let mut db = state.db.lock().map_err(|_| "DB_LOCK_ERROR".to_string())?;
        db.restore_backup(&filename).map_err(|err| err.to_string())?
    };
    let _ = app.global_shortcut().unregister_all();
    if let Ok(mut hk) = state.hotkey.lock() {
        hk.disable_session();
    }
    Ok(status)
}

#[tauri::command]
pub fn factory_reset(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<(), String> {
    require_main_window(&window)?;
    let _ = app.global_shortcut().unregister_all();
    if let Ok(mut hk) = state.hotkey.lock() {
        hk.disable_session();
    }
    let mut db = state.db.lock().map_err(|_| "DB_LOCK_ERROR".to_string())?;
    db.factory_reset().map_err(|err| err.to_string())
}

#[tauri::command]
pub fn get_hotkey_status(window: WebviewWindow, state: State<'_, AppState>) -> Result<HotkeyStatus, String> {
    require_main_window(&window)?;
    let hk = state.hotkey.lock().map_err(|_| "HOTKEY_LOCK_ERROR".to_string())?;
    Ok(hk.status())
}

#[tauri::command]
pub fn enable_hotkey_session(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    shortcut: String,
    consent_version: String,
) -> Result<HotkeyStatus, String> {
    require_main_window(&window)?;
    let _ = app.global_shortcut().unregister_all();
    let reg_result = app.global_shortcut().register(shortcut.as_str());
    let mut hk = state.hotkey.lock().map_err(|_| "HOTKEY_LOCK_ERROR".to_string())?;
    match reg_result {
        Ok(()) => Ok(hk.enable_session(shortcut, consent_version)),
        Err(_) => Ok(hk.mark_conflict(shortcut)),
    }
}

#[tauri::command]
pub fn disable_hotkey_session(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<HotkeyStatus, String> {
    require_main_window(&window)?;
    let _ = app.global_shortcut().unregister_all();
    let mut hk = state.hotkey.lock().map_err(|_| "HOTKEY_LOCK_ERROR".to_string())?;
    Ok(hk.disable_session())
}

#[tauri::command]
pub fn update_hotkey_shortcut(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    shortcut: String,
) -> Result<HotkeyStatus, String> {
    require_main_window(&window)?;
    let _ = app.global_shortcut().unregister_all();
    let mut hk = state.hotkey.lock().map_err(|_| "HOTKEY_LOCK_ERROR".to_string())?;
    hk.disable_session();
    Ok(hk.set_shortcut(shortcut))
}

#[tauri::command]
pub fn complete_hotkey_request(
    window: WebviewWindow,
    state: State<'_, AppState>,
    request_id: String,
) -> Result<(), String> {
    require_main_window(&window)?;
    let mut hk = state.hotkey.lock().map_err(|_| "HOTKEY_LOCK_ERROR".to_string())?;
    hk.complete_request(&request_id);
    Ok(())
}

#[tauri::command]
pub async fn show_overlay_summary(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
    summary: OverlaySummary,
    corner: OverlayCorner,
) -> Result<(), String> {
    require_main_window(&window)?;
    summary.validate()?;
    let overlay = ensure_overlay_window(&app, &summary, corner, &state.overlay_timer)?;
    show_passive_overlay(&overlay, Some(&window), corner, summary, &state.overlay_timer)
}

#[tauri::command]
pub fn hide_overlay(
    app: AppHandle,
    window: WebviewWindow,
    state: State<'_, AppState>,
) -> Result<(), String> {
    require_main_window(&window)?;
    if let Some(overlay) = app.get_webview_window("overlay") {
        hide_passive_overlay(&overlay, &state.overlay_timer);
    }
    Ok(())
}
