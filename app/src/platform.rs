//! Cross-platform desktop helpers:
//! - Frontmost target app detection (macOS / Windows / Linux)
//! - Non-destructive clipboard + paste insertion
//! - Floating capsule overlay window styling (macOS NSWindow CALayer pill, Windows rounded non-activating)
//! - Subtle synthesized audio cues via `cpal` (zero external sound assets)
use std::time::Duration;
use velt::prelude::WindowHandle;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TargetApp {
    pub name: String,
    pub exe: String,
    pub title: String,
}

/// Returns the frontmost application outside of Syll, if detectable.
pub fn frontmost_app() -> TargetApp {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSWorkspace;
        let ws = unsafe { NSWorkspace::sharedWorkspace() };
        if let Some(app) = unsafe { ws.frontmostApplication() } {
            let name = unsafe { app.localizedName() }
                .map(|s| s.to_string())
                .unwrap_or_default();
            let bundle = unsafe { app.bundleIdentifier() }
                .map(|s| s.to_string())
                .unwrap_or_default();
            if name.eq_ignore_ascii_case("syll") || bundle == syll::data::APP_ID {
                return TargetApp::default();
            }
            return TargetApp {
                exe: if bundle.is_empty() {
                    name.to_lowercase()
                } else {
                    bundle
                },
                name,
                title: String::new(),
            };
        }
        TargetApp::default()
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
        };
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd == 0 {
            return TargetApp::default();
        }
        let mut buf = [0u16; 256];
        let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        let title = if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == std::process::id() {
            return TargetApp::default();
        }
        let name = title
            .rsplit(" - ")
            .next()
            .unwrap_or(&title)
            .trim()
            .to_string();
        TargetApp {
            exe: name.to_lowercase(),
            name,
            title,
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let out = std::process::Command::new("xdotool")
            .args(["getactivewindow", "getwindowname"])
            .output()
            .ok();
        let title = out
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();
        if title.eq_ignore_ascii_case("syll") {
            return TargetApp::default();
        }
        TargetApp {
            exe: title.to_lowercase(),
            name: title.clone(),
            title,
        }
    }
}

/// Inserts text into the active app by placing it on the clipboard and issuing Cmd+V / Ctrl+V,
/// optionally restoring the previous plain-text clipboard shortly after.
pub fn insert_text(text: &str, restore_clipboard: bool) -> Result<(), String> {
    let previous = if restore_clipboard {
        read_clipboard_text()
    } else {
        None
    };

    write_clipboard_text(text)?;
    std::thread::sleep(Duration::from_millis(35));
    send_paste_shortcut()?;

    if restore_clipboard {
        if let Some(prev) = previous {
            let inserted = text.to_string();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(900));
                // Only restore if the user hasn't copied something else in the meantime.
                if read_clipboard_text().as_deref() == Some(inserted.as_str()) {
                    let _ = write_clipboard_text(&prev);
                }
            });
        }
    }
    Ok(())
}

pub fn write_clipboard_text(text: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new("pbcopy")
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("pbcopy failed: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(text.as_bytes())
                .map_err(|e| format!("pbcopy write failed: {e}"))?;
        }
        let _ = child.wait();
        Ok(())
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
        const CF_UNICODETEXT: u32 = 13;
        let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
        let bytes = wide.len() * 2;
        unsafe {
            if OpenClipboard(0) == 0 {
                return Err("Clipboard is busy".into());
            }
            EmptyClipboard();
            let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes);
            if hmem.is_null() {
                CloseClipboard();
                return Err("Out of memory for clipboard".into());
            }
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                GlobalUnlock(hmem);
                SetClipboardData(CF_UNICODETEXT, hmem as isize);
            }
            CloseClipboard();
        }
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new("xclip")
            .args(["-selection", "clipboard"])
            .stdin(Stdio::piped())
            .spawn()
            .or_else(|_| Command::new("wl-copy").stdin(Stdio::piped()).spawn())
            .map_err(|e| format!("clipboard copy failed: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        let _ = child.wait();
        Ok(())
    }
}

