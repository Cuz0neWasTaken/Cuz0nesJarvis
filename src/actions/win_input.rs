//! Native Windows Win32 input, clipboard, audio volume, window focus, and registry helpers.

use std::thread;
use std::time::Duration;

#[cfg(windows)]
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_F1, VK_F10, VK_F11, VK_F12, VK_F2, VK_F3, VK_F4, VK_F5, VK_F6, VK_F7, VK_F8,
    VK_F9, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT, VK_OEM_MINUS, VK_OEM_PLUS, VK_PRIOR,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SNAPSHOT, VK_SPACE, VK_TAB, VK_UP, VK_VOLUME_DOWN,
    VK_VOLUME_MUTE, VK_VOLUME_UP,
};
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetSystemMetrics, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
    SendMessageW, SetCursorPos, SetForegroundWindow, ShowWindow, SM_CXSCREEN, SM_CYSCREEN,
    SW_RESTORE,
};

pub fn clipboard_get() -> anyhow::Result<String> {
    let mut cb = arboard::Clipboard::new()?;
    Ok(cb.get_text()?)
}

pub fn clipboard_set(text: &str) -> anyhow::Result<()> {
    let mut cb = arboard::Clipboard::new()?;
    cb.set_text(text.to_string())?;
    Ok(())
}

pub fn paste_text(text: &str) {
    if clipboard_set(text).is_ok() {
        thread::sleep(Duration::from_millis(130));
        hotkey(&["ctrl", "v"]);
        thread::sleep(Duration::from_millis(90));
    } else {
        type_unicode(text, 25);
    }
}

pub fn clear_and_paste(text: &str) {
    hotkey(&["ctrl", "a"]);
    thread::sleep(Duration::from_millis(90));
    press_key("delete");
    thread::sleep(Duration::from_millis(90));
    paste_text(text);
}

#[cfg(windows)]
fn key_to_vk(name: &str) -> Option<VIRTUAL_KEY> {
    let k = name.trim().to_lowercase();
    let vk = match k.as_str() {
        "ctrl" | "control" | "lctrl" => VK_CONTROL,
        "alt" | "menu" | "option" => VK_MENU,
        "shift" | "lshift" => VK_SHIFT,
        "win" | "winleft" | "super" | "cmd" | "command" | "meta" => VK_LWIN,
        "enter" | "return" => VK_RETURN,
        "esc" | "escape" => VK_ESCAPE,
        "tab" => VK_TAB,
        "space" | " " => VK_SPACE,
        "backspace" | "back" => VK_BACK,
        "delete" | "del" => VK_DELETE,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" | "pgup" | "prior" => VK_PRIOR,
        "pagedown" | "pgdn" | "next" => VK_NEXT,
        "printscreen" | "prtsc" | "snapshot" => VK_SNAPSHOT,
        "volumeup" | "volume_up" => VK_VOLUME_UP,
        "volumedown" | "volume_down" => VK_VOLUME_DOWN,
        "volumemute" | "volume_mute" | "mute" => VK_VOLUME_MUTE,
        "+" | "=" | "plus" | "equal" => VK_OEM_PLUS,
        "-" | "minus" => VK_OEM_MINUS,
        "f1" => VK_F1,
        "f2" => VK_F2,
        "f3" => VK_F3,
        "f4" => VK_F4,
        "f5" => VK_F5,
        "f6" => VK_F6,
        "f7" => VK_F7,
        "f8" => VK_F8,
        "f9" => VK_F9,
        "f10" => VK_F10,
        "f11" => VK_F11,
        "f12" => VK_F12,
        s if s.len() == 1 => {
            let ch = s.chars().next().unwrap().to_ascii_uppercase();
            if ch.is_ascii_alphanumeric() {
                VIRTUAL_KEY(ch as u16)
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(vk)
}

#[cfg(windows)]
fn send_vk(vk: VIRTUAL_KEY, key_up: bool) {
    let flags = if key_up {
        KEYEVENTF_KEYUP
    } else {
        Default::default()
    };
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn press_key(key: &str) {
    #[cfg(windows)]
    {
        if let Some(vk) = key_to_vk(key) {
            send_vk(vk, false);
            thread::sleep(Duration::from_millis(25));
            send_vk(vk, true);
        } else if key.chars().count() == 1 {
            type_unicode(key, 15);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = key;
    }
}

pub fn hotkey(keys: &[&str]) {
    #[cfg(windows)]
    {
        let vks: Vec<VIRTUAL_KEY> = keys.iter().filter_map(|k| key_to_vk(k)).collect();
        for &vk in &vks {
            send_vk(vk, false);
            thread::sleep(Duration::from_millis(18));
        }
        thread::sleep(Duration::from_millis(30));
        for &vk in vks.iter().rev() {
            send_vk(vk, true);
            thread::sleep(Duration::from_millis(18));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = keys;
    }
}

pub fn type_unicode(text: &str, delay_ms: u64) {
    #[cfg(windows)]
    {
        for u in text.encode_utf16() {
            let down = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: u,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            let up = INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: u,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            unsafe {
                SendInput(&[down, up], std::mem::size_of::<INPUT>() as i32);
            }
            if delay_ms > 0 {
                thread::sleep(Duration::from_millis(delay_ms));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (text, delay_ms);
    }
}

pub fn mouse_move(x: i32, y: i32) {
    #[cfg(windows)]
    unsafe {
        let _ = SetCursorPos(x, y);
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
    }
}

pub fn mouse_click(x: Option<i32>, y: Option<i32>, right: bool, double: bool) {
    if let (Some(cx), Some(cy)) = (x, y) {
        mouse_move(cx, cy);
        thread::sleep(Duration::from_millis(25));
    }
    #[cfg(windows)]
    {
        let (down_f, up_f) = if right {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
        } else {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
        };
        let clicks = if double { 2 } else { 1 };
        for _ in 0..clicks {
            let down = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dwFlags: down_f,
                        ..Default::default()
                    },
                },
            };
            let up = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dwFlags: up_f,
                        ..Default::default()
                    },
                },
            };
            unsafe {
                SendInput(&[down, up], std::mem::size_of::<INPUT>() as i32);
            }
            if double {
                thread::sleep(Duration::from_millis(65));
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (right, double);
    }
}

pub fn mouse_drag(x1: i32, y1: i32, x2: i32, y2: i32) {
    mouse_move(x1, y1);
    thread::sleep(Duration::from_millis(80));
    #[cfg(windows)]
    unsafe {
        let down = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: MOUSEEVENTF_LEFTDOWN,
                    ..Default::default()
                },
            },
        };
        SendInput(&[down], std::mem::size_of::<INPUT>() as i32);

        let steps = 20;
        let sw = GetSystemMetrics(SM_CXSCREEN).max(1);
        let sh = GetSystemMetrics(SM_CYSCREEN).max(1);
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let cx = x1 as f32 + (x2 - x1) as f32 * t;
            let cy = y1 as f32 + (y2 - y1) as f32 * t;
            let mv = INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: ((cx * 65535.0) / sw as f32) as i32,
                        dy: ((cy * 65535.0) / sh as f32) as i32,
                        dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE,
                        ..Default::default()
                    },
                },
            };
            SendInput(&[mv], std::mem::size_of::<INPUT>() as i32);
            thread::sleep(Duration::from_millis(16));
        }

        let up = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: MOUSEEVENTF_LEFTUP,
                    ..Default::default()
                },
            },
        };
        SendInput(&[up], std::mem::size_of::<INPUT>() as i32);
    }
    #[cfg(not(windows))]
    {
        let _ = (x2, y2);
    }
}

