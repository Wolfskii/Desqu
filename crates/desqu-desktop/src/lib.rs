//! Shared desktop-icon layer for Vials and Workspaces.
//!
//! It lists what the desktop shows, extracts icons, and hides items either by *parking* them
//! off-screen (and restoring them), journaling every change so a crash never loses an item's
//! position, or, where Windows no longer allows that, by switching the desktop's own icon layer off
//! so that an owner draws the icons itself ("surface" mode). See
//! `apps/vials/docs/desktop-research.md` for the measurements behind both.
//!
//! One layer exists per process, shared by every module through [`open`]; a named lock keeps two
//! *processes* (for example a standalone Vials and Desqu) from rearranging the desktop at once.

pub mod layer;
pub mod model;
#[cfg(windows)]
mod paste;
mod platform;

use std::path::Path;
use std::sync::Arc;

#[cfg(windows)]
pub use paste::{watch_cut_paste, CutPasteWatcher};
pub use layer::{ClaimSink, DesktopError, DesktopEvent, DesktopLayer, DesktopResult, EventSink, HideReport, Subscription};
pub use model::{
    classify, is_parked, plan_recovery, DesktopItem, ItemKind, Journal, ParkedItem, Point, RecoveryPlan,
    park_slot, FALLBACK_ORIGIN, PARK_POINT,
};

/// Connects `owner` (for example `"vials"`) to the process-wide layer, creating it if needed.
///
/// The first call decides where the journal lives (`journal_path`); later calls in the same process
/// share that layer and its journal. Creating the layer takes the cross-process lock
/// ([`DesktopError::OwnedElsewhere`] if another process has it) and first restores any items a
/// previous run left parked. Dropping the last handle restores everything.
pub fn open(owner: &str, journal_path: &Path) -> DesktopResult<Arc<dyn DesktopLayer>> {
    platform::open(owner, journal_path)
}

/// An item's icon as a PNG without opening the layer: read-only, no lock, hides nothing. Slow (about
/// 6 ms): call off the UI thread and cache.
pub fn icon_png(item_id: &str, size: u32) -> DesktopResult<Vec<u8>> {
    platform::icon_png_standalone(item_id, size)
}

/// What Explorer shows for an item as a PNG: a picture of the contents for images, videos and the
/// like, the icon for everything else. Not square when the picture is not. Same cost and rules as
/// [`icon_png`].
pub fn thumbnail_png(item_id: &str, size: u32) -> DesktopResult<Vec<u8>> {
    platform::thumbnail_png_standalone(item_id, size)
}

/// Restores items listed in another journal (for example a standalone app that crashed while
/// Desqu hosts the module now) and deletes it. Returns how many items were moved back.
pub fn recover_from(journal_path: &Path) -> DesktopResult<usize> {
    platform::recover_from(journal_path)
}

/// Diagnostics only: time `rounds` position writes of one item to where it already is.
#[doc(hidden)]
pub fn nudge_timing(item_id: &str, rounds: usize) -> DesktopResult<std::time::Duration> {
    platform::nudge_timing(item_id, rounds)
}

/// The desktop's icon size in pixels at 100 % scale, as its View menu (or Ctrl+wheel) set it. Read live.
pub fn desktop_icon_size() -> DesktopResult<u32> {
    platform::desktop_icon_size()
}

/// The font of the desktop's icon labels: family and height in pixels at 100 % scale.
pub fn icon_label_font() -> Option<(String, f32)> {
    platform::icon_label_font()
}

/// Whether the desktop shows its icons right now ("Show desktop icons" in the desktop's View menu).
pub fn icons_visible() -> DesktopResult<bool> {
    platform::icons_visible()
}

/// How many desktop items are selected right now (0 after a marquee over empty space). Read-only.
pub fn selection_count() -> DesktopResult<usize> {
    platform::selection_count()
}

/// The ids of the desktop items selected right now (empty after a box over empty space). Read-only.
pub fn selected_items() -> DesktopResult<Vec<String>> {
    platform::selected_items()
}

/// Where the desktop shows `item_id` right now, or `None` if it is not there. Read-only and takes
/// no lock, so it also works while another process owns the layer (for tests and diagnostics).
pub fn item_position(item_id: &str) -> DesktopResult<Option<Point>> {
    platform::item_position(item_id)
}

/// Diagnostics only: switches the desktop's icons off for a moment and reports what the shell still
/// answers. See the `surface_probe` example.
#[doc(hidden)]
#[cfg(windows)]
pub fn surface_probe() -> DesktopResult<(usize, usize, usize, bool)> {
    platform::surface_probe()
}

/// The id of the desktop folder under `screen` (screen pixels), or `None`. Read-only.
pub fn folder_at(screen: Point) -> DesktopResult<Option<String>> {
    platform::folder_at(screen)
}

/// The id of the desktop item under `screen` (screen pixels), or `None` over empty desktop. Read-only.
pub fn item_at(screen: Point) -> DesktopResult<Option<String>> {
    platform::item_at(screen)
}

/// The folders the desktop shows (the user's Desktop, then the Public Desktop), as paths. Read-only.
pub fn desktop_folders() -> Vec<std::path::PathBuf> {
    platform::desktop_folders()
}

#[cfg(all(test, windows))]
mod thumbnail_tests {
    #[test]
    fn a_picture_file_gets_a_png_back_from_the_shell() {
        let dir = std::env::temp_dir().join(format!("desqu-thumb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("red.png");
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 8, 4);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().unwrap().write_image_data(&[255, 0, 0, 255].repeat(32)).unwrap();
        }
        std::fs::write(&file, bytes).unwrap();
        let result = super::thumbnail_png(&file.to_string_lossy(), 64);
        let _ = std::fs::remove_dir_all(&dir);
        let png = result.expect("the shell returns a picture or the icon");
        assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
    }
}

#[cfg(all(test, windows))]
mod selection_tests {
    /// Reads the real desktop (nothing is changed): run by hand with `--ignored`.
    #[test]
    #[ignore = "reads the real desktop"]
    fn the_selection_of_the_desktop_can_be_read() {
        let selected = super::selected_items().expect("the desktop view answers");
        let count = super::selection_count().expect("the count answers");
        assert_eq!(selected.len(), count, "{selected:?}");
    }
}
