//! Which modules Desqu runs, and what each one is. Pure data and the small rules around it, tested.

use desqu_native_shell::Identity;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Vials,
    Workspaces,
    Screenbound,
}

/// In the order the window lists them.
pub const ALL: [Kind; 3] = [Kind::Screenbound, Kind::Vials, Kind::Workspaces];

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Vials => "Vials",
            Kind::Workspaces => "Workspaces",
            Kind::Screenbound => "Screenbound",
        }
    }

    /// The app's icon (a Lucide icon built into the program).
    pub fn icon(self) -> &'static str {
        match self {
            Kind::Vials => "icons/flask-round.svg",
            Kind::Workspaces => "icons/layers.svg",
            Kind::Screenbound => "icons/scan.svg",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Kind::Vials => "Fences-style containers on your desktop: drag a box or right-click the desktop to create one, drag icons in and out, optional auto-sort rules.",
            Kind::Workspaces => "Tie desktop shortcuts, files and folders to a virtual desktop so each desktop shows only its own.",
            Kind::Screenbound => "Keep fullscreen windows inside a zone of your monitor instead of covering all of it.",
        }
    }

    /// The module's own app, which has to sit next to Desqu.
    pub fn exe(self) -> &'static str {
        match self {
            Kind::Vials => "vials.exe",
            Kind::Workspaces => "workspaces.exe",
            Kind::Screenbound => "screenbound.exe",
        }
    }

    /// How the module's app names itself to Windows: Desqu talks to it through this.
    pub fn identity(self) -> Identity {
        match self {
            Kind::Vials => Identity { name: "Vials", key: "VialsApp" },
            Kind::Workspaces => Identity { name: "Workspaces", key: "WorkspacesApp" },
            Kind::Screenbound => Identity { name: "Screenbound", key: "ScreenboundApp" },
        }
    }

    /// What it is started with: no tray icon of its own (Desqu has the icon), and no window (Desqu opens it).
    pub fn start_args(self) -> Vec<&'static str> {
        let mut args = vec!["--no-tray-icon", "--autostart"];
        if self == Kind::Vials {
            args.push("--live");
        }
        args
    }

}

/// Saved in the user's config folder: which modules are on, and which of those start at sign-in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub vials: bool,
    #[serde(default)]
    pub workspaces: bool,
    #[serde(default)]
    pub screenbound: bool,
    #[serde(default)]
    pub vials_start_with_system: bool,
    #[serde(default)]
    pub workspaces_start_with_system: bool,
    #[serde(default)]
    pub screenbound_start_with_system: bool,
    /// Each backup of the settings also goes to the Desqu folder in OneDrive.
    #[serde(default)]
    pub backup_onedrive: bool,
    /// The first-run tour was finished or skipped.
    #[serde(default)]
    pub tour_done: bool,
    /// Always on top: the hotkey that pins the window in front (empty: the tool is off).
    #[serde(default)]
    pub tool_pin_hotkey: String,
    /// Tidy a folder: files that have been in it a while go into folders by kind, every hour when this is on.
    #[serde(default)]
    pub tool_tidy_auto: bool,
    /// Focus dimmer: everything but the window in front is darkened; how dark is `tool_dim_level` (0 to 255).
    #[serde(default)]
    pub tool_dimmer: bool,
    #[serde(default)]
    pub tool_dim_level: Option<u8>,
    /// Window layouts: the windows are put back where they were after the screens change.
    #[serde(default)]
    pub tool_layouts: bool,
    /// Keep awake: the PC does not go to sleep (and, with the second switch, the screen stays on).
    #[serde(default)]
    pub tool_keep_awake: bool,
    #[serde(default)]
    pub tool_keep_display: bool,
    /// Light and dark by the clock: the minute of the day each starts (7:00 and 19:00 when not chosen).
    #[serde(default)]
    pub tool_auto_dark: bool,
    #[serde(default)]
    pub tool_light_from: Option<u16>,
    #[serde(default)]
    pub tool_dark_from: Option<u16>,
    /// The language of the window: `None` follows Windows, otherwise a code such as `sv`.
    #[serde(default)]
    pub language: Option<String>,
    /// The hotkey of the command palette: `None` is the usual one, an empty text is off.
    #[serde(default)]
    pub palette_hotkey: Option<String>,
}

