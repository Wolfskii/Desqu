//! The few Win32 calls the GPUI window needs. Native code stays in this file.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use vials_core::layout::MonitorRef;
use vials_core::model::PixelRect;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_BOTTOM, HWND_TOP, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOZORDER, SWP_NOMOVE, SWP_NOSIZE, ShowWindow, SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW,
};

pub fn hwnd(window: &gpui::Window) -> Option<HWND> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as *mut std::ffi::c_void)),
        _ => None,
    }
}

/// Every monitor in physical pixels, with its Windows name (`\.\DISPLAY2`), its id and DPI scale: what
/// the saved vials refer to.
pub fn monitors() -> Vec<MonitorRef> {
    let ids = monitor_ids();
    let mut out = monitors_by_name();
    for m in &mut out {
        m.id = ids.get(&m.name).cloned().unwrap_or_default();
    }
    out
}

/// Windows' monitor names (`\\.\DISPLAY2`) to the device path of the screen showing each: the path names
/// the screen and the port it is plugged into, so it does not change when Windows numbers the names anew.
fn monitor_ids() -> std::collections::HashMap<String, String> {
    use windows::Win32::Devices::Display::{
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig, DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
        DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        DISPLAYCONFIG_TARGET_DEVICE_NAME, QDC_ONLY_ACTIVE_PATHS,
    };
    use windows::Win32::Foundation::ERROR_SUCCESS;
    let text = |w: &[u16]| String::from_utf16_lossy(&w[..w.iter().position(|&c| c == 0).unwrap_or(w.len())]);
    let mut out = std::collections::HashMap::new();
    // SAFETY: buffers sized by GetDisplayConfigBufferSizes; every header is sized and typed for its struct.
    unsafe {
        // The setup can change between the size query and the query: then try again.
        let mut paths = Vec::new();
        for _ in 0..3 {
            let (mut n_paths, mut n_modes) = (0u32, 0u32);
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n_paths, &mut n_modes) != ERROR_SUCCESS {
                return out;
            }
            let mut p = vec![DISPLAYCONFIG_PATH_INFO::default(); n_paths as usize];
            let mut m = vec![DISPLAYCONFIG_MODE_INFO::default(); n_modes as usize];
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut n_paths, p.as_mut_ptr(), &mut n_modes, m.as_mut_ptr(), None) == ERROR_SUCCESS {
                p.truncate(n_paths as usize);
                paths = p;
                break;
            }
        }
        for path in &paths {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = path.sourceInfo.adapterId;
            source.header.id = path.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0 {
                continue;
            }
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            target.header.adapterId = path.targetInfo.adapterId;
            target.header.id = path.targetInfo.id;
            if DisplayConfigGetDeviceInfo(&mut target.header) != 0 {
                continue;
            }
            let id = text(&target.monitorDevicePath);
            if !id.is_empty() {
                out.entry(text(&source.viewGdiDeviceName)).or_insert(id);
            }
        }
    }
    out
}

fn monitors_by_name() -> Vec<MonitorRef> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the `&mut Vec` passed below and outlives the enumeration.
        let out = unsafe { &mut *(data.0 as *mut Vec<MonitorRef>) };
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: `info` is correctly sized and initialised.
        if unsafe { GetMonitorInfoW(m, &mut info as *mut _ as *mut MONITORINFO) }.as_bool() {
            let (mut dx, mut dy) = (96u32, 96u32);
            // SAFETY: plain out-parameters.
            let _ = unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
            let n = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
            let r = info.monitorInfo.rcMonitor;
            out.push(MonitorRef {
                name: String::from_utf16_lossy(&info.szDevice[..n]),
                id: String::new(),
                bounds: PixelRect { left: r.left, top: r.top, right: r.right, bottom: r.bottom },
                primary: info.monitorInfo.dwFlags & 1 != 0,
                scale: f64::from(dx) / 96.0,
            });
        }
        BOOL(1)
    }
    let mut out: Vec<MonitorRef> = Vec::new();
    // SAFETY: the callback only uses `data` during this call.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out
}