pub fn read_clipboard_text() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("pbpaste").output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, OpenClipboard,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        const CF_UNICODETEXT: u32 = 13;
        unsafe {
            if OpenClipboard(0) == 0 {
                return None;
            }
            let h = GetClipboardData(CF_UNICODETEXT);
            let out = if h != 0 {
                let ptr = GlobalLock(h as *mut core::ffi::c_void) as *const u16;
                if !ptr.is_null() {
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 && len < 65_536 {
                        len += 1;
                    }
                    let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
                    GlobalUnlock(h as *mut core::ffi::c_void);
                    Some(text)
                } else {
                    None
                }
            } else {
                None
            };
            CloseClipboard();
            out
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        None
    }
}

fn send_paste_shortcut() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("osascript")
            .args([
                "-e",
                "tell application \"System Events\" to keystroke \"v\" using command down",
            ])
            .status()
            .map_err(|e| format!("Couldn't send Cmd+V: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err("Accessibility permission needed to paste into other apps (copied to clipboard).".into())
        }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL,
        };
        let key = |vk: u16, up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let inputs = [
            key(VK_CONTROL, false),
            key(b'V' as u16, false),
            key(b'V' as u16, true),
            key(VK_CONTROL, true),
        ];
        let sent = unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            )
        };
        if sent == inputs.len() as u32 {
            Ok(())
        } else {
            Err("Couldn't paste into the target window (copied to clipboard).".into())
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let ok = std::process::Command::new("xdotool")
            .args(["key", "--clearmodifiers", "ctrl+v"])
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            Ok(())
        } else {
            Err("Install xdotool to paste automatically (copied to clipboard).".into())
        }
    }
}

/// Applies native capsule window chrome to the floating dictation pill window:
/// - Floating above all apps & full-screen Spaces
/// - Non-activating / click-through so typing focus stays in the target app
/// - Razor-sharp pill corner clipping (`CALayer.cornerRadius` on macOS, `CreateRoundRectRgn` on Windows)
pub fn style_pill_window(handle: WindowHandle, width: f32, height: f32) {
    let Some(raw) = handle.raw_window_handle() else {
        return;
    };

    #[cfg(target_os = "macos")]
    {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        use objc2_app_kit::{NSColor, NSView, NSWindowCollectionBehavior};
        use raw_window_handle::RawWindowHandle;

        if let RawWindowHandle::AppKit(appkit) = raw {
            unsafe {
                let ns_view: *mut NSView = appkit.ns_view.as_ptr().cast();
                if let Some(view) = ns_view.as_ref() {
                    let _: () = msg_send![view, setWantsLayer: true];
                    let layer: *mut AnyObject = msg_send![view, layer];
                    if !layer.is_null() {
                        let radius = (height * 0.5) as f64;
                        let _: () = msg_send![layer, setCornerRadius: radius];
                        let _: () = msg_send![layer, setMasksToBounds: true];
                    }
                    if let Some(win) = view.window() {
                        // Float above regular windows and full-screen spaces.
                        win.setLevel(25); // NSStatusWindowLevel
                        win.setCollectionBehavior(
                            NSWindowCollectionBehavior::CanJoinAllSpaces
                                | NSWindowCollectionBehavior::FullScreenAuxiliary
                                | NSWindowCollectionBehavior::Stationary,
                        );
                        win.setOpaque(false);
                        win.setBackgroundColor(Some(&NSColor::clearColor()));
                        win.setHasShadow(true);
                        win.setIgnoresMouseEvents(true);
                        let _ = width;
                    }
                }
            }
        }
    }

    #[cfg(windows)]
    {
        use raw_window_handle::RawWindowHandle;
        use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        };
        if let RawWindowHandle::Win32(win32) = raw {
            let hwnd = win32.hwnd.get();
            unsafe {
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(
                    hwnd,
                    GWL_EXSTYLE,
                    ex | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT)
                        as isize,
                );
                let rgn = CreateRoundRectRgn(
                    0,
                    0,
                    width.round() as i32 + 1,
                    height.round() as i32 + 1,
                    height.round() as i32,
                    height.round() as i32,
                );
                if rgn != 0 {
                    SetWindowRgn(hwnd, rgn, 1);
                }
            }
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = (raw, width, height);
    }
}

