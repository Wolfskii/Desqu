//! "Start with Windows": a per-user Run entry. It has its own name, so it never overwrites the entry of
//! the old Tauri build of Vials (Windows compares value names case-insensitively), and it is never made
//! for a debug build: such a build starts from the build folder and, in the Tauri app, loaded a dev
//! server that is not running at sign-in.

use windows::core::{HSTRING, PCWSTR};

use crate::Identity;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteValueW, RegGetValueW, RegSetKeyValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_BINARY,
    REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Windows keeps which of the startup entries are switched off in Task Manager.
const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// The command the Run entry holds: the app, in live mode, flagged as a sign-in launch.
pub fn command_for(exe: &str, args: &str) -> String {
    format!("\"{exe}\" {args} --autostart")
}

/// A build folder (debug or release) is not somewhere to start from at every sign-in: what is there
/// is replaced by each build, and the apps next to it may be older than the installed ones.
pub fn is_startable(exe: &str) -> bool {
    let lower = exe.to_lowercase().replace('/', "\\");
    !(lower.contains("\\target\\debug\\") || lower.contains("\\target\\release\\"))
}

/// The command the app's Run entry holds now, if it has one.
pub fn command_of(id: &Identity) -> Option<String> {
    command_as(id.startup_name())
}

fn command_as(name: &str) -> Option<String> {
    let (key, value) = (HSTRING::from(RUN_KEY), HSTRING::from(name));
    let mut len = 0u32;
    // SAFETY: a size query, then a read into a buffer of that size.
    unsafe {
        if RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ, None, None, Some(&mut len)) != ERROR_SUCCESS {
            return None;
        }
        let mut buf = vec![0u16; (len as usize).div_ceil(2)];
        if RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) != ERROR_SUCCESS {
            return None;
        }
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }
}

/// An entry that is on but starts another copy of the app (an older install, a build folder) is
/// pointed at this one, when this one may start at sign-in. Returns whether it was rewritten.
pub fn repoint(id: &Identity, args: &str) -> Result<bool, String> {
    let Some(stored) = command_of(id) else { return Ok(false) };
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = exe.to_str().ok_or("the program path is not valid text")?;
    if !is_startable(exe) || stored == command_for(exe, args) {
        return Ok(false);
    }
    set_as(id.startup_name(), exe, args, true).map(|_| true)
}

pub fn is_enabled(id: &Identity) -> bool {
    is_enabled_as(id.startup_name())
}

/// Adds or removes the app's Run entry. `args` are what the app is started with (for example `--live`).
pub fn set(id: &Identity, args: &str, enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    set_as(id.startup_name(), exe.to_str().ok_or("the program path is not valid text")?, args, enabled)
}

/// What the installer runs once after an update (`--adopt-startup`): the startup entry of version 0.10 and
/// older becomes this version's. Returns whether this launch was for that (then the program is done).
pub fn adopt_requested(id: &Identity, args: &str) -> bool {
    if !std::env::args().any(|a| a == "--adopt-startup") {
        return false;
    }
    let exe = std::env::current_exe().ok().and_then(|p| p.to_str().map(str::to_string)).unwrap_or_default();
    if let Err(e) = adopt_as(&id.old_key(), id.startup_name(), &exe, args) {
        eprintln!("could not carry the startup entry over: {e}");
    }
    true
}

/// Moves the Run entry `old` to `new`, starting `exe`. Whether it was switched off in Task Manager comes along
/// (Windows keeps that under the entry's name). Nothing happens without an old entry.
fn adopt_as(old: &str, new: &str, exe: &str, args: &str) -> Result<bool, String> {
    if !is_enabled_as(old) {
        return Ok(false);
    }
    let (run, approved) = (HSTRING::from(RUN_KEY), HSTRING::from(APPROVED_KEY));
    let (from, to) = (HSTRING::from(old), HSTRING::from(new));
    if !is_enabled_as(new) {
        // The switch first: an entry must never be on for a moment that the user had off.
        let mut state = [0u8; 64];
        let mut len = state.len() as u32;
        // SAFETY: reads at most `len` bytes into the buffer, then writes as many as were read.
        unsafe {
            if RegGetValueW(HKEY_CURRENT_USER, &approved, &from, RRF_RT_REG_BINARY, None, Some(state.as_mut_ptr().cast()), Some(&mut len)) == ERROR_SUCCESS {
                let status = RegSetKeyValueW(HKEY_CURRENT_USER, &approved, &to, REG_BINARY.0, Some(state.as_ptr().cast()), len);
                if status != ERROR_SUCCESS {
                    return Err(format!("cannot copy the startup switch: {status:?}"));
                }
            }
        }
        set_as(new, exe, args, true)?;
    }
    // SAFETY: deletes only the app's own old values; one that is not there is fine.
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &approved, &from);
        let status = RegDeleteKeyValueW(HKEY_CURRENT_USER, &run, &from);
        if status == ERROR_SUCCESS { Ok(true) } else { Err(format!("cannot remove the old startup entry: {status:?}")) }
    }
}

pub fn is_enabled_as(name: &str) -> bool {
    let (key, value) = (HSTRING::from(RUN_KEY), HSTRING::from(name));
    let mut len = 0u32;
    // SAFETY: a size query only (no buffer given).
    let status = unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ, None, None, Some(&mut len)) };
    status == ERROR_SUCCESS
}