/// The palette's hotkey when none was chosen.
pub const DEFAULT_PALETTE_KEYS: &str = "ctrl+alt+space";

impl Settings {
    /// How dark the focus dimmer is (a medium one when not chosen).
    pub fn dim_level(&self) -> u8 {
        self.tool_dim_level.unwrap_or(140)
    }

    /// When the light theme starts on the schedule, in minutes since midnight.
    pub fn light_from(&self) -> u16 {
        self.tool_light_from.unwrap_or(7 * 60)
    }

    /// When the dark theme starts on the schedule.
    pub fn dark_from(&self) -> u16 {
        self.tool_dark_from.unwrap_or(19 * 60)
    }

    /// The language to show: the chosen one, or Windows' own.
    pub fn language(&self) -> desqu_native_shell::i18n::Lang {
        use desqu_native_shell::i18n::Lang;
        self.language.as_deref().and_then(Lang::from_code).unwrap_or_else(desqu_native_shell::i18n::system_language)
    }

    /// The keys of the command palette (empty: off).
    pub fn palette_keys(&self) -> &str {
        self.palette_hotkey.as_deref().unwrap_or(DEFAULT_PALETTE_KEYS)
    }
}

/// The "start all apps with system" switch: over the apps that are on, some may start and some not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriState {
    On,
    Off,
    Mixed,
}

impl Settings {
    pub fn enabled(&self, kind: Kind) -> bool {
        match kind {
            Kind::Vials => self.vials,
            Kind::Workspaces => self.workspaces,
            Kind::Screenbound => self.screenbound,
        }
    }

    /// Whether the module starts at sign-in. Only a module that is on can.
    pub fn start_with_system(&self, kind: Kind) -> bool {
        self.enabled(kind)
            && match kind {
                Kind::Vials => self.vials_start_with_system,
                Kind::Workspaces => self.workspaces_start_with_system,
                Kind::Screenbound => self.screenbound_start_with_system,
            }
    }

    fn start_flag(&mut self, kind: Kind) -> &mut bool {
        match kind {
            Kind::Vials => &mut self.vials_start_with_system,
            Kind::Workspaces => &mut self.workspaces_start_with_system,
            Kind::Screenbound => &mut self.screenbound_start_with_system,
        }
    }

    /// Turns a module on or off. Turning it off also clears its "start with system".
    pub fn set(&mut self, kind: Kind, on: bool) {
        match kind {
            Kind::Vials => self.vials = on,
            Kind::Workspaces => self.workspaces = on,
            Kind::Screenbound => self.screenbound = on,
        }
        *self.start_flag(kind) &= on;
    }

    /// Sets "start with system" for one module. Refused (false) for a module that is off.
    pub fn set_start_with_system(&mut self, kind: Kind, value: bool) -> bool {
        if value && !self.enabled(kind) {
            return false;
        }
        *self.start_flag(kind) = value;
        true
    }

    /// Sets "start with system" for every module that is on (turning it off applies to all).
    pub fn set_all_start_with_system(&mut self, value: bool) {
        for kind in ALL {
            let on = self.enabled(kind);
            *self.start_flag(kind) = value && on;
        }
    }

    pub fn all_start(&self) -> TriState {
        let on: Vec<Kind> = ALL.into_iter().filter(|k| self.enabled(*k)).collect();
        let starting = on.iter().filter(|k| self.start_with_system(**k)).count();
        if on.is_empty() || starting == 0 {
            TriState::Off
        } else if starting == on.len() {
            TriState::On
        } else {
            TriState::Mixed
        }
    }

    /// Desqu itself starts with Windows only when at least one module wants to.
    pub fn should_autostart(&self) -> bool {
        ALL.into_iter().any(|k| self.start_with_system(k))
    }

    /// Which modules start when Desqu launches: from sign-in only those marked "start with system";
    /// a launch by hand starts everything that is on.
    pub fn to_start(&self, autostart_launch: bool) -> Vec<Kind> {
        ALL.into_iter().filter(|k| self.enabled(*k) && (!autostart_launch || self.start_with_system(*k))).collect()
    }

    pub fn load(path: &std::path::Path) -> Self {
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }
}

