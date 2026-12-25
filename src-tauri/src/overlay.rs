use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, LogicalSize, PhysicalPosition, PhysicalSize, WebviewWindow};

pub const OVERLAY_LOGICAL_WIDTH: f64 = 448.0;
pub const OVERLAY_LOGICAL_HEIGHT: f64 = 320.0;

const ALLOWED_VERDICTS: &[&str] = &["ERROR", "REVIEW", "AVOID", "HIGH", "CAUTION", "LOW"];
const ALLOWED_DURATIONS: &[u32] = &[4, 8, 15];

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum OverlayCorner {
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySummary {
    pub request_id: String,
    pub profile_name: String,
    pub tier: Option<u32>,
    pub item_name: Option<String>,
    pub verdict: String,
    pub score: Option<u32>,
    pub top_reasons: Vec<String>,
    pub more_reasons_count: u32,
    pub coverage_label: String,
    pub is_demo: bool,
    pub is_unverified_pack: bool,
    pub duration_sec: u32,
}

impl OverlaySummary {
    pub fn validate(&self) -> Result<(), String> {
        if !ALLOWED_VERDICTS.contains(&self.verdict.as_str()) {
            return Err("INVALID_VERDICT".to_string());
        }
        if self.profile_name.chars().count() > 48 {
            return Err("PROFILE_NAME_TOO_LONG".to_string());
        }
        if let Some(ref name) = self.item_name {
            if name.chars().count() > 120 {
                return Err("ITEM_NAME_TOO_LONG".to_string());
            }
        }
        if self.top_reasons.len() > 2 {
            return Err("TOO_MANY_REASONS".to_string());
        }
        for reason in &self.top_reasons {
            if reason.chars().count() > 240 {
                return Err("REASON_TOO_LONG".to_string());
            }
        }
        if !ALLOWED_DURATIONS.contains(&self.duration_sec) {
            return Err("INVALID_DURATION".to_string());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorWorkArea {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlaySize {
    pub width: u32,
    pub height: u32,
}

pub fn compute_overlay_position(
    area: MonitorWorkArea,
    overlay: OverlaySize,
    corner: OverlayCorner,
    margin: i32,
) -> (i32, i32) {
    let area_w = area.width as i32;
    let area_h = area.height as i32;
    let ov_w = overlay.width as i32;
    let ov_h = overlay.height as i32;

    let min_x = area.x;
    let min_y = area.y;
    let max_x = area.x + (area_w - ov_w).max(0);
    let max_y = area.y + (area_h - ov_h).max(0);

    let (raw_x, raw_y) = match corner {
        OverlayCorner::TopLeft => (area.x + margin, area.y + margin),
        OverlayCorner::TopRight => (area.x + area_w - ov_w - margin, area.y + margin),
        OverlayCorner::BottomLeft => (area.x + margin, area.y + area_h - ov_h - margin),
        OverlayCorner::BottomRight => (
            area.x + area_w - ov_w - margin,
            area.y + area_h - ov_h - margin,
        ),
    };

    (raw_x.clamp(min_x, max_x), raw_y.clamp(min_y, max_y))
}

#[derive(Default)]
pub struct OverlayTimerState {
    pub generation: Arc<AtomicU64>,
}

pub fn configure_passive_overlay(window: &WebviewWindow) {
    let _ = window.set_ignore_cursor_events(true);
    let _ = window.set_always_on_top(true);
    let _ = window.set_focusable(false);

    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        };

        if let Ok(hwnd) = window.hwnd() {
            let win = hwnd.0 as HWND;
            unsafe {
                let current = GetWindowLongPtrW(win, GWL_EXSTYLE);
                let flags =
                    (WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW)
                        as isize;
                SetWindowLongPtrW(win, GWL_EXSTYLE, current | flags);
                SetWindowPos(
                    win,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
}

pub fn show_passive_overlay(
    window: &WebviewWindow,
    anchor_window: Option<&WebviewWindow>,
    corner: OverlayCorner,
    summary: OverlaySummary,
    timer_state: &OverlayTimerState,
) -> Result<(), String> {
    summary.validate()?;
    configure_passive_overlay(window);

    let monitor = anchor_window
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten());

    if let Some(mon) = monitor {
        let work_area = mon.work_area();
        let scale = mon.scale_factor();
        let ov_width = (OVERLAY_LOGICAL_WIDTH * scale).round() as u32;
        let ov_height = (OVERLAY_LOGICAL_HEIGHT * scale).round() as u32;
        let margin = (24.0 * scale).round() as i32;
        let (x, y) = compute_overlay_position(
            MonitorWorkArea {
                x: work_area.position.x,
                y: work_area.position.y,
                width: work_area.size.width,
                height: work_area.size.height,
            },
            OverlaySize {
                width: ov_width,
                height: ov_height,
            },
            corner,
            margin,
        );
        let _ = window.set_position(PhysicalPosition::new(x, y));
        let _ = window.set_size(PhysicalSize::new(ov_width, ov_height));
    } else {
        let _ = window.set_size(LogicalSize::new(OVERLAY_LOGICAL_WIDTH, OVERLAY_LOGICAL_HEIGHT));
    }

    let duration_sec = summary.duration_sec;
    let _ = window.emit("overlay-corner", corner);
    window
        .emit("overlay-summary", summary)
        .map_err(|err| err.to_string())?;

    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
        if let Ok(hwnd) = window.hwnd() {
            unsafe {
                ShowWindow(hwnd.0 as HWND, SW_SHOWNOACTIVATE);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window.show();
    }

    let generation = timer_state.generation.fetch_add(1, Ordering::SeqCst) + 1;
    let gen_ref = Arc::clone(&timer_state.generation);
    let win_clone = window.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(u64::from(duration_sec)));
        if gen_ref.load(Ordering::SeqCst) == generation {
            let _ = win_clone.emit("overlay-clear", ());
            let _ = win_clone.hide();
        }
    });

    Ok(())
}

pub fn hide_passive_overlay(window: &WebviewWindow, timer_state: &OverlayTimerState) {
    timer_state.generation.fetch_add(1, Ordering::SeqCst);
    let _ = window.emit("overlay-clear", ());
    let _ = window.hide();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_corner_positions_across_1080p_1440p_and_dpi_scales_qa18_n02() {
        for (w, h, scale) in [
            (1920u32, 1080u32, 1.0f64),
            (1920u32, 1080u32, 1.25f64),
            (2560u32, 1440u32, 1.5f64),
        ] {
            let area = MonitorWorkArea {
                x: 0,
                y: 0,
                width: w,
                height: h,
            };
            let ov = OverlaySize {
                width: (OVERLAY_LOGICAL_WIDTH * scale).round() as u32,
                height: (OVERLAY_LOGICAL_HEIGHT * scale).round() as u32,
            };
            let margin = (24.0 * scale).round() as i32;

            let (tr_x, tr_y) = compute_overlay_position(area, ov, OverlayCorner::TopRight, margin);
            assert!(tr_x >= 0 && tr_x + ov.width as i32 <= w as i32);
            assert_eq!(tr_y, margin);

            let (bl_x, bl_y) = compute_overlay_position(area, ov, OverlayCorner::BottomLeft, margin);
            assert_eq!(bl_x, margin);
            assert!(bl_y >= 0 && bl_y + ov.height as i32 <= h as i32);
        }
    }

    #[test]
    fn keeps_overlay_inside_offset_work_area_and_above_taskbar() {
        let area = MonitorWorkArea {
            x: 1920,
            y: 40,
            width: 1920,
            height: 1000,
        };
        let ov = OverlaySize {
            width: OVERLAY_LOGICAL_WIDTH as u32,
            height: OVERLAY_LOGICAL_HEIGHT as u32,
        };
        let margin = 24;

        for corner in [
            OverlayCorner::TopLeft,
            OverlayCorner::TopRight,
            OverlayCorner::BottomLeft,
            OverlayCorner::BottomRight,
        ] {
            let (x, y) = compute_overlay_position(area, ov, corner, margin);
            assert!(x >= area.x);
            assert!(x + ov.width as i32 <= area.x + area.width as i32);
            assert!(y >= area.y);
            assert!(y + ov.height as i32 <= area.y + area.height as i32);
        }

        let (br_x, br_y) = compute_overlay_position(area, ov, OverlayCorner::BottomRight, margin);
        assert_eq!(br_x, 1920 + 1920 - OVERLAY_LOGICAL_WIDTH as i32 - margin);
        assert_eq!(br_y, 40 + 1000 - OVERLAY_LOGICAL_HEIGHT as i32 - margin);

        let clamped = compute_overlay_position(
            MonitorWorkArea {
                x: -1280,
                y: 48,
                width: 320,
                height: 200,
            },
            ov,
            OverlayCorner::BottomRight,
            margin,
        );
        assert_eq!(clamped, (-1280, 48));
    }

    #[test]
    fn clamps_position_when_overlay_exceeds_small_monitor() {
        let pos = compute_overlay_position(
            MonitorWorkArea {
                x: 0,
                y: 0,
                width: 300,
                height: 200,
            },
            OverlaySize {
                width: OVERLAY_LOGICAL_WIDTH as u32,
                height: OVERLAY_LOGICAL_HEIGHT as u32,
            },
            OverlayCorner::BottomRight,
            24,
        );
        assert_eq!(pos, (0, 0));
    }

    #[test]
    fn validates_overlay_summary_whitelist_constraints() {
        let ok = OverlaySummary {
            request_id: "r1".to_string(),
            profile_name: "Duelist".to_string(),
            tier: Some(15),
            item_name: Some("Blood Conduit".to_string()),
            verdict: "HIGH".to_string(),
            score: Some(60),
            top_reasons: vec!["W2 (+30)".to_string(), "W3 (+20)".to_string()],
            more_reasons_count: 1,
            coverage_label: "2 of 2 recognized".to_string(),
            is_demo: true,
            is_unverified_pack: true,
            duration_sec: 8,
        };
        assert!(ok.validate().is_ok());

        let mut bad = ok.clone();
        bad.top_reasons.push("extra".to_string());
        assert!(bad.validate().is_err());
    }
}
