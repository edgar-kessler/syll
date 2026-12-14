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
    /// Process id of the target app (0 when unknown).
    pub pid: u32,
    /// Native top-level window of the target (Windows `HWND`; 0 elsewhere or when unknown).
    pub window: isize,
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
            let pid: i32 = unsafe { objc2::msg_send![&*app, processIdentifier] };
            return TargetApp {
                exe: if bundle.is_empty() {
                    name.to_lowercase()
                } else {
                    bundle
                },
                name,
                title: String::new(),
                pid: pid.max(0) as u32,
                window: 0,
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
            pid,
            window: hwnd as isize,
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
            pid: 0,
            window: 0,
        }
    }
}

/// Hands keyboard focus back to the app that was in front when dictation started, so the paste
/// lands there even if something (a permission prompt, the Syll window) took focus meanwhile.
pub fn refocus_target(target: &TargetApp) {
    #[cfg(target_os = "macos")]
    {
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send};
        if target.pid == 0 {
            return;
        }
        unsafe {
            let ws: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
            let front: *mut AnyObject = msg_send![ws, frontmostApplication];
            if !front.is_null() {
                let front_pid: i32 = msg_send![front, processIdentifier];
                if front_pid == target.pid as i32 {
                    return;
                }
            }
            let app: *mut AnyObject = msg_send![
                class!(NSRunningApplication),
                runningApplicationWithProcessIdentifier: target.pid as i32
            ];
            if app.is_null() {
                return;
            }
            // NSApplicationActivateIgnoringOtherApps = 1 << 1
            let _: bool = msg_send![app, activateWithOptions: 2usize];
        }
        std::thread::sleep(Duration::from_millis(70));
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, IsWindow, SetForegroundWindow,
        };
        let hwnd = target.window as windows_sys::Win32::Foundation::HWND;
        if hwnd == 0 {
            return;
        }
        unsafe {
            if GetForegroundWindow() == hwnd || IsWindow(hwnd) == 0 {
                return;
            }
            SetForegroundWindow(hwnd);
        }
        std::thread::sleep(Duration::from_millis(45));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = target;
    }
}

/// The app that has keyboard focus right now – taken just before Syll opens its overlay window,
/// so [`restore_foreground`] can hand focus straight back (opening a window activates Syll).
pub fn foreground_token() -> TargetApp {
    frontmost_app()
}

/// Gives focus back to `token` immediately (no waiting) – used right after the pill window has
/// opened. Does nothing when Syll itself was in front.
pub fn restore_foreground(token: &TargetApp) {
    #[cfg(target_os = "macos")]
    unsafe {
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send};
        if token.pid == 0 || token.pid == std::process::id() {
            return;
        }
        let app: *mut AnyObject = msg_send![
            class!(NSRunningApplication),
            runningApplicationWithProcessIdentifier: token.pid as i32
        ];
        if !app.is_null() {
            // NSApplicationActivateIgnoringOtherApps = 1 << 1
            let _: bool = msg_send![app, activateWithOptions: 2usize];
        }
    }
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindow, SetForegroundWindow};
        let hwnd = token.window as windows_sys::Win32::Foundation::HWND;
        if hwnd != 0 && IsWindow(hwnd) != 0 {
            SetForegroundWindow(hwnd);
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = token;
    }
}

/// Index (in `os::monitors()` order) of the screen under the mouse pointer, if known.
pub fn pointer_monitor(monitors: &[velt::prelude::os::Monitor]) -> Option<usize> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut pt = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut pt) } == 0 {
            return None;
        }
        // Monitor rects are in pt of their own screen; the cursor is in physical pixels.
        let (x, y) = (pt.x as f32, pt.y as f32);
        monitors.iter().position(|m| {
            let s = m.scale.max(0.5);
            let b = m.bounds;
            x >= b.x * s && x < (b.x + b.w) * s && y >= b.y * s && y < (b.y + b.h) * s
        })
    }
    #[cfg(not(windows))]
    {
        let _ = monitors;
        None
    }
}