/// Resizes and re-centers the floating pill window smoothly around its horizontal center.
#[allow(unused_variables)]
pub fn resize_pill_window(handle: WindowHandle, width: f32, height: f32, bottom: bool) {
    let Some(raw) = handle.raw_window_handle() else {
        return;
    };

    #[cfg(target_os = "macos")]
    {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        use objc2_app_kit::NSView;
        use objc2_foundation::{NSPoint, NSRect, NSSize};
        use raw_window_handle::RawWindowHandle;

        if let RawWindowHandle::AppKit(appkit) = raw {
            unsafe {
                let ns_view: *mut NSView = appkit.ns_view.as_ptr().cast();
                if let Some(view) = ns_view.as_ref() {
                    if let Some(win) = view.window() {
                        let frame = win.frame();
                        let center_x = frame.origin.x + frame.size.width * 0.5;
                        let new_x = (center_x - width as f64 * 0.5).round();
                        let new_frame = NSRect::new(
                            NSPoint::new(new_x, frame.origin.y),
                            NSSize::new(width as f64, height as f64),
                        );
                        win.setFrame_display_animate(new_frame, true, false);
                        let layer: *mut AnyObject = msg_send![view, layer];
                        if !layer.is_null() {
                            let radius = (height * 0.5) as f64;
                            let _: () = msg_send![layer, setCornerRadius: radius];
                        }
                    }
                }
            }
        }
    }

    #[cfg(windows)]
    {
        use raw_window_handle::RawWindowHandle;
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowRect, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE,
        };
        if let RawWindowHandle::Win32(win32) = raw {
            let hwnd = win32.hwnd.get();
            unsafe {
                let mut rect: RECT = std::mem::zeroed();
                if GetWindowRect(hwnd, &mut rect) != 0 {
                    let cx = (rect.left + rect.right) / 2;
                    let w = width.round() as i32;
                    let h = height.round() as i32;
                    let nx = cx - w / 2;
                    SetWindowPos(hwnd, HWND_TOPMOST, nx, rect.top, w, h, SWP_NOACTIVATE);
                    let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, h, h);
                    if rgn != 0 {
                        SetWindowRgn(hwnd, rgn, 1);
                    }
                }
            }
        }
    }
}

/// Subtle synthesized cue tone on a background thread (start, stop, done).
#[derive(Clone, Copy)]
pub enum Cue {
    Start,
    Stop,
    Done,
}

pub fn play_cue(cue: Cue, enabled: bool) {
    if !enabled {
        return;
    }
    std::thread::spawn(move || {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            return;
        };
        let Ok(cfg) = device.default_output_config() else {
            return;
        };
        let rate = cfg.sample_rate().0 as f32;
        let channels = cfg.channels() as usize;
        let (f0, f1, dur_ms) = match cue {
            Cue::Start => (540.0f32, 760.0f32, 75u64),
            Cue::Stop => (680.0f32, 460.0f32, 70u64),
            Cue::Done => (640.0f32, 920.0f32, 95u64),
        };
        let total_frames = ((rate * dur_ms as f32) / 1000.0) as usize;
        let mut idx = 0usize;
        let stream_cfg: cpal::StreamConfig = cfg.into();
        let stream = device.build_output_stream(
            &stream_cfg,
            move |data: &mut [f32], _| {
                for frame in data.chunks_mut(channels) {
                    let s = if idx < total_frames {
                        let t = idx as f32 / total_frames as f32;
                        let freq = f0 + (f1 - f0) * t;
                        let env = (std::f32::consts::PI * t).sin().powf(1.4) * 0.10;
                        let phase = 2.0 * std::f32::consts::PI * freq * (idx as f32 / rate);
                        idx += 1;
                        phase.sin() * env
                    } else {
                        0.0
                    };
                    for ch in frame.iter_mut() {
                        *ch = s;
                    }
                }
            },
            |_| {},
            None,
        );
        if let Ok(stream) = stream {
            let _ = stream.play();
            std::thread::sleep(Duration::from_millis(dur_ms + 30));
        }
    });
}

