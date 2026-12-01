//! No backend: every call reports that the layer is unsupported.

use std::path::Path;
use std::sync::Arc;

use crate::layer::{DesktopError, DesktopLayer, DesktopResult};
use crate::model::Point;

pub(crate) fn open(_owner: &str, _journal_path: &Path) -> DesktopResult<Arc<dyn DesktopLayer>> {
    Err(DesktopError::Unsupported)
}

pub(crate) fn recover_from(_journal_path: &Path) -> DesktopResult<usize> {
    Err(DesktopError::Unsupported)
}

pub(crate) fn item_position(_item_id: &str) -> DesktopResult<Option<Point>> {
    Err(DesktopError::Unsupported)
}

pub(crate) fn selection_count() -> DesktopResult<usize> {
    Err(DesktopError::Unsupported)
}

pub(crate) fn selected_items() -> DesktopResult<Vec<String>> {
    Err(DesktopError::Unsupported)
}

pub(crate) fn icon_png_standalone(_id: &str, _size: u32) -> DesktopResult<Vec<u8>> {
    Err(DesktopError::Unsupported)
}

pub(crate) fn thumbnail_png_standalone(_id: &str, _size: u32) -> DesktopResult<Vec<u8>> {
    Err(DesktopError::Unsupported)
}

pub(crate) fn icons_visible() -> DesktopResult<bool> {
    Err(DesktopError::Unsupported)
}

pub(crate) fn nudge_timing(_item_id: &str, _rounds: usize) -> DesktopResult<std::time::Duration> {
    Err(DesktopError::Unsupported)
}

pub(crate) fn folder_at(_screen: crate::model::Point) -> DesktopResult<Option<String>> {
    Ok(None)
}

pub(crate) fn item_at(_screen: crate::model::Point) -> DesktopResult<Option<String>> {
    Ok(None)
}

pub(crate) fn desktop_folders() -> Vec<std::path::PathBuf> {
    Vec::new()
}

pub(crate) fn desktop_icon_size() -> DesktopResult<u32> {
    icons_visible().map(|_| 48)
}

pub(crate) fn icon_label_font() -> Option<(String, f32)> {
    None
}
