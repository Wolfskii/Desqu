//! The desktop as Explorer exposes it: the folder view (listing, positions), the list-view control
//! (parking), icons and the folders on disk. Everything here must run on a COM STA thread.

use std::path::PathBuf;

use windows::core::{w, Interface, BOOL, GUID, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    ScreenToClient, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, IServiceProvider, CLSCTX_ALL};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::Storage::FileSystem::{
    GetFileAttributesW, SetFileAttributesW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_FLAGS_AND_ATTRIBUTES,
    INVALID_FILE_ATTRIBUTES,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::Shell::{
    SHChangeNotify, SHCNE_ATTRIBUTES, SHCNE_CREATE, SHCNE_DELETE, SHCNE_MKDIR, SHCNE_RMDIR, SHCNF_FLUSHNOWAIT, SHCNF_PATHW,
};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_PublicDesktop, IFolderView2, IShellBrowser, IShellItem, IShellItemArray, IShellItemImageFactory,
    IShellWindows, SHCreateItemFromIDList, SHCreateItemFromParsingName, SHGetKnownFolderPath, ShellWindows,
    KF_FLAG_DEFAULT, SIGDN, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY, SIIGBF, SIIGBF_ICONONLY, SVGIO_ALLVIEW, SVGIO_SELECTION,
    SWC_DESKTOP, SWFO_NEEDDISPATCH, FOLDERVIEWMODE, SHFILEINFOW, SHGetFileInfoW, SHGetImageList, SHGFI_ICON, SHGFI_OVERLAYINDEX,
    SHGFI_SYSICONINDEX, SHIL_EXTRALARGE, SHIL_JUMBO, SIIGBF_THUMBNAILONLY,
};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, DI_NORMAL, HICON};
use windows::Win32::Graphics::Gdi::{CreateDIBSection, SelectObject};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GetParent, IsWindowVisible, SendMessageTimeoutW, SMTO_ABORTIFHUNG,
    SMTO_NORMAL,
};

use crate::layer::{DesktopError, DesktopResult};
use crate::model::Point;

/// `LVM_SETITEMPOSITION`: x and y are packed as signed 16-bit values in `lParam`, so the message
/// carries no pointer and works across processes.
const LVM_SETITEMPOSITION: u32 = 0x1000 + 15;
const WM_COMMAND: u32 = 0x0111;
/// The command Explorer's own "View, Show desktop icons" sends to `SHELLDLL_DefView`.
const CMD_TOGGLE_DESKTOP_ICONS: usize = 0x7402;
/// `SID_STopLevelBrowser`
const SID_TOP_LEVEL_BROWSER: GUID = GUID::from_u128(0x4c96be40_915c_11cf_99d3_00aa004ae837);

pub(super) fn native(op: &'static str, e: windows::core::Error) -> DesktopError {
    DesktopError::Native { op, message: e.to_string() }
}

fn view_error(e: windows::core::Error) -> DesktopError {
    DesktopError::ViewUnavailable(e.to_string())
}

pub(super) struct RawItem {
    pub index: i32,
    /// Absolute parsing name (file path or `::{CLSID}`).
    pub id: String,
    pub name: String,
    pub pos: Point,
}

/// The desktop's `IFolderView2`, found fresh each time so an Explorer restart is harmless.
pub(super) unsafe fn desktop_view() -> DesktopResult<IFolderView2> {
    let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).map_err(view_error)?;
    let mut hwnd = 0i32;
    let dispatch = windows
        .FindWindowSW(&VARIANT::from(0i32), &VARIANT::default(), SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)
        .map_err(view_error)?;
    let provider: IServiceProvider = dispatch.cast().map_err(view_error)?;
    let browser: IShellBrowser = provider.QueryService(&SID_TOP_LEVEL_BROWSER).map_err(view_error)?;
    let view = browser.QueryActiveShellView().map_err(view_error)?;
    view.cast::<IFolderView2>().map_err(view_error)
}

