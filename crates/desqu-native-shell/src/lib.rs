//! The Windows plumbing every Desqu app shares: [`tray`] (one running copy, a tray icon with a
//! menu, actions from second launches), [`autostart`] (start with Windows) and [`update`] (is there a
//! newer version). Each app says who it is with an [`Identity`].

pub mod autostart;
pub mod crash;
pub mod dimmer;
pub mod hotkey;
pub mod i18n;
pub mod power;
pub mod stdio;
pub mod tray;
pub mod update;
pub mod windowtools;

/// Who the app is: names derived from it keep two apps from ever sharing a mutex, a window class or a
/// startup entry.
#[derive(Debug, Clone, Copy)]
pub struct Identity {
    /// What the user sees: the tray tooltip.
    pub name: &'static str,
    /// Letters and digits only: the base of the mutex, window class and startup entry names.
    pub key: &'static str,
}

pub(crate) fn mutex_name(key: &str) -> String {
    format!("Local\\{key}-single-instance")
}

pub(crate) fn window_class(key: &str) -> String {
    format!("{key}TrayWindow")
}

pub(crate) fn data_tag(key: &str) -> usize {
    key.bytes().fold(0x5649_414Cusize, |h, b| h.wrapping_mul(31).wrapping_add(usize::from(b)))
}

impl Identity {
    pub fn mutex_name(&self) -> String {
        mutex_name(self.key)
    }
    pub fn window_class(&self) -> String {
        window_class(self.key)
    }
    /// The name of the app's value in the Run key.
    pub fn startup_name(&self) -> &'static str {
        self.key
    }
    /// Tags the data a second launch sends, so another app's window never takes it for its own.
    pub fn data_tag(&self) -> usize {
        data_tag(self.key)
    }
    /// The key the app had up to version 0.10. A copy that old may still be running or start with Windows, so
    /// it is looked for under this name too.
    pub fn old_key(&self) -> String {
        format!("{}Gpui", self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::Identity;

    #[test]
    fn two_apps_never_share_a_name() {
        let (a, b) = (Identity { name: "Vials", key: "VialsApp" }, Identity { name: "Workspaces", key: "WorkspacesApp" });
        assert_ne!(a.mutex_name(), b.mutex_name());
        assert_ne!(a.window_class(), b.window_class());
        assert_ne!(a.startup_name(), b.startup_name());
        assert_ne!(a.data_tag(), b.data_tag());
        assert_eq!(a.mutex_name(), "Local\\VialsApp-single-instance");
        // The names 0.9 and 0.10 use: they must not change.
        assert_eq!(crate::mutex_name(&a.old_key()), "Local\\VialsGpui-single-instance");
        assert_eq!(crate::window_class(&a.old_key()), "VialsGpuiTrayWindow");
    }
}