/// A vial window: a tool window (no Alt+Tab entry) that never takes focus, rounded like Windows 11's.
pub fn make_vial_window(hwnd: HWND) {
    // SAFETY: our own window; plain style and attribute writes.
    unsafe {
        leave_taskbar(hwnd, WS_EX_NOACTIVATE.0);
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const std::ffi::c_void,
            std::mem::size_of_val(&pref) as u32,
        );
    }
}

/// Where to put `hwnd` in the z-order so it is just above the other vials, and so below every other
/// app's window: the window to insert it after (`None`: there is no other vial, the very bottom).
/// Vials live at the bottom of the z-order; this keeps the one used last on top of them.
fn above_other_vials(hwnd: HWND) -> Option<HWND> {
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindow, GetWindowThreadProcessId, IsWindowVisible, GW_HWNDLAST, GW_HWNDPREV, WS_EX_TOPMOST};
    // SAFETY: read-only window queries; every handle comes from GetWindow.
    unsafe {
        let ours = GetCurrentProcessId();
        let mut highest: Option<HWND> = None;
        let mut at = GetWindow(hwnd, GW_HWNDLAST).ok();
        while let Some(w) = at {
            if IsWindowVisible(w).as_bool() && w != hwnd {
                let mut pid = 0u32;
                GetWindowThreadProcessId(w, Some(&mut pid));
                let topmost = GetWindowLongPtrW(w, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize != 0;
                if pid == ours {
                    if !topmost {
                        highest = Some(w);
                    }
                } else {
                    let mut class = [0u16; 32];
                    let len = GetClassNameW(w, &mut class) as usize;
                    let class = String::from_utf16_lossy(&class[..len]);
                    // The desktop itself lies among the vials; any other visible window is an app above them.
                    if class != "Progman" && class != "WorkerW" {
                        break;
                    }
                }
            }
            at = GetWindow(w, GW_HWNDPREV).ok();
        }
        let highest = highest?;
        Some(GetWindow(highest, GW_HWNDPREV).ok().unwrap_or(HWND_TOP))
    }
}

/// Puts the window at a physical-pixel rectangle on top of the other vials (still below every app's
/// window), without activating it: a vial being dragged, or the one used last.
pub fn place_above_vials(hwnd: HWND, rect: &PixelRect) {
    let after = above_other_vials(hwnd);
    // SAFETY: our own window.
    unsafe {
        match after {
            // Already right above the highest other vial.
            Some(a) if a == hwnd => {
                let _ = SetWindowPos(hwnd, None, rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE | SWP_NOZORDER);
            }
            Some(a) => {
                let _ = SetWindowPos(hwnd, Some(a), rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE);
            }
            None => {
                let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE);
            }
        }
    }
}

/// Moves or sizes the window without changing where it is in the z-order.
pub fn place_keeping_order(hwnd: HWND, rect: &PixelRect) {
    // SAFETY: our own window.
    unsafe {
        let _ = SetWindowPos(hwnd, None, rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE | SWP_NOZORDER);
    }
}

/// Puts the window at a physical-pixel rectangle, below every other window, without activating it.
pub fn place_at_bottom(hwnd: HWND, rect: &PixelRect) {
    // SAFETY: our own window.
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE);
    }
}

/// A popup: rounded like Windows 11's, no Alt+Tab entry.
pub fn make_popup(hwnd: HWND) {
    // SAFETY: our own window.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_TOOLWINDOW.0 as isize);
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const std::ffi::c_void,
            std::mem::size_of_val(&pref) as u32,
        );
    }
}

/// Puts the window at a physical-pixel rectangle, above every other window.
pub fn place_on_top(hwnd: HWND, rect: &PixelRect) {
    // SAFETY: our own window.
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), rect.left, rect.top, rect.width(), rect.height(), SWP_NOACTIVATE);
    }
}

/// Keeps a window out of screen shares, recordings and screenshots (it shows as nothing there), or lets it
/// be captured again. Needs Windows 10 version 2004; on older systems the call fails and nothing changes.
pub fn exclude_from_capture(hwnd: HWND, exclude: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};
    // SAFETY: our own window.
    unsafe {
        let _ = SetWindowDisplayAffinity(hwnd, if exclude { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE });
    }
}