/// Returns `true` when `accelerator` is a single modifier/special key (like `"RightOption"`,
/// `"RightCmd"`, `"Fn"`, `"CapsLock"`) or uses side-specific modifiers that OS `RegisterHotKey`
/// / `RegisterEventHotKey` does not support and is therefore watched directly via hardware state.
pub fn is_polled_shortcut(accelerator: &str) -> bool {
    let parts: Vec<String> = accelerator
        .split('+')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return false;
    }
    if parts.len() == 1 {
        return is_modifier_or_special_token(&parts[0]);
    }
    parts.iter().any(|p| {
        matches!(
            p.as_str(),
            "leftoption"
                | "rightoption"
                | "leftalt"
                | "rightalt"
                | "leftcmd"
                | "rightcmd"
                | "leftctrl"
                | "rightctrl"
                | "leftshift"
                | "rightshift"
                | "fn"
                | "globe"
                | "capslock"
        )
    })
}

pub fn is_modifier_or_special_token(tok: &str) -> bool {
    matches!(
        tok.to_ascii_lowercase().as_str(),
        "leftoption"
            | "rightoption"
            | "leftalt"
            | "rightalt"
            | "option"
            | "alt"
            | "leftcmd"
            | "rightcmd"
            | "cmd"
            | "super"
            | "meta"
            | "leftctrl"
            | "rightctrl"
            | "ctrl"
            | "control"
            | "leftshift"
            | "rightshift"
            | "shift"
            | "fn"
            | "globe"
            | "capslock"
    )
}

