//! Vials. On its own a read-only viewer: it opens one window per vial of the real Vials config, in the
//! same place, with the same items and icons, but never writes the config or hides anything.
//!   vials [--config <path to config.json>] [--live]
//! With `--live` it also owns the desktop: items in a vial are hidden on the desktop (put back on
//! exit, or from the journal after a crash), vials can be edited (drop, drag out, rename, sort,
//! paste, new, delete), new desktop files are sorted into vials by the rules, and a moved vial
//! saves its place.

// A program with no console: started from the desktop menu, the tray or a sign-in it must not open a terminal.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod boxart;
mod field;
mod liquid;
mod desktops;
mod menu;
mod rules_window;
mod settings;
mod theme;
mod view;
mod win;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use gpui::{
    point, px, size, AnyWindowHandle, App, AppContext, Application, Bounds, Entity, WindowBounds,
    WindowOptions,
};
use vials_core::gesture;
use vials_core::layout::{self, MonitorRef};
use vials_core::model::{Vial, VialsConfig};

use desqu_native_shell::{tray, Identity};
use engine::Engine;
use menu::MenuEntry;
use view::{bump, Live, Placement, Revision, ViewInit, VialView};
use vials_platform::{MouseEvent, MouseWatcher};

/// Who this app is to Windows (names of its mutex, tray window and startup entry are derived from it).
pub const ID: Identity = Identity { name: "Vials", key: "VialsApp" };
/// Where the update manifest lives. Not published yet for this build: until it is, a check says it
/// could not reach one.
pub const MANIFEST_URL: &str = "https://wolfskii.github.io/Desqu/feeds/vials/latest.json";
/// The tray menu: the order is what `Event::Menu(index)` refers to.
/// The last left press on the desktop, and once known whether it was on an icon.
type Press = Option<((i32, i32), Option<bool>)>;

const TRAY_MENU: [&str; 3] = ["New vial", "Settings", "Quit Vials"];

fn config_path() -> PathBuf {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--config" {
            if let Some(p) = args.next() {
                return PathBuf::from(p);
            }
        }
    }
    let appdata = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
    appdata.join("io.github.wolfskii.vials").join("config.json")
}

/// What opening a vial window needs.
#[derive(Clone)]
struct Shell {
    monitors: Vec<MonitorRef>,
    engine: Option<Arc<Engine>>,
    revision: Entity<Revision>,
    /// The look of the read-only viewer (it has no engine to ask).
    theme: vials_core::model::VialTheme,
    tint: u8,
}

type Windows = Rc<RefCell<HashMap<String, AnyWindowHandle>>>;

impl Shell {
    fn open_vial(&self, cx: &mut App, vial: &Vial) -> Option<AnyWindowHandle> {
        let monitor = layout::pick_monitor(vial.monitor.as_deref(), &self.monitors)?;
        let rect = layout::resolve(&vial.rect, &monitor.bounds);
        let height = layout::window_height(rect.height(), vial.collapsed, monitor.scale).max(1);
        let collapsed_height = layout::window_height(rect.height(), true, monitor.scale).max(1);
        let mut placed = rect;
        placed.bottom = placed.top + height;
        let (name, items, collapsed) = (vial.name.clone(), vial.items.clone(), vial.collapsed);
        let live = self.engine.as_ref().map(|e| Live { engine: Arc::clone(e), revision: self.revision.clone(), vial_id: vial.id.clone() });
        let title = name.clone();
        let look = match &self.engine {
            Some(e) => e.look_for(&vial.id),
            None => theme::Theme::of(self.theme, self.tint),
        };

        // The size here is a placeholder: the exact physical rectangle is applied right after.
        let handle = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.), px(0.)), size(px(300.), px(200.))))),
                    titlebar: Some(gpui::TitlebarOptions { title: Some(title.into()), appears_transparent: true, ..Default::default() }),
                    focus: false,
                    is_resizable: true,
                    window_background: look.material,
                    ..Default::default()
                },
                move |window, cx| {
                    cx.new(|cx| VialView::new(window, ViewInit { name, ids: items, collapsed, placement: Placement { rect, collapsed_height }, live, theme: look }, cx))
                },
            )
            .ok()?;
        let _ = handle.update(cx, |_, window, _| {
            if let Some(hwnd) = win::hwnd(window) {
                win::make_vial_window(hwnd);
                win::place_at_bottom(hwnd, &placed);
            }
        });
        Some(handle.into())
    }

    /// Brings the open windows in line with the vials: new vials get a window, deleted ones lose it.
    fn sync(&self, cx: &mut App, windows: &Windows, vials: &[Vial]) {
        // A tab of another vial has no window: the vial it is in shows it.
        let vials: Vec<Vial> = vials.iter().filter(|v| v.tab_host.is_none()).cloned().collect();
        let vials = &vials[..];
        let wanted: Vec<&str> = vials.iter().map(|v| v.id.as_str()).collect();
        let gone: Vec<String> = windows.borrow().keys().filter(|id| !wanted.contains(&id.as_str())).cloned().collect();
        for id in gone {
            if let Some(handle) = windows.borrow_mut().remove(&id) {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
        }
        for vial in vials {
            if windows.borrow().contains_key(&vial.id) {
                continue;
            }
            if let Some(handle) = self.open_vial(cx, vial) {
                windows.borrow_mut().insert(vial.id.clone(), handle);
            }
        }
    }
}