pub fn mouse_scroll(delta: i32, horizontal: bool) {
    #[cfg(windows)]
    {
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    mouseData: delta as u32,
                    dwFlags: if horizontal {
                        MOUSEEVENTF_HWHEEL
                    } else {
                        MOUSEEVENTF_WHEEL
                    },
                    ..Default::default()
                },
            },
        };
        unsafe {
            SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (delta, horizontal);
    }
}

pub fn focus_window_by_title(query: &str) -> bool {
    #[cfg(windows)]
    {
        struct Search {
            needle: String,
            found: Option<HWND>,
        }
        unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let state = &mut *(lparam.0 as *mut Search);
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let len = GetWindowTextLengthW(hwnd);
            if len <= 0 {
                return BOOL(1);
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let got = GetWindowTextW(hwnd, &mut buf);
            if got > 0 {
                let title = String::from_utf16_lossy(&buf[..got as usize]).to_lowercase();
                if title.contains(&state.needle) {
                    state.found = Some(hwnd);
                    return BOOL(0);
                }
            }
            BOOL(1)
        }
        let mut s = Search {
            needle: query.to_lowercase(),
            found: None,
        };
        unsafe {
            let _ = EnumWindows(Some(cb), LPARAM(&mut s as *mut Search as isize));
            if let Some(h) = s.found {
                let _ = ShowWindow(h, SW_RESTORE);
                let _ = SetForegroundWindow(h);
                return true;
            }
        }
        false
    }
    #[cfg(not(windows))]
    {
        let _ = query;
        false
    }
}

pub fn sleep_display() {
    #[cfg(windows)]
    unsafe {
        // HWND_BROADCAST = 0xFFFF, WM_SYSCOMMAND = 0x0112, SC_MONITORPOWER = 0xF170, 2 = power off
        SendMessageW(
            HWND(0xFFFF as *mut _),
            0x0112,
            WPARAM(0xF170),
            LPARAM(2),
        );
    }
}

pub fn set_master_volume_pct(pct: u8) -> anyhow::Result<()> {
    let clamped = pct.min(100) as f32 / 100.0;
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
        use windows::Win32::Media::Audio::{
            eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator,
        };
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
        };

        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let vol: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        vol.SetMasterVolumeLevelScalar(clamped, std::ptr::null())?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = clamped;
        Ok(())
    }
}

pub fn set_wallpaper_file(path: &std::path::Path) -> anyhow::Result<()> {
    #[cfg(windows)]
    unsafe {
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER,
        };
        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(wide.as_ptr() as *mut _),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Ok(())
    }
}

pub fn beep_reminder_tones() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Diagnostics::Debug::Beep;
        for freq in [800u32, 1000, 1200] {
            let _ = Beep(freq, 180);
            thread::sleep(Duration::from_millis(80));
        }
    }
}