/// Returns the list of physical keys currently held down on the keyboard, distinguishing left and
/// right modifiers (`RightOption`, `LeftOption`, `RightCmd`, `Fn`, `CapsLock`, letters, F-keys).
pub fn pressed_physical_keys() -> Vec<String> {
    #[cfg(target_os = "macos")]
    {
        #[link(name = "CoreGraphics", kind = "framework")]
        extern "C" {
            fn CGEventSourceKeyState(state_id: i32, key: u16) -> bool;
        }
        const COMBINED_SESSION: i32 = 1;
        const TABLE: &[(u16, &str)] = &[
            // Side-specific modifiers & special keys first (matching Vorto ordering)
            (59, "LeftCtrl"),
            (62, "RightCtrl"),
            (58, "LeftOption"),
            (61, "RightOption"),
            (56, "LeftShift"),
            (60, "RightShift"),
            (55, "LeftCmd"),
            (54, "RightCmd"),
            (63, "Fn"),
            (57, "CapsLock"),
            (53, "Escape"),
            // Navigation & whitespace
            (49, "Space"),
            (36, "Enter"),
            (48, "Tab"),
            (51, "Backspace"),
            (117, "Delete"),
            (115, "Home"),
            (119, "End"),
            (116, "PageUp"),
            (121, "PageDown"),
            (123, "Left"),
            (124, "Right"),
            (125, "Down"),
            (126, "Up"),
            // Function keys
            (122, "F1"),
            (120, "F2"),
            (99, "F3"),
            (118, "F4"),
            (96, "F5"),
            (97, "F6"),
            (98, "F7"),
            (100, "F8"),
            (101, "F9"),
            (109, "F10"),
            (103, "F11"),
            (111, "F12"),
            (105, "F13"),
            (107, "F14"),
            (113, "F15"),
            (106, "F16"),
            (64, "F17"),
            (79, "F18"),
            (80, "F19"),
            (90, "F20"),
            // Letters & digits
            (0, "A"), (11, "B"), (8, "C"), (2, "D"), (14, "E"), (3, "F"), (5, "G"),
            (4, "H"), (34, "I"), (38, "J"), (40, "K"), (37, "L"), (46, "M"), (45, "N"),
            (31, "O"), (35, "P"), (12, "Q"), (15, "R"), (1, "S"), (17, "T"), (32, "U"),
            (9, "V"), (13, "W"), (7, "X"), (16, "Y"), (6, "Z"),
            (29, "0"), (18, "1"), (19, "2"), (20, "3"), (21, "4"),
            (23, "5"), (22, "6"), (26, "7"), (28, "8"), (25, "9"),
        ];
        let mut out = Vec::new();
        for &(kc, name) in TABLE {
            if unsafe { CGEventSourceKeyState(COMBINED_SESSION, kc) } {
                out.push(name.to_string());
            }
        }
        out
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        let down = |vk: i32| unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 };
        const TABLE: &[(i32, &str)] = &[
            (0xA2, "LeftCtrl"),
            (0xA3, "RightCtrl"),
            (0xA4, "LeftAlt"),
            (0xA5, "RightAlt"),
            (0xA0, "LeftShift"),
            (0xA1, "RightShift"),
            (0x5B, "LeftCmd"),
            (0x5C, "RightCmd"),
            (0x14, "CapsLock"),
            (0x1B, "Escape"),
            (0x20, "Space"),
            (0x0D, "Enter"),
            (0x09, "Tab"),
            (0x08, "Backspace"),
            (0x2E, "Delete"),
            (0x24, "Home"),
            (0x23, "End"),
            (0x21, "PageUp"),
            (0x22, "PageDown"),
            (0x25, "Left"),
            (0x26, "Up"),
            (0x27, "Right"),
            (0x28, "Down"),
        ];
        let mut out = Vec::new();
        for &(vk, name) in TABLE {
            if down(vk) {
                out.push(name.to_string());
            }
        }
        for n in 1..=24 {
            if down(0x6F + n) {
                out.push(format!("F{n}"));
            }
        }
        for b in b'A'..=b'Z' {
            if down(b as i32) {
                out.push((b as char).to_string());
            }
        }
        for b in b'0'..=b'9' {
            if down(b as i32) {
                out.push((b as char).to_string());
            }
        }
        // Windows AltGr fires LeftCtrl + RightAlt together; keep RightAlt only.
        if out.iter().any(|k| k == "RightAlt") {
            out.retain(|k| k != "LeftCtrl");
        }
        out
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Vec::new()
    }
}

