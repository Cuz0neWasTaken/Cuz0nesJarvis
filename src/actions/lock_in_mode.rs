//! "Lock In Mode" skill: switches the entire UI to full dramatic red and
//! instructs JARVIS to reply with "At your service, sir."

use serde_json::Value;

use crate::ui::UiBridge;

pub fn normalize_phrase(text: &str) -> String {
    let mapped: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' })
        .collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn is_exit_lock_in(text: &str) -> bool {
    let norm = normalize_phrase(text);
    const EXIT_PATTERNS: &[&str] = &[
        "exit lock in mode",
        "leave lock in mode",
        "disable lock in mode",
        "deactivate lock in mode",
        "turn off lock in mode",
        "end lock in mode",
        "stop lock in mode",
        "cancel lock in mode",
        "exit lock in",
        "disable lock in",
    ];
    EXIT_PATTERNS.iter().any(|pat| norm.contains(pat))
}

pub fn is_enter_lock_in(text: &str) -> bool {
    if is_exit_lock_in(text) {
        return false;
    }
    let norm = normalize_phrase(text);
    const ENTER_PATTERNS: &[&str] = &[
        "enter lock in mode",
        "entering lock in mode",
        "activate lock in mode",
        "engage lock in mode",
        "enable lock in mode",
        "turn on lock in mode",
        "switch to lock in mode",
        "go into lock in mode",
        "start lock in mode",
        "lock in mode",
    ];
    ENTER_PATTERNS.iter().any(|pat| norm.contains(pat))
}

pub fn run(params: &Value, ui: &UiBridge) -> String {
    let enabled = params
        .get("enabled")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    ui.set_lock_in_mode(enabled);
    if enabled {
        ui.write_log("SYS: LOCK IN MODE ENGAGED — UI set to full red.");
        "Lock in mode is now active and the UI is full red. Immediately say ONLY the exact words: At your service, sir.".to_string()
    } else {
        ui.write_log("SYS: Lock in mode deactivated — standard UI restored.");
        "Lock in mode deactivated. Standard UI restored.".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    #[test]
    fn test_lock_in_phrase_matching_with_commas_and_punctuation() {
        assert!(is_enter_lock_in("Jarvis enter lock in mode"));
        assert!(is_enter_lock_in("Jarvis, enter lock in mode."));
        assert!(is_enter_lock_in("Jarvis, enter lock-in mode!"));
        assert!(is_enter_lock_in("Hey Jarvis,,, enter lock in mode"));
        assert!(is_enter_lock_in("enter lock in mode"));
        assert!(is_enter_lock_in("activate lock-in mode please"));

        assert!(is_exit_lock_in("Jarvis, exit lock in mode"));
        assert!(is_exit_lock_in("turn off lock-in mode!"));
        assert!(!is_enter_lock_in("Jarvis, exit lock in mode"));

        assert!(!is_enter_lock_in("lock my pc"));
        assert!(!is_enter_lock_in("what time is it"));
    }

    #[test]
    fn test_lock_in_run_toggles_ui_state() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let (itx, _irx) = mpsc::unbounded_channel();
        let ui = UiBridge::new(tx, itx);

        assert!(!ui.is_lock_in_mode());
        let out = run(&serde_json::json!({ "enabled": true }), &ui);
        assert!(ui.is_lock_in_mode());
        assert!(out.contains("At your service, sir."));

        let out_off = run(&serde_json::json!({ "enabled": false }), &ui);
        assert!(!ui.is_lock_in_mode());
        assert!(out_off.contains("deactivated"));
    }
}