/// Whether Windows is set to show hidden files and folders (then the hidden attribute hides nothing).
pub(super) fn show_hidden_files() -> bool {
    let mut value = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: plain registry read into a local.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
            w!("Hidden"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    // 1 = show hidden files, 2 = do not.
    status.is_ok() && value == 1
}

/// Whether the file or folder has the hidden attribute; `None` when it does not exist.
pub(super) fn is_hidden_attribute(path: &str) -> Option<bool> {
    // SAFETY: plain file system query on a string that outlives the call.
    let attrs = unsafe { GetFileAttributesW(&windows::core::HSTRING::from(path)) };
    (attrs != INVALID_FILE_ATTRIBUTES).then_some(attrs & FILE_ATTRIBUTE_HIDDEN.0 != 0)
}

/// Sets or clears the hidden attribute and tells the shell, so the desktop follows at once. Other
/// attributes are kept. The file's contents, name and place are never touched.
///
/// An attribute-change notice alone takes the desktop 1-1.5 s to act on. Saying the item went away
/// (or came back) takes it about 20 ms and keeps the icon's position; measured with a temporary
/// file and folder. The attribute notice is still sent, for views that only look at that.
pub(super) fn set_hidden_attribute(path: &str, hidden: bool) -> DesktopResult<()> {
    let wide = windows::core::HSTRING::from(path);
    // SAFETY: plain file system calls on a string that outlives them.
    unsafe {
        let attrs = GetFileAttributesW(&wide);
        if attrs == INVALID_FILE_ATTRIBUTES {
            return Err(DesktopError::NotFound(path.to_string()));
        }
        let next = if hidden { attrs | FILE_ATTRIBUTE_HIDDEN.0 } else { attrs & !FILE_ATTRIBUTE_HIDDEN.0 };
        if next != attrs {
            SetFileAttributesW(&wide, FILE_FLAGS_AND_ATTRIBUTES(next)).map_err(|e| native("SetFileAttributes", e))?;
        }
        let folder = attrs & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
        let event = match (hidden, folder) {
            (true, false) => SHCNE_DELETE,
            (true, true) => SHCNE_RMDIR,
            (false, false) => SHCNE_CREATE,
            (false, true) => SHCNE_MKDIR,
        };
        // FLUSHNOWAIT: delivered now, without waiting on Explorer (which may itself be waiting on
        // us, when the drop comes from its own drag).
        SHChangeNotify(event, SHCNF_PATHW | SHCNF_FLUSHNOWAIT, Some(wide.as_ptr().cast()), None);
        SHChangeNotify(SHCNE_ATTRIBUTES, SHCNF_PATHW | SHCNF_FLUSHNOWAIT, Some(wide.as_ptr().cast()), None);
    }
    Ok(())
}

/// What the desktop labels the file (extensions of known types are hidden). Needs a COM thread.
pub(super) unsafe fn display_name_of(path: &str) -> String {
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    match SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide.as_ptr()), None) {
        Ok(item) => display_name(&item, SIGDN_NORMALDISPLAY),
        Err(_) => String::new(),
    }
}

unsafe fn display_name(item: &IShellItem, kind: SIGDN) -> String {
    match item.GetDisplayName(kind) {
        Ok(name) => {
            let s = name.to_string().unwrap_or_default();
            CoTaskMemFree(Some(name.0 as *const _));
            s
        }
        Err(_) => String::new(),
    }
}