/// Returns `true` if the keys belonging to `accelerator` (e.g. `"RightOption"`, `"Alt+Space"`,
/// `"Cmd+Shift+D"`, `"F9"`) are currently physically held down.
pub fn shortcut_keys_held(accelerator: &str) -> bool {
    let parts: Vec<&str> = accelerator
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return false;
    }

    #[cfg(target_os = "macos")]
    {
        #[link(name = "CoreGraphics", kind = "framework")]
        extern "C" {
            fn CGEventSourceKeyState(state_id: i32, key: u16) -> bool;
        }
        const COMBINED_SESSION: i32 = 1;
        let down = |kc: u16| unsafe { CGEventSourceKeyState(COMBINED_SESSION, kc) };

        parts.iter().all(|part| match part.to_ascii_lowercase().as_str() {
            "leftcmd" | "leftmeta" | "leftsuper" => down(55),
            "rightcmd" | "rightmeta" | "rightsuper" => down(54),
            "cmd" | "super" | "meta" | "cmdorctrl" | "command" => down(55) || down(54),
            "leftctrl" | "leftcontrol" => down(59),
            "rightctrl" | "rightcontrol" => down(62),
            "ctrl" | "control" => down(59) || down(62),
            "leftoption" | "leftalt" => down(58),
            "rightoption" | "rightalt" => down(61),
            "alt" | "option" => down(58) || down(61),
            "leftshift" => down(56),
            "rightshift" => down(60),
            "shift" => down(56) || down(60),
            "fn" | "globe" => down(63),
            "capslock" => down(57),
            other => mac_keycode(other).is_some_and(down),
        })
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        let down = |vk: i32| unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 };

        parts.iter().all(|part| match part.to_ascii_lowercase().as_str() {
            "leftcmd" | "leftmeta" | "leftsuper" => down(0x5B),
            "rightcmd" | "rightmeta" | "rightsuper" => down(0x5C),
            "cmd" | "super" | "meta" => down(0x5B) || down(0x5C),
            "leftctrl" | "leftcontrol" => down(0xA2),
            "rightctrl" | "rightcontrol" => down(0xA3),
            "ctrl" | "control" | "cmdorctrl" => down(0x11) || down(0xA2) || down(0xA3),
            "leftoption" | "leftalt" => down(0xA4),
            "rightoption" | "rightalt" => down(0xA5),
            "alt" | "option" => down(0x12) || down(0xA4) || down(0xA5),
            "leftshift" => down(0xA0),
            "rightshift" => down(0xA1),
            "shift" => down(0x10) || down(0xA0) || down(0xA1),
            "capslock" => down(0x14),
            other => win_vk(other).is_some_and(down),
        })
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = parts;
        false
    }
}

#[cfg(target_os = "macos")]
fn mac_keycode(key: &str) -> Option<u16> {
    Some(match key {
        "a" => 0, "s" => 1, "d" => 2, "f" => 3, "h" => 4, "g" => 5, "z" => 6, "x" => 7,
        "c" => 8, "v" => 9, "b" => 11, "q" => 12, "w" => 13, "e" => 14, "r" => 15,
        "y" => 16, "t" => 17, "1" => 18, "2" => 19, "3" => 20, "4" => 21, "6" => 22,
        "5" => 23, "9" => 25, "7" => 26, "8" => 28, "0" => 29, "o" => 31, "u" => 32,
        "i" => 34, "p" => 35, "enter" | "return" => 36, "l" => 37, "j" => 38, "k" => 40,
        "n" => 45, "m" => 46, "tab" => 48, "space" => 49, "backspace" => 51,
        "escape" | "esc" => 53, "delete" => 117, "home" => 115, "end" => 119,
        "pageup" => 116, "pagedown" => 121, "left" | "arrowleft" => 123,
        "right" | "arrowright" => 124, "down" | "arrowdown" => 125, "up" | "arrowup" => 126,
        "f1" => 122, "f2" => 120, "f3" => 99, "f4" => 118, "f5" => 96, "f6" => 97,
        "f7" => 98, "f8" => 100, "f9" => 101, "f10" => 109, "f11" => 103, "f12" => 111,
        "f13" => 105, "f14" => 107, "f15" => 113, "f16" => 106, "f17" => 64,
        "f18" => 79, "f19" => 80, "f20" => 90,
        _ => return None,
    })
}

#[cfg(windows)]
fn win_vk(key: &str) -> Option<i32> {
    if key.len() == 1 {
        let b = key.as_bytes()[0].to_ascii_uppercase();
        if b.is_ascii_alphanumeric() {
            return Some(b as i32);
        }
    }
    if let Some(rest) = key.strip_prefix('f') {
        if let Ok(n) = rest.parse::<i32>() {
            if (1..=24).contains(&n) {
                return Some(0x6F + n);
            }
        }
    }
    Some(match key {
        "space" => 0x20,
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "backspace" => 0x08,
        "delete" => 0x2E,
        "escape" | "esc" => 0x1B,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "left" | "arrowleft" => 0x25,
        "up" | "arrowup" => 0x26,
        "right" | "arrowright" => 0x27,
        "down" | "arrowdown" => 0x28,
        _ => return None,
    })
}