pub fn set_as(name: &str, exe: &str, args: &str, enabled: bool) -> Result<(), String> {
    let (key_path, value) = (HSTRING::from(RUN_KEY), HSTRING::from(name));
    if !enabled {
        let mut key = HKEY::default();
        // SAFETY: opens the Run key for writing and deletes only our own value.
        unsafe {
            let status = RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(key_path.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut key, None);
            if status != ERROR_SUCCESS {
                return Err(format!("cannot open the startup list: {status:?}"));
            }
            let status = RegDeleteValueW(key, PCWSTR(value.as_ptr()));
            let _ = RegCloseKey(key);
            return if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND { Ok(()) } else { Err(format!("cannot remove the startup entry: {status:?}")) };
        }
    }
    if !is_startable(exe) {
        return Err("a build from the build folder cannot be set to start with Windows: install it first".into());
    }
    let data: Vec<u16> = command_for(exe, args).encode_utf16().chain(Some(0)).collect();
    let mut key = HKEY::default();
    // SAFETY: writes one string value into our own Run entry; the buffer outlives the call.
    unsafe {
        let status = RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(key_path.as_ptr()), None, PCWSTR::null(), REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut key, None);
        if status != ERROR_SUCCESS {
            return Err(format!("cannot open the startup list: {status:?}"));
        }
        let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
        let status = RegSetValueExW(key, PCWSTR(value.as_ptr()), None, REG_SZ, Some(bytes));
        let _ = RegCloseKey(key);
        if status == ERROR_SUCCESS { Ok(()) } else { Err(format!("cannot add the startup entry: {status:?}")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_and_build_folder_programs_are_not_startable() {
        assert!(is_startable(r"C:\Users\me\AppData\Local\Programs\Vials\vials.exe"));
        assert!(!is_startable(r"C:\code\Desqu\apps\vials\target\debug\vials.exe"));
        assert!(!is_startable(r"C:/code/x/target/debug/vials.exe"));
        assert!(!is_startable(r"C:\code\x\target\release\deps\vials.exe"));
        assert!(!is_startable(r"C:\code\Desqu\apps\desqu\target\release\desqu.exe"), "a release build folder too");
    }

    #[test]
    fn the_command_quotes_the_path_and_flags_a_sign_in_launch() {
        assert_eq!(command_for(r"C:\Program Files\Vials\v.exe", "--live"), r#""C:\Program Files\Vials\v.exe" --live --autostart"#);
    }

    /// Writes and removes a throw-away value in the real Run key (not the app's own value).
    #[test]
    #[ignore = "touches the real startup list"]
    fn a_startup_entry_can_be_added_and_removed() {
        let name = format!("VialsAppTest{}", std::process::id());
        assert!(!is_enabled_as(&name));
        set_as(&name, r"C:\Users\me\AppData\Local\Programs\Vials\vials.exe", "--live", true).unwrap();
        let on = is_enabled_as(&name);
        set_as(&name, "", "", false).unwrap();
        assert!(on, "the entry exists after adding it");
        assert!(!is_enabled_as(&name), "and is gone after removing it");
        assert!(set_as(&name, r"C:\code\target\debug\vials.exe", "--live", true).is_err(), "a debug build is refused");
        assert!(!is_enabled_as(&name));
    }

    /// The same for throw-away entries: the entry moves, and so does "switched off in Task Manager".
    #[test]
    #[ignore = "touches the real startup list"]
    fn an_old_startup_entry_is_carried_over() {
        let (old, new) = (format!("DesquOldTest{}", std::process::id()), format!("DesquNewTest{}", std::process::id()));
        let exe = r"C:\Users\me\AppData\Local\Programs\Vials\vials.exe";
        assert_eq!(adopt_as(&old, &new, exe, "--live"), Ok(false), "nothing to carry over");
        assert!(!is_enabled_as(&new));

        set_as(&old, r"C:\old\vials.exe", "--live", true).unwrap();
        let (approved, name_old, name_new) = (HSTRING::from(APPROVED_KEY), HSTRING::from(&old), HSTRING::from(&new));
        let off = [3u8, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        // SAFETY: throw-away values of this test, removed below.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &approved, &name_old, REG_BINARY.0, Some(off.as_ptr().cast()), off.len() as u32) }.ok().unwrap();
        let moved = adopt_as(&old, &new, exe, "--live");
        let command = command_as(&new);
        let old_left = is_enabled_as(&old);
        let mut state = [0u8; 12];
        let mut len = 12u32;
        // SAFETY: a read into a buffer of `len` bytes, then the removal of the test's values.
        let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, &approved, &name_new, RRF_RT_REG_BINARY, None, Some(state.as_mut_ptr().cast()), Some(&mut len)) };
        unsafe {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &approved, &name_old);
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &approved, &name_new);
        }
        set_as(&old, "", "", false).unwrap();
        set_as(&new, "", "", false).unwrap();
        assert_eq!(moved, Ok(true));
        assert_eq!(command, Some(command_for(exe, "--live")));
        assert!(!old_left, "the old entry is gone");
        assert!(read == ERROR_SUCCESS && state == off, "an entry that was switched off stays off");
    }
}
