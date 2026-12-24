use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

pub const MAX_CLIPBOARD_BYTES: usize = 16 * 1024;
const BUSY_STALE_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutEdge {
    Pressed,
    Released,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardReadError {
    Unavailable,
}

pub trait ClipboardReader: Send {
    fn read_text(&self) -> Result<String, ClipboardReadError>;
}

#[derive(Default)]
pub struct ArboardClipboardReader;

impl ClipboardReader for ArboardClipboardReader {
    fn read_text(&self) -> Result<String, ClipboardReadError> {
        let mut clipboard =
            arboard::Clipboard::new().map_err(|_| ClipboardReadError::Unavailable)?;
        clipboard
            .get_text()
            .map_err(|_| ClipboardReadError::Unavailable)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub enabled: bool,
    pub consent_version: Option<String>,
    pub shortcut: String,
    pub is_busy: bool,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyAction {
    Ignored,
    IgnoredRepeat,
    IgnoredDisabled,
    RejectedBusy {
        request_id: String,
        code: String,
        message: String,
    },
    ReadFailed {
        request_id: String,
        code: String,
        message: String,
    },
    Oversize {
        request_id: String,
        code: String,
        message: String,
    },
    Payload {
        request_id: String,
        text: String,
    },
}

pub struct HotkeyController<R: ClipboardReader> {
    reader: R,
    enabled: bool,
    consent_version: Option<String>,
    shortcut: String,
    is_key_down: bool,
    busy_since: Option<Instant>,
    active_request_id: Option<String>,
    next_seq: u64,
    last_error: Option<String>,
}

impl<R: ClipboardReader> HotkeyController<R> {
    pub fn new(reader: R, initial_shortcut: String) -> Self {
        Self {
            reader,
            // G01: Hotkey is ALWAYS off on startup and never persisted as enabled.
            enabled: false,
            consent_version: None,
            shortcut: initial_shortcut,
            is_key_down: false,
            busy_since: None,
            active_request_id: None,
            next_seq: 0,
            last_error: None,
        }
    }

    pub fn status(&self) -> HotkeyStatus {
        HotkeyStatus {
            enabled: self.enabled,
            consent_version: self.consent_version.clone(),
            shortcut: self.shortcut.clone(),
            is_busy: self.busy_since.is_some(),
            last_error: self.last_error.clone(),
        }
    }

    pub fn enable_session(&mut self, shortcut: String, consent_version: String) -> HotkeyStatus {
        self.shortcut = shortcut;
        self.consent_version = Some(consent_version);
        self.enabled = true;
        self.last_error = None;
        self.status()
    }

    pub fn mark_conflict(&mut self, shortcut: String) -> HotkeyStatus {
        self.shortcut = shortcut;
        self.enabled = false;
        self.consent_version = None;
        self.is_key_down = false;
        self.busy_since = None;
        self.active_request_id = None;
        self.last_error = Some(
            "Shortcut conflicted with another app or OS binding. Hotkey disabled; Paste mode remains available."
                .to_string(),
        );
        self.status()
    }

    pub fn disable_session(&mut self) -> HotkeyStatus {
        self.enabled = false;
        self.consent_version = None;
        self.is_key_down = false;
        self.busy_since = None;
        self.active_request_id = None;
        self.last_error = None;
        self.status()
    }

    pub fn set_shortcut(&mut self, shortcut: String) -> HotkeyStatus {
        self.shortcut = shortcut;
        self.last_error = None;
        self.status()
    }

    pub fn complete_request(&mut self, request_id: &str) {
        if self.active_request_id.as_deref() == Some(request_id) {
            self.active_request_id = None;
            self.busy_since = None;
        }
    }

    pub fn handle_shortcut_event(&mut self, edge: ShortcutEdge) -> HotkeyAction {
        self.handle_shortcut_event_at(edge, Instant::now())
    }

    pub fn handle_shortcut_event_at(&mut self, edge: ShortcutEdge, now: Instant) -> HotkeyAction {
        if edge == ShortcutEdge::Released {
            self.is_key_down = false;
            return HotkeyAction::Ignored;
        }

        // G02: Ignore OS key-repeat events while the physical key stays held.
        if self.is_key_down {
            return HotkeyAction::IgnoredRepeat;
        }
        self.is_key_down = true;

        if !self.enabled || self.consent_version.is_none() {
            return HotkeyAction::IgnoredDisabled;
        }

        if let Some(started) = self.busy_since {
            if now.duration_since(started) >= BUSY_STALE_TIMEOUT {
                self.busy_since = None;
                self.active_request_id = None;
            } else {
                self.next_seq += 1;
                return HotkeyAction::RejectedBusy {
                    request_id: format!("hk-{}", self.next_seq),
                    code: "BUSY".to_string(),
                    message: "Another analysis is currently running. Wait and try again manually."
                        .to_string(),
                };
            }
        }

        self.next_seq += 1;
        let request_id = format!("hk-{}", self.next_seq);
        self.busy_since = Some(now);
        self.active_request_id = Some(request_id.clone());

        // G02: Exactly ONE clipboard read attempt, zero retries, zero clipboard content in errors.
        match self.reader.read_text() {
            Err(_) => {
                self.busy_since = None;
                self.active_request_id = None;
                let message =
                    "Clipboard could not be read. Copy the item again or use Paste mode."
                        .to_string();
                self.last_error = Some(message.clone());
                HotkeyAction::ReadFailed {
                    request_id,
                    code: "CLIPBOARD_READ_FAILED".to_string(),
                    message,
                }
            }
            Ok(text) => {
                if text.len() > MAX_CLIPBOARD_BYTES {
                    drop(text);
                    self.busy_since = None;
                    self.active_request_id = None;
                    return HotkeyAction::Oversize {
                        request_id,
                        code: "OVERSIZE".to_string(),
                        message: "Clipboard text exceeded the 16,384-byte UTF-8 limit.".to_string(),
                    };
                }
                self.last_error = None;
                HotkeyAction::Payload { request_id, text }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct MockClipboardReader {
        reads: Arc<AtomicUsize>,
        result: Result<String, ClipboardReadError>,
    }

    impl ClipboardReader for MockClipboardReader {
        fn read_text(&self) -> Result<String, ClipboardReadError> {
            self.reads.fetch_add(1, Ordering::SeqCst);
            self.result.clone()
        }
    }

    #[test]
    fn disabled_hotkey_performs_zero_reads_qa01() {
        let reads = Arc::new(AtomicUsize::new(0));
        let reader = MockClipboardReader {
            reads: Arc::clone(&reads),
            result: Ok("secret".to_string()),
        };
        let mut ctrl = HotkeyController::new(reader, "Alt+D".to_string());
        assert!(!ctrl.status().enabled);
        assert_eq!(
            ctrl.handle_shortcut_event(ShortcutEdge::Pressed),
            HotkeyAction::IgnoredDisabled
        );
        assert_eq!(reads.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn press_hold_repeat_release_press_reads_at_most_once_per_press_qa02() {
        let reads = Arc::new(AtomicUsize::new(0));
        let reader = MockClipboardReader {
            reads: Arc::clone(&reads),
            result: Ok("Item Class: Waystones".to_string()),
        };
        let mut ctrl = HotkeyController::new(reader, "Alt+D".to_string());
        ctrl.enable_session("Alt+D".to_string(), "v1".to_string());

        let first = ctrl.handle_shortcut_event(ShortcutEdge::Pressed);
        let req_id = match first {
            HotkeyAction::Payload { request_id, .. } => request_id,
            other => panic!("expected Payload, got {other:?}"),
        };
        for _ in 0..10 {
            assert_eq!(
                ctrl.handle_shortcut_event(ShortcutEdge::Pressed),
                HotkeyAction::IgnoredRepeat
            );
        }
        assert_eq!(ctrl.handle_shortcut_event(ShortcutEdge::Released), HotkeyAction::Ignored);
        ctrl.complete_request(&req_id);

        let second = ctrl.handle_shortcut_event(ShortcutEdge::Pressed);
        assert!(matches!(second, HotkeyAction::Payload { .. }));
        assert_eq!(reads.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn locked_clipboard_fails_once_without_retry_or_leak_qa03() {
        let reads = Arc::new(AtomicUsize::new(0));
        let reader = MockClipboardReader {
            reads: Arc::clone(&reads),
            result: Err(ClipboardReadError::Unavailable),
        };
        let mut ctrl = HotkeyController::new(reader, "Alt+D".to_string());
        ctrl.enable_session("Alt+D".to_string(), "v1".to_string());

        let action = ctrl.handle_shortcut_event(ShortcutEdge::Pressed);
        assert!(matches!(action, HotkeyAction::ReadFailed { .. }));
        assert_eq!(reads.load(Ordering::SeqCst), 1);

        ctrl.handle_shortcut_event(ShortcutEdge::Released);
        ctrl.disable_session();
        assert_eq!(
            ctrl.handle_shortcut_event(ShortcutEdge::Pressed),
            HotkeyAction::IgnoredDisabled
        );
        assert_eq!(reads.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn busy_lock_rejects_without_queue_and_conflict_disables_qa05() {
        let reads = Arc::new(AtomicUsize::new(0));
        let reader = MockClipboardReader {
            reads: Arc::clone(&reads),
            result: Ok("Item Class: Waystones".to_string()),
        };
        let mut ctrl = HotkeyController::new(reader, "Alt+D".to_string());
        ctrl.enable_session("Alt+D".to_string(), "v1".to_string());

        let t0 = Instant::now();
        assert!(matches!(
            ctrl.handle_shortcut_event_at(ShortcutEdge::Pressed, t0),
            HotkeyAction::Payload { .. }
        ));
        ctrl.handle_shortcut_event_at(ShortcutEdge::Released, t0);

        let busy = ctrl.handle_shortcut_event_at(ShortcutEdge::Pressed, t0 + Duration::from_millis(500));
        assert!(matches!(busy, HotkeyAction::RejectedBusy { .. }));
        assert_eq!(reads.load(Ordering::SeqCst), 1);

        let status = ctrl.mark_conflict("Alt+D".to_string());
        assert!(!status.enabled);
        assert!(status.last_error.is_some());
    }

    #[test]
    fn oversize_clipboard_payload_is_dropped_without_emitting_text() {
        let reads = Arc::new(AtomicUsize::new(0));
        let reader = MockClipboardReader {
            reads: Arc::clone(&reads),
            result: Ok("x".repeat(MAX_CLIPBOARD_BYTES + 1)),
        };
        let mut ctrl = HotkeyController::new(reader, "Alt+D".to_string());
        ctrl.enable_session("Alt+D".to_string(), "v1".to_string());

        assert!(matches!(
            ctrl.handle_shortcut_event(ShortcutEdge::Pressed),
            HotkeyAction::Oversize { .. }
        ));
        assert_eq!(reads.load(Ordering::SeqCst), 1);
    }
}
