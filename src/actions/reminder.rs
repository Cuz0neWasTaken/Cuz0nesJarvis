//! 1:1 port of `actions/reminder.py` using Windows Task Scheduler XML +
//! self-invoking `Jarvis.exe --run-reminder <msg>` notification & 3-tone Beep.

use std::fs;
use std::process::Command;

use chrono::{Local, NaiveDateTime, TimeZone};
use serde_json::Value;

use crate::actions::win_input;
use crate::core::paths::{configure_hidden, reminders_dir};
use crate::ui::UiBridge;

fn sanitize_msg(raw: &str) -> String {
    raw.replace(['\\', '"', '\'', '\r'], "")
        .replace('\n', " ")
        .trim()
        .chars()
        .take(200)
        .collect()
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn ps_single_quote(s: &str) -> String {
    s.replace('\'', "''")
}

/// Triggered when `Jarvis.exe --run-reminder <message>` fires from Task Scheduler.
pub fn fire_reminder_notification(message: &str) {
    let safe = sanitize_msg(message);
    let ps = format!(
        r#"[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null;
$xml = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02);
$texts = $xml.GetElementsByTagName('text');
$texts[0].AppendChild($xml.CreateTextNode('J.A.R.V.I.S Reminder')) > $null;
$texts[1].AppendChild($xml.CreateTextNode('{}')) > $null;
$toast = [Windows.UI.Notifications.ToastNotification]::new($xml);
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('J.A.R.V.I.S').Show($toast)"#,
        ps_single_quote(&safe)
    );
    let mut cmd = Command::new("powershell");
    configure_hidden(&mut cmd);
    let _ = cmd
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .output();
    win_input::beep_reminder_tones();
}

pub fn run(params: &Value, ui: &UiBridge) -> String {
    let date_str = params
        .get("date")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let time_str = params
        .get("time")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if date_str.is_empty() || time_str.is_empty() {
        return "I need both a date and a time to set a reminder.".to_string();
    }

    let raw_msg = params
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("Reminder");
    let safe_msg = {
        let m = sanitize_msg(raw_msg);
        if m.is_empty() { "Reminder".into() } else { m }
    };

    let combined = format!("{date_str} {time_str}");
    let naive = ["%Y-%m-%d %H:%M", "%Y-%m-%d %H:%M:%S", "%Y-%m-%d %-H:%M", "%Y-%m-%d %I:%M %p"]
        .iter()
        .find_map(|fmt| NaiveDateTime::parse_from_str(&combined, fmt).ok());
    let Some(naive) = naive else {
        return "I couldn't parse that date or time. Please use YYYY-MM-DD and HH:MM.".to_string();
    };
    let Some(target_dt) = Local.from_local_datetime(&naive).single() else {
        return "I couldn't parse that date or time. Please use YYYY-MM-DD and HH:MM.".to_string();
    };
    if target_dt <= Local::now() {
        return "That time has already passed — I can't set a reminder in the past.".to_string();
    }

    let task_name = format!("JARVISReminder_{}", target_dt.format("%Y%m%d_%H%M%S"));
    let start_boundary = target_dt.format("%Y-%m-%dT%H:%M:%S").to_string();
    let exe_path = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "Jarvis.exe".into());

    let cmd_exe = if exe_path.contains(' ') {
        format!("\"{}\"", xml_escape(&exe_path))
    } else {
        xml_escape(&exe_path)
    };
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>
    <TimeTrigger>
      <StartBoundary>{start_boundary}</StartBoundary>
      <Enabled>true</Enabled>
    </TimeTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>LeastPrivilege</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT5M</ExecutionTimeLimit>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{cmd_exe}</Command>
      <Arguments>--run-reminder "{}"</Arguments>
    </Exec>
  </Actions>
</Task>"#,
        xml_escape(&safe_msg)
    );

    let xml_path = reminders_dir().join(format!("{task_name}.xml"));
    // Write UTF-16LE with BOM as expected by schtasks /XML
    let mut utf16_bytes = vec![0xFFu8, 0xFEu8];
    for u in xml.encode_utf16() {
        utf16_bytes.extend_from_slice(&u.to_le_bytes());
    }
    if let Err(e) = fs::write(&xml_path, &utf16_bytes) {
        return format!("Could not prepare the reminder script: {e}");
    }

    let mut cmd = Command::new("schtasks");
    configure_hidden(&mut cmd);
    let out = cmd
        .args([
            "/Create",
            "/TN",
            &task_name,
            "/XML",
            xml_path.to_str().unwrap_or(""),
            "/F",
        ])
        .output();
    let _ = fs::remove_file(&xml_path);

    match out {
        Ok(o) if o.status.success() => {
            let preview: String = safe_msg.chars().take(40).collect();
            ui.write_log(&format!("[Reminder] [OK] {date_str} {time_str} — {preview}"));
            format!(
                "Reminder set for {}.",
                target_dt.format("%B %d at %I:%M %p")
            )
        }
        _ => "I couldn't register the reminder with the system scheduler.".to_string(),
    }
}