/// Up to version 0.10 Desqu's settings and logs had other names: they get today's. A file that already has
/// today's name is never replaced.
pub fn adopt_old_files(dir: &std::path::Path) {
    let logs = ALL.iter().map(|k| k.name().to_lowercase()).map(|n| (format!("logs/gpui-{n}.log"), format!("logs/{n}.log")));
    for (old, new) in logs.chain([("gpui-shell.json".to_string(), "desqu.json".to_string())]) {
        let (old, new) = (dir.join(old), dir.join(new));
        if old.is_file() && !new.exists() {
            if let Err(e) = std::fs::rename(&old, &new) {
                eprintln!("could not rename {}: {e}", old.display());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_module_has_its_own_names_and_a_no_tray_start() {
        let keys: Vec<_> = ALL.iter().map(|k| k.identity().key).collect();
        assert_eq!(keys.len(), keys.iter().collect::<std::collections::HashSet<_>>().len(), "no two modules share a key");
        for kind in ALL {
            assert!(kind.start_args().contains(&"--no-tray-icon"), "Desqu owns the icon");
            assert_eq!(kind.exe(), format!("{}.exe", kind.name().to_lowercase()));
        }
        assert!(Kind::Vials.start_args().contains(&"--live"), "Vials only works with the desktop");
        assert!(!Kind::Workspaces.start_args().contains(&"--live"));
    }

    #[test]
    fn start_with_system_follows_the_rules_of_the_old_desqu() {
        let mut s = Settings::default();
        assert!(!s.set_start_with_system(Kind::Vials, true), "an app that is off cannot start with Windows");
        assert!(!s.should_autostart() && s.all_start() == TriState::Off);

        s.set(Kind::Vials, true);
        s.set(Kind::Screenbound, true);
        assert!(s.set_start_with_system(Kind::Vials, true));
        assert_eq!(s.all_start(), TriState::Mixed);
        assert!(s.should_autostart());
        assert_eq!(s.to_start(true), vec![Kind::Vials], "from sign-in: only the ones marked");
        assert_eq!(s.to_start(false), vec![Kind::Screenbound, Kind::Vials], "by hand: everything that is on");

        s.set_all_start_with_system(true);
        assert_eq!(s.all_start(), TriState::On);
        assert!(!s.start_with_system(Kind::Workspaces), "the master switch skips apps that are off");

        s.set(Kind::Vials, false);
        s.set(Kind::Vials, true);
        assert!(!s.start_with_system(Kind::Vials), "turning an app off clears its start with system");

        s.set_all_start_with_system(false);
        assert!(!s.should_autostart() && s.all_start() == TriState::Off);
    }

    #[test]
    fn an_older_settings_file_still_loads() {
        let old: Settings = serde_json::from_str(r#"{"vials":true,"workspaces":false,"screenbound":true}"#).unwrap();
        assert!(old.enabled(Kind::Vials) && old.enabled(Kind::Screenbound) && !old.should_autostart());
    }

    #[test]
    fn the_settings_of_an_older_version_are_taken_over_once() {
        let dir = std::env::temp_dir().join(format!("desqu-adopt-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        let mut s = Settings::default();
        s.set(Kind::Vials, true);
        s.save(&dir.join("gpui-shell.json")).unwrap();
        std::fs::write(dir.join("logs/gpui-vials.log"), "old").unwrap();
        adopt_old_files(&dir);
        assert!(Settings::load(&dir.join("desqu.json")).enabled(Kind::Vials), "the settings came along");
        assert!(!dir.join("gpui-shell.json").exists() && dir.join("logs/vials.log").is_file());

        // An old file that turns up again never replaces the settings in use.
        Settings::default().save(&dir.join("gpui-shell.json")).unwrap();
        adopt_old_files(&dir);
        assert!(Settings::load(&dir.join("desqu.json")).enabled(Kind::Vials));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_round_trip_and_default_to_everything_off() {
        let dir = std::env::temp_dir().join(format!("desqu-modules-test-{}", std::process::id()));
        let path = dir.join("shell.json");
        assert_eq!(Settings::load(&path), Settings::default(), "a missing file means everything off");
        let mut s = Settings::default();
        s.set(Kind::Workspaces, true);
        s.save(&path).unwrap();
        let back = Settings::load(&path);
        assert!(back.enabled(Kind::Workspaces) && !back.enabled(Kind::Vials) && !back.enabled(Kind::Screenbound));
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(Settings::load(&path), Settings::default(), "a broken file is ignored, not a crash");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