/// The ids (absolute parsing names) of the items selected in the desktop view right now.
pub(super) unsafe fn selected_ids(view: &IFolderView2) -> DesktopResult<Vec<String>> {
    // Nothing selected is an error ("element not found") rather than an empty array.
    let array: IShellItemArray = match view.GetSelection(false) {
        Ok(array) => array,
        Err(e) if e.code().0 as u32 == 0x8007_0490 => return Ok(Vec::new()),
        Err(e) => return Err(native("GetSelection", e)),
    };
    let count = array.GetCount().map_err(|e| native("GetCount", e))?;
    let mut ids = Vec::with_capacity(count as usize);
    for i in 0..count {
        let item = array.GetItemAt(i).map_err(|e| native("GetItemAt", e))?;
        let id = display_name(&item, SIGDN_DESKTOPABSOLUTEPARSING);
        if !id.is_empty() {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// How many items are selected in the desktop view right now.
pub(super) unsafe fn selection_count(view: &IFolderView2) -> DesktopResult<usize> {
    view.ItemCount(SVGIO_SELECTION).map(|n| n.max(0) as usize).map_err(|e| native("ItemCount", e))
}

pub(super) unsafe fn list(view: &IFolderView2) -> DesktopResult<Vec<RawItem>> {
    let count = view.ItemCount(SVGIO_ALLVIEW).map_err(|e| native("ItemCount", e))?;
    let mut items = Vec::with_capacity(count.max(0) as usize);
    for index in 0..count {
        let pidl = view.Item(index).map_err(|e| native("Item", e))?;
        let item = SHCreateItemFromIDList::<IShellItem>(pidl as *const ITEMIDLIST);
        let pos = view.GetItemPosition(pidl).unwrap_or_default();
        CoTaskMemFree(Some(pidl as *const _));
        let Ok(item) = item else { continue };
        let id = display_name(&item, SIGDN_DESKTOPABSOLUTEPARSING);
        if id.is_empty() {
            continue;
        }
        items.push(RawItem {
            index,
            id,
            name: display_name(&item, SIGDN_NORMALDISPLAY),
            pos: Point { x: pos.x, y: pos.y },
        });
    }
    Ok(items)
}

/// The control that holds the icons. On some builds `SHELLDLL_DefView` lives in `Progman`, on
/// others in a `WorkerW`, so look at every top-level window.
pub(super) unsafe fn listview() -> DesktopResult<HWND> {
    struct Found(Option<HWND>);
    unsafe extern "system" fn visit(hwnd: HWND, l: LPARAM) -> BOOL {
        let found = &mut *(l.0 as *mut Found);
        if let Ok(defview) = FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), PCWSTR::null()) {
            if let Ok(lv) = FindWindowExW(Some(defview), None, w!("SysListView32"), PCWSTR::null()) {
                found.0 = Some(lv);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut found = Found(None);
    let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut Found as isize));
    found.0.ok_or_else(|| DesktopError::ViewUnavailable("the desktop icon list was not found".into()))
}

/// Whether the desktop's icon layer is showing.
pub(super) unsafe fn icons_visible() -> DesktopResult<bool> {
    Ok(IsWindowVisible(listview()?).as_bool())
}

/// Switches the desktop's icon layer off or on, like "View, Show desktop icons" does, and waits
/// until the list view has followed. Explorer remembers the setting itself. Returns whether the
/// state changed (`false` when it already was as asked).
pub(super) unsafe fn set_icons_hidden(hidden: bool) -> DesktopResult<bool> {
    let lv = listview()?;
    if IsWindowVisible(lv).as_bool() != hidden {
        return Ok(false);
    }
    let target = GetParent(lv).map_err(|e| native("GetParent", e))?;
    let mut result = 0usize;
    let sent = SendMessageTimeoutW(
        target,
        WM_COMMAND,
        WPARAM(CMD_TOGGLE_DESKTOP_ICONS),
        LPARAM(0),
        SMTO_ABORTIFHUNG,
        2000,
        Some(&mut result),
    );
    if sent.0 == 0 {
        return Err(DesktopError::Native { op: "toggle desktop icons", message: "Explorer did not respond".into() });
    }
    for _ in 0..20 {
        if IsWindowVisible(lv).as_bool() != hidden {
            return Ok(true);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Err(DesktopError::Native { op: "toggle desktop icons", message: "the desktop icons did not change".into() })
}

/// A point in screen pixels as the desktop list view's client coordinates (what item positions use).
pub(super) unsafe fn screen_to_client(lv: HWND, p: Point) -> Point {
    let mut pt = windows::Win32::Foundation::POINT { x: p.x, y: p.y };
    let _ = ScreenToClient(lv, &mut pt);
    Point { x: pt.x, y: pt.y }
}

/// The index of the icon at `p` (client coordinates of the list view), or `None` over empty space.
/// Worked out from the icon positions and the grid cell size the view reports through COM: a
/// list-view hit-test message would hand Explorer a pointer into this process, which crashes it.
pub(super) unsafe fn hit_item(view: &IFolderView2, items: &[RawItem], p: Point) -> Option<i32> {
    let mut cell = windows::Win32::Foundation::POINT::default();
    view.GetSpacing(&mut cell).ok()?;
    items
        .iter()
        .find(|r| p.x >= r.pos.x && p.x < r.pos.x + cell.x && p.y >= r.pos.y && p.y < r.pos.y + cell.y)
        .map(|r| r.index)
}

/// Moves one item (by its index in the view). Negative coordinates park it off-screen.
pub(super) unsafe fn set_position(lv: HWND, index: i32, p: Point) -> DesktopResult<()> {
    let pack = |v: i32| v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16 as u16 as u32;
    let lparam = LPARAM(((pack(p.y) << 16) | pack(p.x)) as isize);
    let mut result = 0usize;
    let sent = SendMessageTimeoutW(lv, LVM_SETITEMPOSITION, WPARAM(index as usize), lparam, SMTO_NORMAL, 2000, Some(&mut result));
    if sent.0 == 0 {
        return Err(DesktopError::Native { op: "LVM_SETITEMPOSITION", message: "Explorer did not respond".into() });
    }
    if result == 0 {
        return Err(DesktopError::Native { op: "LVM_SETITEMPOSITION", message: format!("item {index} was refused") });
    }
    Ok(())
}

pub(super) fn desktop_folders() -> Vec<PathBuf> {
    let mut folders = Vec::new();
    for id in [&FOLDERID_Desktop, &FOLDERID_PublicDesktop] {
        // SAFETY: the returned string is freed right after it is copied.
        unsafe {
            if let Ok(p) = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) {
                if let Ok(s) = p.to_string() {
                    folders.push(PathBuf::from(s));
                }
                CoTaskMemFree(Some(p.0 as *const _));
            }
        }
    }
    folders
}

/// The item's icon as a PNG (`size` x `size`), with the overlay the desktop draws on it (the
/// shortcut arrow, a sync status).
pub(super) unsafe fn icon_png(id: &str, size: u32) -> DesktopResult<Vec<u8>> {
    let (width, height, mut pixels) = shell_image(id, size, SIIGBF_ICONONLY)?;
    if width == height {
        // An icon with no big picture (a web shortcut's favicon) comes at big sizes as a thin frame
        // with the small picture in a corner; the desktop fills the frame with it, scaled up.
        if width > 48 && is_framed_small_icon(&pixels, width) {
            if let Ok((small_w, small_h, small)) = shell_image(id, 48, SIIGBF_ICONONLY) {
                if small_w == small_h {
                    fill_frame(&mut pixels, width, &small, small_w);
                }
            }
        }
        if let Some(overlay) = overlay_pixels(id, width) {
            over(&mut pixels, &overlay);
        }
    }
    encode_png(width, height, &pixels)
}

/// What Explorer shows for the item at that size: a picture of the contents for images, videos,
/// documents and the like, the icon (with its overlay) for the rest. Not square for a picture that is not.
pub(super) unsafe fn thumbnail_png(id: &str, size: u32) -> DesktopResult<Vec<u8>> {
    // Only a real picture of the contents: asking for "whatever Explorer shows" gives some items (web
    // shortcuts) a copy of their icon with no transparency, drawn as a dark square.
    match shell_image(id, size, SIIGBF_THUMBNAILONLY) {
        Ok((width, height, pixels)) => encode_png(width, height, &pixels),
        Err(_) => icon_png(id, size),
    }
}

/// The desktop's icon size in pixels at 100 % scale, as its View menu sets it (32 small, 48 medium,
/// 96 large, or anything Ctrl+wheel chose).
pub(super) unsafe fn desktop_icon_size() -> DesktopResult<u32> {
    let view = desktop_view()?;
    let mut mode = FOLDERVIEWMODE::default();
    let mut size = 0i32;
    view.GetViewModeAndIconSize(&mut mode, &mut size).map_err(|e| native("GetViewModeAndIconSize", e))?;
    Ok(size.clamp(16, 256) as u32)
}

/// The overlay Explorer draws on the item (the shortcut arrow, a sync status) as straight RGBA
/// pixels of `size` x `size`, or `None` when it has none.
unsafe fn overlay_pixels(id: &str, size: u32) -> Option<Vec<u8>> {
    let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
    let mut info = SHFILEINFOW::default();
    let found = SHGetFileInfoW(
        PCWSTR(wide.as_ptr()),
        FILE_FLAGS_AND_ATTRIBUTES(0),
        Some(&mut info),
        std::mem::size_of::<SHFILEINFOW>() as u32,
        SHGFI_ICON | SHGFI_OVERLAYINDEX | SHGFI_SYSICONINDEX,
    );
    if !info.hIcon.is_invalid() {
        let _ = DestroyIcon(info.hIcon);
    }
    // The overlay's 1-based index is in the top byte.
    let overlay = (info.iIcon >> 24) & 0xff;
    if found == 0 || overlay == 0 {
        return None;
    }
    let draw = |list_kind: u32, at: u32| -> Option<Vec<u8>> {
        let list: IImageList = SHGetImageList(list_kind as i32).ok()?;
        let image = list.GetOverlayImage(overlay).ok()?;
        let icon = list.GetIcon(image, ILD_TRANSPARENT.0).ok()?;
        let pixels = icon_to_pixels(icon, at as i32);
        let _ = DestroyIcon(icon);
        pixels
    };
    if size <= 48 {
        return draw(SHIL_EXTRALARGE, size);
    }
    // On big icons the desktop keeps the arrow at about a quarter of the icon's width, in the
    // bottom-left corner, instead of growing it with the icon.
    let probe = draw(SHIL_EXTRALARGE, 48)?;
    let drawn_width = opaque_width(&probe, 48).max(1);
    let canvas = (size as f32 * 0.25 * 48.0 / drawn_width as f32).round().clamp(8.0, size as f32) as u32;
    let small = draw(if canvas > 48 { SHIL_JUMBO } else { SHIL_EXTRALARGE }, canvas)?;
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..canvas {
        let from = (y * canvas * 4) as usize;
        let to = (((size - canvas + y) * size) * 4) as usize;
        out[to..to + (canvas * 4) as usize].copy_from_slice(&small[from..from + (canvas * 4) as usize]);
    }
    Some(out)
}

/// How many columns of a `size` x `size` RGBA picture have anything drawn in them (first to last).
fn opaque_width(pixels: &[u8], size: u32) -> u32 {
    let (mut first, mut last) = (u32::MAX, 0);
    for y in 0..size {
        for x in 0..size {
            if pixels[((y * size + x) * 4 + 3) as usize] > 8 {
                first = first.min(x);
                last = last.max(x);
            }
        }
    }
    if first == u32::MAX { 0 } else { last - first + 1 }
}

/// The shell's frame for an icon too small for the size asked: a faint line along every edge, so
/// all four corners are faintly drawn (a real icon leaves its corners empty or paints them fully).
fn is_framed_small_icon(pixels: &[u8], size: u32) -> bool {
    let alpha = |x: u32, y: u32| pixels[((y * size + x) * 4 + 3) as usize];
    let last = size - 1;
    [(0, 0), (last, 0), (0, last), (last, last)].iter().all(|&(x, y)| (1..=120).contains(&alpha(x, y)))
}

/// Keeps the frame of a `size` picture and fills its inside with `small` (`small_size` square)
/// scaled up, as the desktop draws an icon that has no big picture.
fn fill_frame(frame: &mut [u8], size: u32, small: &[u8], small_size: u32) {
    // Clear what is inside the frame line (the small picture the shell put in a corner).
    let line = 2;
    for y in line..size - line {
        for x in line..size - line {
            let i = ((y * size + x) * 4) as usize;
            frame[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
        }
    }
    let margin = line + (size as f32 * 0.04).round() as u32;
    let inner = size - 2 * margin;
    let scaled = resize(small, small_size, inner);
    let mut layer = vec![0u8; (size * size * 4) as usize];
    for y in 0..inner {
        let from = (y * inner * 4) as usize;
        let to = (((margin + y) * size + margin) * 4) as usize;
        layer[to..to + (inner * 4) as usize].copy_from_slice(&scaled[from..from + (inner * 4) as usize]);
    }
    over(frame, &layer);
}

/// Bilinear resize of a square straight-RGBA picture (blended with premultiplied alpha, so
/// transparent pixels do not darken the edges).
fn resize(pixels: &[u8], from: u32, to: u32) -> Vec<u8> {
    let mut out = vec![0u8; (to * to * 4) as usize];
    let scale = from as f32 / to as f32;
    let at = |x: u32, y: u32| {
        let i = ((y.min(from - 1) * from + x.min(from - 1)) * 4) as usize;
        let a = f32::from(pixels[i + 3]) / 255.0;
        [f32::from(pixels[i]) * a, f32::from(pixels[i + 1]) * a, f32::from(pixels[i + 2]) * a, a]
    };
    for y in 0..to {
        for x in 0..to {
            let sx = ((x as f32 + 0.5) * scale - 0.5).max(0.0);
            let sy = ((y as f32 + 0.5) * scale - 0.5).max(0.0);
            let (x0, y0) = (sx.floor() as u32, sy.floor() as u32);
            let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
            let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
            let mut px = [0f32; 4];
            for k in 0..4 {
                px[k] = (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy;
            }
            let i = ((y * to + x) * 4) as usize;
            let alpha = px[3];
            for k in 0..3 {
                out[i + k] = if alpha > 0.0 { (px[k] / alpha).round().clamp(0.0, 255.0) as u8 } else { 0 };
            }
            out[i + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

/// Draws an icon into a transparent `size` x `size` bitmap and returns straight RGBA pixels.
unsafe fn icon_to_pixels(icon: HICON, size: i32) -> Option<Vec<u8>> {
    let header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let hdc = CreateCompatibleDC(None);
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let Ok(bitmap) = CreateDIBSection(Some(hdc), &header, DIB_RGB_COLORS, &mut bits, None, 0) else {
        let _ = DeleteDC(hdc);
        return None;
    };
    let old = SelectObject(hdc, HGDIOBJ(bitmap.0));
    let drawn = DrawIconEx(hdc, 0, 0, icon, size, size, 0, None, DI_NORMAL).is_ok();
    let len = (size * size * 4) as usize;
    let mut pixels = std::slice::from_raw_parts(bits as *const u8, len).to_vec();
    SelectObject(hdc, old);
    let _ = DeleteObject(HGDIOBJ(bitmap.0));
    let _ = DeleteDC(hdc);
    if !drawn {
        return None;
    }
    // BGRA, premultiplied -> RGBA, straight.
    for px in pixels.chunks_exact_mut(4) {
        px.swap(0, 2);
        let a = u32::from(px[3]);
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some(pixels)
}

/// Puts `top` over `base` (both straight RGBA of the same size).
fn over(base: &mut [u8], top: &[u8]) {
    for (b, t) in base.chunks_exact_mut(4).zip(top.chunks_exact(4)) {
        let ta = f32::from(t[3]) / 255.0;
        if ta <= 0.0 {
            continue;
        }
        let ba = f32::from(b[3]) / 255.0;
        let oa = ta + ba * (1.0 - ta);
        for i in 0..3 {
            let c = (f32::from(t[i]) * ta + f32::from(b[i]) * ba * (1.0 - ta)) / oa;
            b[i] = c.round().clamp(0.0, 255.0) as u8;
        }
        b[3] = (oa * 255.0).round() as u8;
    }
}

/// The item's picture from the shell as straight RGBA: width, height, pixels.
unsafe fn shell_image(id: &str, size: u32, flags: SIIGBF) -> DesktopResult<(u32, u32, Vec<u8>)> {
    let wide: Vec<u16> = id.encode_utf16().chain(Some(0)).collect();
    let item: IShellItem =
        SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).map_err(|_| DesktopError::NotFound(id.to_string()))?;
    let factory: IShellItemImageFactory = item.cast().map_err(|e| native("IShellItemImageFactory", e))?;
    let size = size.clamp(16, 256) as i32;
    let hbitmap = factory
        .GetImage(SIZE { cx: size, cy: size }, flags)
        .map_err(|e| native("GetImage", e))?;

    let mut bitmap = BITMAP::default();
    GetObjectW(
        HGDIOBJ(hbitmap.0),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bitmap as *mut BITMAP as *mut _),
    );
    let (width, height) = (bitmap.bmWidth.max(1), bitmap.bmHeight.max(1));
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let hdc = CreateCompatibleDC(None);
    let lines = GetDIBits(hdc, hbitmap, 0, height as u32, Some(pixels.as_mut_ptr().cast()), &mut header, DIB_RGB_COLORS);
    let _ = DeleteDC(hdc);
    let _ = DeleteObject(HGDIOBJ(hbitmap.0));
    if lines == 0 {
        return Err(DesktopError::Native { op: "GetDIBits", message: "no pixels returned".into() });
    }
    // Some thumbnails come with no alpha at all (every alpha byte 0): they are fully opaque pictures.
    let opaque = pixels.chunks_exact(4).all(|px| px[3] == 0);
    for px in pixels.chunks_exact_mut(4) {
        px.swap(0, 2); // BGRA -> RGBA
        if opaque {
            px[3] = 255;
        }
    }
    Ok((width as u32, height as u32, pixels))
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> DesktopResult<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| DesktopError::Native { op: "png", message: e.to_string() })?;
        writer
            .write_image_data(rgba)
            .map_err(|e| DesktopError::Native { op: "png", message: e.to_string() })?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_framed_small_icon_is_told_from_a_real_one_and_its_frame_is_filled() {
        let size = 8;
        let mut framed = vec![0u8; (size * size * 4) as usize];
        for y in 0..size {
            for x in 0..size {
                if x == 0 || y == 0 || x == size - 1 || y == size - 1 {
                    framed[((y * size + x) * 4 + 3) as usize] = 40;
                }
            }
        }
        assert!(is_framed_small_icon(&framed, size));
        let real = vec![0u8; (size * size * 4) as usize];
        assert!(!is_framed_small_icon(&real, size), "empty corners: a real icon");
        let opaque = vec![255u8; (size * size * 4) as usize];
        assert!(!is_framed_small_icon(&opaque, size), "painted corners: a real icon");

        let small = vec![255u8; 2 * 2 * 4];
        fill_frame(&mut framed, size, &small, 2);
        assert_eq!(framed[((4 * size + 4) * 4 + 3) as usize], 255, "the middle is the scaled-up picture");
        assert_eq!(framed[3], 40, "the frame line stays");
    }

    #[test]
    fn resizing_keeps_a_solid_colour_solid() {
        let red: Vec<u8> = [255u8, 0, 0, 255].repeat(4);
        let big = resize(&red, 2, 5);
        assert!(big.chunks_exact(4).all(|p| p == [255, 0, 0, 255]));
    }

    #[test]
    fn png_encoding_produces_a_valid_png() {
        let rgba = vec![255u8; 4 * 4 * 4];
        let png = encode_png(4, 4, &rgba).unwrap();
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    }
}