/// What to do when Syll couldn't paste by itself (the text is on the clipboard).
pub const PASTE_HINT: &str = if cfg!(target_os = "macos") {
    "Press ⌘V to paste"
} else {
    "Press Ctrl+V to paste"
};

/// Opens the system settings page that lets Syll paste into other apps (macOS Accessibility).
pub fn open_paste_permission_settings() {
    #[cfg(target_os = "macos")]
    velt::prelude::os::open_path(
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
    );
}

/// Inserts text into the active app by placing it on the clipboard and issuing Cmd+V / Ctrl+V,
/// optionally restoring the previous plain-text clipboard shortly after.
pub fn insert_text(text: &str, restore_clipboard: bool, target: &TargetApp) -> Result<(), String> {
    let previous = if restore_clipboard {
        read_clipboard_text()
    } else {
        None
    };

    write_clipboard_text(text)?;
    refocus_target(target);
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

/// Gap between the floating pill and the bottom of the usable screen area (above the Dock /
/// taskbar), in pt.
pub const PILL_BOTTOM_MARGIN: f64 = 26.0;
/// Gap between the floating pill and the top of the usable screen area (below the menu bar).
pub const PILL_TOP_MARGIN: f64 = 14.0;

/// Which screen the floating pill belongs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillScreen {
    /// The screen under the mouse pointer – where the user is working right now.
    Pointer,
    /// The screen the pill window already sits on (while it grows and shrinks).
    Current,
}

/// Applies the native capsule chrome to the floating pill window once it exists:
/// - floats above regular windows and full-screen Spaces, never takes focus or clicks
/// - razor-sharp capsule corners (`CALayer.cornerRadius` on macOS, a DPI-aware rounded window
///   region on Windows)
/// - macOS: starts fully transparent; [`pill_present`] fades it in where it belongs
pub fn pill_style(handle: WindowHandle, width: f32, height: f32) {
    #[cfg(target_os = "macos")]
    unsafe {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        let Some((view, win)) = mac::view_and_window(handle) else {
            return;
        };
        let _: () = msg_send![view, setWantsLayer: true];
        let layer: *mut AnyObject = msg_send![view, layer];
        if !layer.is_null() {
            let _: () = msg_send![layer, setCornerRadius: (height * 0.5) as f64];
            let _: () = msg_send![layer, setMasksToBounds: true];
        }
        // NSStatusWindowLevel: above normal windows, below system alerts.
        let _: () = msg_send![win, setLevel: 25isize];
        // CanJoinAllSpaces (1) | Stationary (16) | IgnoresCycle (64) | FullScreenAuxiliary (256)
        let _: () = msg_send![win, setCollectionBehavior: 1usize | 16 | 64 | 256];
        let _: () = msg_send![win, setOpaque: false];
        let clear: *mut AnyObject = msg_send![objc2::class!(NSColor), clearColor];
        let _: () = msg_send![win, setBackgroundColor: clear];
        let _: () = msg_send![win, setHasShadow: true];
        let _: () = msg_send![win, setIgnoresMouseEvents: true];
        let _: () = msg_send![win, setAlphaValue: 0.0f64];
        let _ = width;
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        };
        let Some(hwnd) = win::hwnd(handle) else {
            return;
        };
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(
                hwnd,
                GWL_EXSTYLE,
                ex | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT)
                    as isize,
            );
        }
        let _ = (width, height);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = (handle, width, height);
    }
}