/// Puts a window above everything (a peek) or back below everything, without taking the focus.
pub fn raise(hwnd: HWND, above: bool) {
    // SAFETY: our own window.
    unsafe {
        let _ = SetWindowPos(hwnd, Some(if above { HWND_TOPMOST } else { HWND_BOTTOM }), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
    }
}

/// Whether Esc is down right now.
pub fn escape_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
    // SAFETY: a plain key state query.
    unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) as u16 & 0x8000 != 0 }
}

/// Shows or hides a window without taking the focus.
pub fn set_visible(hwnd: HWND, visible: bool) {
    // SAFETY: our own window.
    unsafe {
        let _ = ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}

/// Whether the window is shown (it may still be covered by others).
pub fn is_visible(hwnd: HWND) -> bool {
    // SAFETY: a plain query about our own window.
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(hwnd) }.as_bool()
}

/// Where the pointer is, in physical screen pixels.
pub fn cursor_position() -> Option<(i32, i32)> {
    vials_platform::cursor_position()
}

/// Lets the window be activated (and so receive keys) while the user works in it.
pub fn take_keyboard(hwnd: HWND) {
    // SAFETY: our own window.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_NOACTIVATE.0 as isize));
    }
}

/// Puts an activated vial back under every app's window (activating raises a window), still above the
/// other vials. It stays the active window, so it keeps the keyboard.
pub fn keep_under_apps(hwnd: HWND) {
    if let Some(rect) = window_rect(hwnd) {
        place_above_vials(hwnd, &rect);
    }
}

/// [`keep_under_apps`] now and again a moment later: Windows finishes raising an activated window after the
/// click that did it, so the first call alone can be undone.
pub fn keep_under_apps_soon(hwnd: HWND) {
    keep_under_apps(hwnd);
    let raw = hwnd.0 as isize;
    std::thread::spawn(move || {
        for ms in [30u64, 70, 150, 300, 600] {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            keep_under_apps(HWND(raw as *mut std::ffi::c_void));
        }
    });
}

/// Back to a window that never takes focus, below every app's window but on top of the other vials
/// (it is the vial used last).
pub fn release_keyboard(hwnd: HWND) {
    // SAFETY: our own window.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_NOACTIVATE.0 as isize);
    }
    if let Some(rect) = window_rect(hwnd) {
        place_above_vials(hwnd, &rect);
    }
}

/// The window's current rectangle in physical pixels.
pub fn window_rect(hwnd: HWND) -> Option<PixelRect> {
    let mut r = RECT::default();
    // SAFETY: our own window and a valid out-pointer.
    unsafe { GetWindowRect(hwnd, &mut r) }.ok()?;
    Some(PixelRect { left: r.left, top: r.top, right: r.right, bottom: r.bottom })
}

/// [`window_rect`] for a handle kept as a plain number.
pub fn window_rect_of(raw: isize) -> Option<PixelRect> {
    window_rect(HWND(raw as *mut std::ffi::c_void))
}

/// Opens a file, folder or shortcut like a double click on the desktop. Explorer does it, in its own
/// process: calling the shell from here either re-enters GPUI's window procedure (ShellExecute runs a
/// message loop and aborts the program with "RefCell already borrowed") or, on a helper thread, can tear
/// down a COM apartment the shell is still using and crash a few seconds later.
pub fn open_path(path: &str) {
    if let Err(e) = std::process::Command::new("explorer.exe").arg(path).spawn() {
        eprintln!("could not open {path}: {e}");
    }
}

/// Gives a window the tool-window style and takes it off the taskbar and Task View. The taskbar only
/// re-reads a window's styles when it is shown, so the window is hidden and shown again (never activated).
fn leave_taskbar(hwnd: HWND, extra_style: u32) {
    // SAFETY: our own window.
    unsafe {
        let visible = ShowWindow(hwnd, SW_HIDE).as_bool();
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let ex = (ex | (WS_EX_TOOLWINDOW.0 | extra_style) as isize) & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
        if visible {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
}