/// Puts vial windows on the virtual desktops Workspaces tied them to (or back on the current one).
/// Puts every vial window where the saved places say (after a layout came back or the screens changed).
fn place_all(cx: &mut App, windows: &Windows, engine: &Engine) {
    let monitors = win::monitors();
    for vial in engine.vials() {
        let Some(handle) = windows.borrow().get(&vial.id).copied() else { continue };
        let Some(monitor) = layout::pick_monitor(vial.monitor.as_deref(), &monitors) else { continue };
        let mut rect = layout::resolve(&vial.rect, &monitor.bounds);
        rect.bottom = rect.top + layout::window_height(rect.height(), vial.collapsed, monitor.scale).max(1);
        let _ = handle.update(cx, |_, window, _| {
            if let Some(hwnd) = win::hwnd(window) {
                win::place_at_bottom(hwnd, &rect);
            }
        });
    }
}

/// Brings every vial above the open windows (a peek), or puts them back below.
fn raise_all(cx: &mut App, windows: &Windows, above: bool) {
    let handles: Vec<AnyWindowHandle> = windows.borrow().values().copied().collect();
    for handle in handles {
        let _ = handle.update(cx, |_, window, _| {
            if let Some(hwnd) = win::hwnd(window) {
                win::set_visible(hwnd, true);
                win::raise(hwnd, above);
            }
        });
    }
}

/// Where every vial window is now (screen pixels).
fn window_rects(cx: &mut App, windows: &Windows) -> Vec<vials_core::model::PixelRect> {
    let handles: Vec<AnyWindowHandle> = windows.borrow().values().copied().collect();
    handles.into_iter().filter_map(|h| h.update(cx, |_, window, _| win::hwnd(window).and_then(win::window_rect)).ok().flatten()).collect()
}