/// Shows the pill centred on the screen under the mouse pointer: on macOS it grows out of a
/// small capsule while fading in; elsewhere it simply moves into place.
pub fn pill_present(handle: WindowHandle, width: f32, height: f32, bottom: bool) {
    #[cfg(target_os = "macos")]
    unsafe {
        use objc2::msg_send;
        use objc2_foundation::{NSPoint, NSRect, NSSize};
        let Some((_, win)) = mac::view_and_window(handle) else {
            return;
        };
        let screen = mac::screen_under_pointer();
        let Some(target) = mac::pill_frame(screen, width as f64, height as f64, bottom) else {
            return;
        };
        let start_w = (height as f64 * 1.9).min(target.size.width);
        let start = NSRect::new(
            NSPoint::new(
                mac::snap(screen, target.origin.x + (target.size.width - start_w) * 0.5),
                target.origin.y,
            ),
            NSSize::new(start_w, target.size.height),
        );
        let _: () = msg_send![win, setAlphaValue: 0.0f64];
        let _: () = msg_send![win, setFrame: start, display: true];
        let _: () = msg_send![win, orderFrontRegardless];
        mac::animate(0.24, "easeOut", || {
            let animator: *mut objc2::runtime::AnyObject = msg_send![win, animator];
            let _: () = msg_send![animator, setAlphaValue: 1.0f64];
            let _: () = msg_send![animator, setFrame: target, display: true];
        });
    }

    #[cfg(windows)]
    {
        if let Some(hwnd) = win::hwnd(handle) {
            win::place(hwnd, width, height, bottom, PillScreen::Pointer);
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = (handle, width, height, bottom);
    }
}

/// Resizes the pill while it is on screen, keeping it exactly centred on its screen (no drift):
/// animated on macOS, immediate elsewhere.
pub fn pill_resize(handle: WindowHandle, width: f32, height: f32, bottom: bool) {
    #[cfg(target_os = "macos")]
    unsafe {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        let Some((_, win)) = mac::view_and_window(handle) else {
            return;
        };
        let mut screen: *mut AnyObject = msg_send![win, screen];
        if screen.is_null() {
            screen = mac::screen_under_pointer();
        }
        let Some(target) = mac::pill_frame(screen, width as f64, height as f64, bottom) else {
            return;
        };
        mac::animate(0.2, "easeOut", || {
            let animator: *mut AnyObject = msg_send![win, animator];
            let _: () = msg_send![animator, setFrame: target, display: true];
        });
    }

    #[cfg(windows)]
    {
        if let Some(hwnd) = win::hwnd(handle) {
            win::place(hwnd, width, height, bottom, PillScreen::Current);
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = (handle, width, height, bottom);
    }
}

/// Fades the pill out (macOS). The window stays alive – fully transparent and click-through – so
/// the next dictation appears instantly. Returns `false` where windows can't fade (caller closes).
pub fn pill_dismiss(handle: WindowHandle) -> bool {
    #[cfg(target_os = "macos")]
    unsafe {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        let Some((_, win)) = mac::view_and_window(handle) else {
            return false;
        };
        mac::animate(0.2, "easeIn", || {
            let animator: *mut AnyObject = msg_send![win, animator];
            let _: () = msg_send![animator, setAlphaValue: 0.0f64];
        });
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = handle;
        false
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{class, msg_send};
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
    use raw_window_handle::RawWindowHandle;
    use velt::prelude::WindowHandle;

    pub(super) unsafe fn view_and_window(
        handle: WindowHandle,
    ) -> Option<(*mut AnyObject, *mut AnyObject)> {
        let RawWindowHandle::AppKit(appkit) = handle.raw_window_handle()? else {
            return None;
        };
        let view: *mut AnyObject = appkit.ns_view.as_ptr().cast();
        if view.is_null() {
            return None;
        }
        let win: *mut AnyObject = msg_send![view, window];
        (!win.is_null()).then_some((view, win))
    }

    /// The screen the mouse pointer is on (falls back to the main screen).
    pub(super) unsafe fn screen_under_pointer() -> *mut AnyObject {
        let mouse: NSPoint = msg_send![class!(NSEvent), mouseLocation];
        let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
        if !screens.is_null() {
            let count: usize = msg_send![screens, count];
            for i in 0..count {
                let screen: *mut AnyObject = msg_send![screens, objectAtIndex: i];
                let f: NSRect = msg_send![screen, frame];
                if mouse.x >= f.origin.x
                    && mouse.x <= f.origin.x + f.size.width
                    && mouse.y >= f.origin.y
                    && mouse.y <= f.origin.y + f.size.height
                {
                    return screen;
                }
            }
        }
        msg_send![class!(NSScreen), mainScreen]
    }

    /// Rounds a coordinate to the screen's pixel grid so the capsule edge stays crisp.
    pub(super) unsafe fn snap(screen: *mut AnyObject, v: f64) -> f64 {
        let scale: f64 = if screen.is_null() {
            2.0
        } else {
            msg_send![screen, backingScaleFactor]
        };
        let scale = if scale > 0.0 { scale } else { 2.0 };
        (v * scale).round() / scale
    }

    /// Frame (AppKit coordinates, origin bottom-left) of a pill centred in the usable area of
    /// `screen` – horizontally centred, just above the Dock or just below the menu bar.
    pub(super) unsafe fn pill_frame(
        screen: *mut AnyObject,
        width: f64,
        height: f64,
        bottom: bool,
    ) -> Option<NSRect> {
        if screen.is_null() {
            return None;
        }
        let area: NSRect = msg_send![screen, visibleFrame];
        let width = width.min(area.size.width - 24.0).max(height);
        let x = snap(screen, area.origin.x + (area.size.width - width) * 0.5);
        let y = if bottom {
            snap(screen, area.origin.y + super::PILL_BOTTOM_MARGIN)
        } else {
            snap(
                screen,
                area.origin.y + area.size.height - height - super::PILL_TOP_MARGIN,
            )
        };
        Some(NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)))
    }

    /// Runs `f` inside an `NSAnimationContext` group so `animator` changes glide.
    pub(super) unsafe fn animate(duration: f64, curve: &str, f: impl FnOnce()) {
        let ctx_class = class!(NSAnimationContext);
        let _: () = msg_send![ctx_class, beginGrouping];
        let ctx: *mut AnyObject = msg_send![ctx_class, currentContext];
        if !ctx.is_null() {
            let _: () = msg_send![ctx, setDuration: duration];
            if let Some(timing) = AnyClass::get("CAMediaTimingFunction") {
                let name = NSString::from_str(curve);
                let function: *mut AnyObject = msg_send![timing, functionWithName: &*name];
                if !function.is_null() {
                    let _: () = msg_send![ctx, setTimingFunction: function];
                }
            }
        }
        f();
        let _: () = msg_send![ctx_class, endGrouping];
    }
}

#[cfg(windows)]
mod win {
    use super::PillScreen;
    use raw_window_handle::RawWindowHandle;
    use velt::prelude::WindowHandle;
    use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateRoundRectRgn, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, SetWindowRgn,
        MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE,
    };

    pub(super) fn hwnd(handle: WindowHandle) -> Option<HWND> {
        match handle.raw_window_handle()? {
            RawWindowHandle::Win32(w) => Some(w.hwnd.get() as HWND),
            _ => None,
        }
    }

    /// Centres the pill on its monitor's work area (above the taskbar or below the top edge),
    /// sized in physical pixels for the window's DPI, with a matching rounded region.
    pub(super) fn place(hwnd: HWND, width: f32, height: f32, bottom: bool, screen: PillScreen) {
        unsafe {
            let monitor = match screen {
                PillScreen::Pointer => {
                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
                }
                PillScreen::Current => MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
            };
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return;
            }
            let work: RECT = info.rcWork;
            let dpi = GetDpiForWindow(hwnd);
            let scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
            let w = (width * scale).round() as i32;
            let h = (height * scale).round() as i32;
            let x = work.left + ((work.right - work.left) - w) / 2;
            let y = if bottom {
                work.bottom - h - (super::PILL_BOTTOM_MARGIN as f32 * scale).round() as i32
            } else {
                work.top + (super::PILL_TOP_MARGIN as f32 * scale).round() as i32
            };
            SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
            let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, h, h);
            if rgn != 0 {
                SetWindowRgn(hwnd, rgn, 1);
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