fn main() {
    desqu_native_shell::stdio::protect();
    desqu_native_shell::power::stay_responsive();
    desqu_native_shell::crash::install();
    if desqu_native_shell::autostart::adopt_requested(&ID, "--live") {
        return;
    }
    let path = config_path();
    let config = match VialsConfig::load(&path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("cannot read {}: {e}", path.display());
            std::process::exit(1);
        }
    };
    let live_mode = std::env::args().any(|a| a == "--live");
    let action = std::env::args().find_map(|a| a.strip_prefix("--action=").map(str::to_string));
    // The desktop's "Create vial here" entry runs `--action=create-vial` with no `--live`: it is only a
    // messenger for the copy that is running, never a viewer of its own.
    if let (false, Some(action)) = (live_mode, &action) {
        if !tray::forward_action(&ID, action) {
            eprintln!("Vials is not running, so it cannot take the action {action}");
        }
        return;
    }
    // Live mode is one running copy: a second launch (for example the desktop's "Create vial here"
    // entry, which runs `--action=create-vial`) hands its action to the first and exits.
    let _single = if live_mode {
        match tray::single_instance(&ID) {
            Some(s) => Some(s),
            None => {
                if let Some(action) = &action {
                    if !tray::forward_action(&ID, action) {
                        eprintln!("the running copy did not take the action");
                    }
                } else {
                    eprintln!("Vials is already running");
                }
                return;
            }
        }
    } else {
        None
    };
    let monitors = win::monitors();
    let engine = if live_mode {
        match Engine::start(&path, config.clone(), monitors.clone()) {
            Ok(e) => Some(e),
            Err(e) => {
                eprintln!("live mode is off: {e}");
                None
            }
        }
    } else {
        None
    };
    let engine_for_exit = engine.clone();
    // The desktop's icon size and label font, before the first vial is drawn.
    view::refresh_desktop_look();
    Application::new().run(move |cx: &mut App| {
        // Without a tray (the read-only viewer) the app ends with its last window.
        if !live_mode {
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
        }
        if live_mode {
            keep_alive(cx);
        }
        let revision = cx.new(|_| Revision(0));
        let shell = Shell { monitors, engine: engine.clone(), revision: revision.clone(), theme: config.theme, tint: config.glass_tint };
        let windows: Windows = Rc::new(RefCell::new(HashMap::new()));

        let first: Vec<Vial> = match &engine {
            Some(e) => e.vials(),
            None => config.vials.iter().filter(|v| !v.inbox).cloned().collect(),
        };
        shell.sync(cx, &windows, &first);

        let Some(engine) = engine else { return };
        // Vials added or deleted anywhere (menu, drop...) change the set of windows.
        {
            let (shell, windows, engine) = (shell.clone(), windows.clone(), engine.clone());
            cx.observe(&revision, move |_, cx| {
                shell.sync(cx, &windows, &engine.vials());
                if engine.take_places_changed() {
                    place_all(cx, &windows, &engine);
                }
            })
            .detach();
        }
        // The desktop's files changed: rules sort new ones into vials, sorted vials keep their order.
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        engine.watch(move || {
            let _ = tx.send(());
        });
        let _ = engine.reconcile();
        // The desktop's icon size (its View menu) and label font: vials follow them when they change.
        let (look_tx, look_rx) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            if view::refresh_desktop_look() && look_tx.send(()).is_err() {
                return;
            }
        });
        let (engine_for_desktop, revision_for_desktop) = (engine.clone(), revision.clone());
        cx.spawn(async move |cx| {
            // Rules about age ("not changed for 30 days") start to apply as time passes, with no event to say so:
            // look again every ten minutes.
            let mut idle = 0u32;
            loop {
            let (engine, revision) = (&engine_for_desktop, &revision_for_desktop);
            let mut changed = false;
            while rx.try_recv().is_ok() {
                changed = true;
            }
            if look_rx.try_recv().is_ok() {
                while look_rx.try_recv().is_ok() {}
                let revision = revision.clone();
                let _ = cx.update(|cx| bump(&revision, cx));
            }
            idle += 1;
            if idle >= 2000 {
                idle = 0;
                changed = true;
            }
            if changed {
                let engine = engine.clone();
                // Debounce: Explorer reports a burst of events for one change.
                cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
                while rx.try_recv().is_ok() {}
                if cx.background_executor().spawn(async move { engine.reconcile() }).await {
                    let revision = revision.clone();
                    let _ = cx.update(|cx| bump(&revision, cx));
                }
            }
            cx.background_executor().timer(std::time::Duration::from_millis(300)).await;
            }
        })
        .detach();

        // The tray icon, second launches, and the mouse on the desktop.
        let (event_tx, event_rx) = std::sync::mpsc::channel::<tray::Event>();
        // `--no-tray-icon`: the Desqu shell shows the icon and tells this app what to do.
        let started = if std::env::args().any(|a| a == "--no-tray-icon") { tray::start_hidden(&ID, event_tx.clone()) } else { tray::start(&ID, &TRAY_MENU, event_tx.clone()) };
        let tray = started.map_err(|e| eprintln!("no tray icon: {e}")).ok();
        if action.is_some() {
            let _ = event_tx.send(tray::Event::Action(action.clone().unwrap_or_default()));
        }
        let (mouse_tx, mouse_rx) = std::sync::mpsc::channel::<MouseEvent>();
        // Whether the last left press on the desktop landed on an icon: then the drag that follows
        // moves icons (perhaps into a vial, where they vanish) and is never a box drawn for a vial.
        // Looked up at once, while the icon is still where it was pressed.
        let press: Arc<Mutex<Press>> = Arc::default();
        let press_hook = press.clone();
        // Double-click on empty desktop: quick-hide.
        let (quick_tx, quick_rx) = std::sync::mpsc::channel::<()>();
        let clicks: Arc<Mutex<gesture::DoubleClick>> = Arc::default();
        let clock = std::time::Instant::now();
        let quick_engine = engine.clone();
        let mouse = MouseWatcher::start(Box::new(move |e| {
            if let MouseEvent::DesktopDown(at) = e {
                *press_hook.lock().unwrap_or_else(|e| e.into_inner()) = Some((at, None));
                let press = press_hook.clone();
                let (quick_engine, clicks, quick_tx) = (quick_engine.clone(), clicks.clone(), quick_tx.clone());
                std::thread::spawn(move || {
                    let hit = desqu_desktop::item_at(desqu_desktop::Point { x: at.0, y: at.1 });
                    let on_item = !matches!(hit, Ok(None));
                    if !on_item && quick_engine.config().quick_hide {
                        let at_ms = clock.elapsed().as_millis() as u64;
                        if clicks.lock().unwrap_or_else(|e| e.into_inner()).press(at_ms, at) {
                            let _ = quick_tx.send(());
                        }
                    }
                    let mut slot = press.lock().unwrap_or_else(|e| e.into_inner());
                    if matches!(*slot, Some((p, None)) if p == at) {
                        *slot = Some((at, Some(on_item)));
                    }
                });
                return;
            }
            let _ = mouse_tx.send(e);
        }))
        .map_err(|e| eprintln!("cannot watch the desktop for dragged boxes: {e}"))
        .ok();
        let config = engine.config();
        if config.context_menu {
            let exe = std::env::current_exe().ok();
            if let Err(e) = vials_platform::set_context_menu(exe.as_deref().and_then(|p| p.to_str())) {
                eprintln!("could not add the desktop's right-click entry: {e}");
            }
        }
        let context_point: Rc<Cell<Option<(i32, i32)>>> = Rc::new(Cell::new(None));
        let quick_hidden = Rc::new(Cell::new(false));
        let peeking = Rc::new(Cell::new(false));
        let engine = engine.clone();
        cx.spawn(async move |cx| {
            // Owned by this task: dropped (tray icon removed, hook released) when the app ends.
            let _keep = (&tray, &mouse);
            // Workspaces can tie a vial to a virtual desktop: look at its config about once a second.
            let mut follower = desktops::Follower::new(desktops::workspaces_config_path());
            // Vials this loop hid because they are tied to another virtual desktop.
            let mut desk_hidden: std::collections::HashSet<String> = std::collections::HashSet::new();
            let mut tick = 0u32;
            let mut windows_light = vials_platform::apps_use_light_theme();
            // The peek hotkey follows the setting; pressing it brings the vials above the windows.
            let mut peek_key: Option<(String, desqu_native_shell::hotkey::Hotkey)> = None;
            let (peek_tx, peek_rx) = std::sync::mpsc::channel::<()>();
            // Docking or undocking: the vials go where they were the last time the screens were like this.
            let mut screens = vials_core::layouts::setup_key(&win::monitors());
            loop {
                if tick.is_multiple_of(20) {
                    let now = vials_core::layouts::setup_key(&win::monitors());
                    if now != screens {
                        let old = std::mem::replace(&mut screens, now.clone());
                        // The screens need a moment to settle before windows are put on them.
                        cx.background_executor().timer(std::time::Duration::from_millis(1500)).await;
                        if engine.switch_setup(&old, &now) {
                            let (engine, windows) = (engine.clone(), windows.clone());
                            let _ = cx.update(|cx| place_all(cx, &windows, &engine));
                        }
                    }
                }
                if tick.is_multiple_of(10) {
                    let wanted = engine.config().peek_hotkey;
                    if peek_key.as_ref().map_or("", |(text, _)| text.as_str()) != wanted {
                        peek_key = None;
                        if !wanted.is_empty() {
                            let for_press = peek_tx.clone();
                            match desqu_native_shell::hotkey::Hotkey::register(&wanted, Box::new(move || {
                                let _ = for_press.send(());
                            })) {
                                Ok(h) => peek_key = Some((wanted, h)),
                                Err(e) => eprintln!("{e}"),
                            }
                        }
                    }
                }
                while peek_rx.try_recv().is_ok() {
                    let above = !peeking.get();
                    peeking.set(above);
                    let _ = cx.update(|cx| raise_all(cx, &windows, above));
                }
                // Esc ends a peek.
                if peeking.get() && win::escape_down() {
                    peeking.set(false);
                    let _ = cx.update(|cx| raise_all(cx, &windows, false));
                }
                // "Follow Windows": look at the Windows light/dark setting about once a second.
                if tick.is_multiple_of(10) && engine.config().theme == vials_core::model::VialTheme::System {
                    let now = vials_platform::apps_use_light_theme();
                    if now != windows_light {
                        windows_light = now;
                        let revision = revision.clone();
                        let _ = cx.update(|cx| bump(&revision, cx));
                    }
                }
                // The wallpaper's colour for the panels (when the setting is on): look every ten seconds, off the UI thread.
                if tick.is_multiple_of(100) {
                    let engine = engine.clone();
                    if cx.background_executor().spawn(async move { engine.refresh_wallpaper_color() }).await {
                        let revision = revision.clone();
                        let _ = cx.update(|cx| bump(&revision, cx));
                    }
                }
                if tick.is_multiple_of(10) {
                    let ids: Vec<String> = windows.borrow().keys().cloned().collect();
                    // Only which vial belongs to which desktop is used: the windows hide themselves below.
                    // (Moving a tool window to another virtual desktop does nothing visible, and the call
                    // goes to Explorer, which must never be waited on from this thread.)
                    let _ = follower.poll(&ids);
                }
                // Vial windows are tool windows, and Windows shows those on every virtual desktop
                // whatever desktop they were moved to: a vial tied to a desktop hides itself on the others.
                if tick.is_multiple_of(2) && !quick_hidden.get() {
                    // Asked off this thread: it may fall back to asking Explorer, which can be busy in a drag
                    // that is waiting for this very thread.
                    let current = if follower.tied().is_empty() {
                        None
                    } else {
                        cx.background_executor().spawn(async { workspaces_platform::current_desktop() }).await
                    };
                    let handles: Vec<(String, AnyWindowHandle)> = windows.borrow().iter().map(|(id, h)| (id.clone(), *h)).collect();
                    desk_hidden.retain(|id| handles.iter().any(|(h, _)| h == id));
                    for (id, handle) in handles {
                        let show = match (follower.tied().get(&id), &current) {
                            (Some(tied), Some(current)) => tied == current,
                            _ => true,
                        };
                        if show != desk_hidden.contains(&id) {
                            continue;
                        }
                        if show {
                            desk_hidden.remove(&id);
                        } else {
                            desk_hidden.insert(id.clone());
                        }
                        let _ = handle.update(cx, |_, window, _| {
                            if let Some(hwnd) = win::hwnd(window) {
                                win::set_visible(hwnd, show);
                            }
                        });
                    }
                }
                // GPUI shows a window whose monitor went away (unplugged, or a screen that sleeps), also one
                // that was hidden on purpose: hide those again.
                if tick.is_multiple_of(2) && (quick_hidden.get() || !desk_hidden.is_empty()) {
                    let hidden: Vec<AnyWindowHandle> =
                        windows.borrow().iter().filter(|(id, _)| quick_hidden.get() || desk_hidden.contains(*id)).map(|(_, h)| *h).collect();
                    for handle in hidden {
                        let _ = handle.update(cx, |_, window, _| {
                            if let Some(hwnd) = win::hwnd(window).filter(|h| win::is_visible(*h)) {
                                win::set_visible(hwnd, false);
                            }
                        });
                    }
                }
                tick = tick.wrapping_add(1);
                while let Ok(event) = event_rx.try_recv() {
                    match event {
                        tray::Event::Menu(2) => {
                            let _ = cx.update(|cx| cx.quit());
                        }
                        tray::Event::Menu(1) => {
                            let (engine, revision) = (engine.clone(), revision.clone());
                            let _ = cx.update(|cx| settings::open(cx, engine, revision));
                        }
                        tray::Event::Menu(0) => {
                            if engine.create_vial_at(None).is_some() {
                                let revision = revision.clone();
                                let _ = cx.update(|cx| bump(&revision, cx));
                            }
                        }
                        tray::Event::Action(name) if name == "create-vial" => {
                            if engine.create_vial_at(context_point.take()).is_some() {
                                let revision = revision.clone();
                                let _ = cx.update(|cx| bump(&revision, cx));
                            }
                        }
                        tray::Event::Action(name) if name == "settings" => {
                            let (engine, revision) = (engine.clone(), revision.clone());
                            let _ = cx.update(|cx| settings::open(cx, engine, revision));
                        }
                        tray::Event::Action(name) if name == "rules" => {
                            let (engine, revision) = (engine.clone(), revision.clone());
                            let _ = cx.update(|cx| rules_window::open(cx, engine, revision));
                        }
                        // From Desqu's page for Vials: `set-setting:<name>:<value>`.
                        tray::Event::Action(name) if name.starts_with("set-setting:") => {
                            if let Some((key, value)) = name.trim_start_matches("set-setting:").split_once(':') {
                                if let Err(e) = engine.config().set_setting(key, value) {
                                    eprintln!("{e}");
                                } else {
                                    let (key, value) = (key.to_string(), value.to_string());
                                    if engine.edit_settings(|c| drop(c.set_setting(&key, &value))) {
                                        let revision = revision.clone();
                                        let _ = cx.update(|cx| bump(&revision, cx));
                                    }
                                }
                            }
                        }
                        tray::Event::Action(name) if name == "quit" => {
                            let _ = cx.update(|cx| cx.quit());
                        }
                        tray::Event::Action(_) | tray::Event::Menu(_) => {}
                    }
                }
                // Quick-hide: a double-click on the empty desktop hides every vial and the desktop icons; another shows them.
                while quick_rx.try_recv().is_ok() {
                    let hide = !quick_hidden.get();
                    quick_hidden.set(hide);
                    // Showing them all again: the desktop check above hides the ones of other desktops again.
                    desk_hidden.clear();
                    let handles: Vec<AnyWindowHandle> = windows.borrow().values().copied().collect();
                    for handle in handles {
                        let _ = handle.update(cx, |_, window, _| {
                            if let Some(hwnd) = win::hwnd(window) {
                                win::set_visible(hwnd, !hide);
                            }
                        });
                    }
                    engine.set_veil(hide);
                }
                while let Ok(event) = mouse_rx.try_recv() {
                    match event {
                        MouseEvent::ContextDown(at) => context_point.set(Some(at)),
                        // A click outside every vial ends a peek.
                        MouseEvent::ButtonDown(at) => {
                            if peeking.get() {
                                let rects = cx.update(|cx| window_rects(cx, &windows)).unwrap_or_default();
                                if !gesture::point_in_any(&rects, at) {
                                    peeking.set(false);
                                    let _ = cx.update(|cx| raise_all(cx, &windows, false));
                                }
                            }
                        }
                        MouseEvent::DesktopDown(_) => {}
                        MouseEvent::Marquee(down, up) => {
                            // A box dragged on empty desktop offers a vial there; a box that caught icons
                            // is a selection, which Explorer needs a moment to settle.
                            let Some(rect) = gesture::marquee(down, up) else { continue };
                            if !engine.config().create_on_drag {
                                continue;
                            }
                            let (engine, revision, press, windows) = (engine.clone(), revision.clone(), press.clone(), windows.clone());
                            cx.spawn(async move |cx| {
                                cx.background_executor().timer(std::time::Duration::from_millis(350)).await;
                                // A drag that started on an icon (into a vial, say) is no box. Only a press known to
                                // be on empty desktop goes on: when Explorer did not say in time it is probably busy
                                // with a drag of icons, and is left alone.
                                let mut on_empty_desktop = false;
                                for _ in 0..20 {
                                    let seen = *press.lock().unwrap_or_else(|e| e.into_inner());
                                    match seen {
                                        Some((at, Some(false))) if at == down => {
                                            on_empty_desktop = true;
                                            break;
                                        }
                                        Some((at, None)) if at == down => {
                                            cx.background_executor().timer(std::time::Duration::from_millis(25)).await;
                                        }
                                        _ => break,
                                    }
                                }
                                if !on_empty_desktop {
                                    return;
                                }
                                // Let go over a vial: that was a drop into it, not a box.
                                let over_vial = cx.update(|cx| gesture::point_in_any(&window_rects(cx, &windows), up)).unwrap_or(true);
                                if over_vial {
                                    return;
                                }
                                // A box over icons selects them: with the setting on, offer a vial that takes them.
                                // Asked off this thread: Explorer must never be waited on from the UI thread.
                                let picked = cx.background_executor().spawn(async { desqu_desktop::selected_items().unwrap_or_default() }).await;
                                if !picked.is_empty() && !engine.config().offer_for_selection {
                                    return;
                                }
                                let _ = cx.update(|cx| {
                                    let label = match picked.len() {
                                        0 => "Create vial here".to_string(),
                                        1 => "New vial with this item".to_string(),
                                        n => format!("New vial with these {n} items"),
                                    };
                                    let portal_live = view::Live { engine: engine.clone(), revision: revision.clone(), vial_id: String::new() };
                                    let none_picked = picked.is_empty();
                                    let steam_engine = engine.clone();
                                    let steam_revision = revision.clone();
                                    let entry = MenuEntry::new(label, move |cx| {
                                        if engine.create_vial_with(rect, &picked).is_some() {
                                            bump(&revision, cx);
                                        }
                                    })
                                    .icon(menu::Icon::Add);
                                    let mut entries = vec![entry];
                                    if none_picked {
                                        entries.push(MenuEntry::new("New folder portal here...", move |cx| view::new_portal(cx, portal_live.clone(), None, Some(rect))).icon(menu::Icon::Add));
                                    }
                                    if none_picked && vials_core::steam::root().is_some() {
                                        entries.push(
                                            MenuEntry::new("New Steam vial here...", move |cx| {
                                                let choices: Vec<MenuEntry> = vials_core::steam::choices()
                                                    .into_iter()
                                                    .enumerate()
                                                    .flat_map(|(i, (key, name))| {
                                                        let (engine, revision) = (steam_engine.clone(), steam_revision.clone());
                                                        let entry = MenuEntry::new(name, move |cx| {
                                                            if engine.create_steam(rect, &key).is_some() {
                                                                bump(&revision, cx);
                                                            }
                                                        });
                                                        if i == 1 { vec![MenuEntry::separator(), entry] } else { vec![entry] }
                                                    })
                                                    .collect();
                                                menu::open(cx, up, choices);
                                            })
                                            .icon(menu::Icon::Add),
                                        );
                                    }
                                    menu::open(cx, up, entries);
                                });
                            })
                            .detach();
                        }
                    }
                }
                cx.background_executor().timer(std::time::Duration::from_millis(100)).await;
            }
        })
        .detach();
    });
    // The windows are gone: give the desktop its items back before the process ends.
    if let Some(e) = engine_for_exit {
        e.restore();
        let _ = vials_platform::set_context_menu(None);
    }
}

/// GPUI on Windows quits the app when its last window closes. Run under Desqu this app may have no
/// window at all (or only one that comes and goes, like the desktop-name note), so a hidden window
/// keeps it running until it is told to quit.
fn keep_alive(cx: &mut App) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    struct Keeper;
    impl gpui::Render for Keeper {
        fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
            gpui::div()
        }
    }
    let far = gpui::Bounds::new(gpui::point(gpui::px(-32000.), gpui::px(-32000.)), gpui::size(gpui::px(1.), gpui::px(1.)));
    let options = gpui::WindowOptions {
        show: false,
        focus: false,
        kind: gpui::WindowKind::PopUp,
        titlebar: None,
        is_movable: false,
        is_resizable: false,
        window_bounds: Some(gpui::WindowBounds::Windowed(far)),
        ..Default::default()
    };
    let opened = cx.open_window(options, |window, cx| {
        // Hidden alone does not last: GPUI shows it when a monitor goes away, as an empty frame on the desktop.
        if let Ok(RawWindowHandle::Win32(h)) = HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            if let Err(e) = desqu_native_shell::windowtools::make_message_only(h.hwnd.get()) {
                eprintln!("the keep-alive window may show up: {e}");
            }
        }
        gpui::AppContext::new(cx, |_| Keeper)
    });
    if let Err(e) = opened {
        eprintln!("no keep-alive window: {e}");
    }
}
