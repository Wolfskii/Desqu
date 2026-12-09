//! Steam games as items of a vial. Reads what Steam keeps on this PC (the library folders, the collections of
//! the account, the cover art it has cached, the names of the games) and turns a collection into a folder of
//! `.url` shortcuts (`steam://rungameid/<id>`). A vial over that folder is an ordinary folder portal, so a game
//! opens, drags and searches like any file; the vial shows the cover art of each shortcut. Nothing here talks to
//! Steam's servers or changes anything of Steam's.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The "collection" of every installed game (not one of Steam's own).
pub const INSTALLED: &str = "installed";

/// One collection of the account: Favorites, a tag Steam made, or one the user made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Collection {
    /// What names it in a vial's settings (Steam's own key for it).
    pub key: String,
    pub name: String,
    pub apps: Vec<u32>,
}

/// Steam's folder: `STEAM_PATH` if set, else the registry's entry for the current user, else the usual place.
pub fn find_root() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("STEAM_PATH").map(PathBuf::from).filter(|p| p.join("steamapps").is_dir()) {
        return Some(p);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("reg")
            .args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamPath"])
            .creation_flags(0x0800_0000)
            .output()
            .ok();
        if let Some(out) = out {
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            if let Some(path) = text.lines().find_map(|l| l.split("REG_SZ").nth(1)).map(|p| PathBuf::from(p.trim())) {
                if path.join("steamapps").is_dir() {
                    return Some(path);
                }
            }
        }
    }
    ["ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(|v| std::env::var_os(v)).map(|p| PathBuf::from(p).join("Steam")).find(|p| p.join("steamapps").is_dir())
}

/// The account Steam was last used with (its number as the `userdata` folders have it).
pub fn active_user(root: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(root.join("config").join("loginusers.vdf")).ok()?;
    parse_active_user(&text).or_else(|| {
        // No record of who logged in last: the account whose settings changed last.
        std::fs::read_dir(root.join("userdata"))
            .ok()?
            .flatten()
            .filter_map(|e| {
                let id = e.file_name().to_string_lossy().parse::<u32>().ok()?;
                let modified = e.path().join("config").join("cloudstorage").join("cloud-storage-namespace-1.json").metadata().ok()?.modified().ok()?;
                Some((modified, id))
            })
            .max()
            .map(|(_, id)| id)
    })
}

const ID64_BASE: u64 = 76_561_197_960_265_728;

fn parse_active_user(vdf: &str) -> Option<u32> {
    // "<steamid64>" { ... "MostRecent" "1" ... }
    let mut current: Option<u64> = None;
    for line in vdf.lines() {
        let words: Vec<&str> = line.split('"').collect();
        if words.len() == 3 && words[1].len() >= 16 && words[1].chars().all(|c| c.is_ascii_digit()) && words[2].trim().is_empty() {
            current = words[1].parse().ok();
        } else if words.len() >= 4 && words[1].eq_ignore_ascii_case("MostRecent") && words[3] == "1" {
            return current.and_then(|id| id.checked_sub(ID64_BASE)).map(|a| a as u32);
        }
    }
    None
}

/// The collections the account has that hold games one by one. Dynamic collections (filters Steam works out
/// itself) and the hidden games are not included.
pub fn parse_collections(json: &str) -> Vec<Collection> {
    let Ok(entries) = serde_json::from_str::<Vec<(String, serde_json::Value)>>(json) else { return Vec::new() };
    let mut out = Vec::new();
    for (key, entry) in entries {
        let Some(short) = key.strip_prefix("user-collections.") else { continue };
        if short == "hidden" || entry.get("is_deleted").and_then(|d| d.as_bool()).unwrap_or(false) {
            continue;
        }
        let Some(value) = entry.get("value").and_then(|v| v.as_str()).and_then(|v| serde_json::from_str::<serde_json::Value>(v).ok()) else { continue };
        if value.get("filterSpec").is_some() {
            continue;
        }
        let name = value.get("name").and_then(|n| n.as_str()).unwrap_or(short).to_string();
        let apps: Vec<u32> = value.get("added").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|n| n.as_u64()).map(|n| n as u32).collect()).unwrap_or_default();
        if apps.is_empty() {
            continue;
        }
        out.push(Collection { key: short.to_string(), name, apps });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// The collections of the account.
pub fn collections(root: &Path) -> Vec<Collection> {
    let Some(user) = active_user(root) else { return Vec::new() };
    let file = root.join("userdata").join(user.to_string()).join("config").join("cloudstorage").join("cloud-storage-namespace-1.json");
    std::fs::read_to_string(file).map(|t| parse_collections(&t)).unwrap_or_default()
}

/// The folders games are installed in (the main one and every extra library folder).
fn library_folders(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![root.join("steamapps")];
    if let Ok(text) = std::fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
        for line in text.lines() {
            let words: Vec<&str> = line.split('"').collect();
            if words.len() >= 4 && words[1].eq_ignore_ascii_case("path") {
                let p = PathBuf::from(words[3].replace("\\\\", "\\")).join("steamapps");
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// The text of one `"key" "value"` entry of a Valve text file.
fn vdf_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let w: Vec<&str> = l.split('"').collect();
        (w.len() >= 4 && w[1].eq_ignore_ascii_case(key)).then(|| w[3].to_string())
    })
}

/// The installed games: (id, name) from the `appmanifest` files.
pub fn installed(root: &Path) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    for dir in library_folders(root) {
        let Ok(read) = std::fs::read_dir(dir) else { continue };
        for entry in read.flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let Some(id) = file.strip_prefix("appmanifest_").and_then(|r| r.strip_suffix(".acf")).and_then(|n| n.parse::<u32>().ok()) else { continue };
            let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
            if let Some(name) = vdf_value(&text, "name") {
                out.push((id, name));
            }
        }
    }
    out
}

/// What the app info of Steam says about an app.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct AppInfo {
    pub name: Option<String>,
    /// "Game", "Tool", "Application", "DLC"...
    pub kind: Option<String>,
}

fn cstr(data: &[u8], pos: &mut usize) -> Option<String> {
    let rest = data.get(*pos..)?;
    let end = rest.iter().position(|b| *b == 0)?;
    let s = String::from_utf8_lossy(&rest[..end]).into_owned();
    *pos += end + 1;
    Some(s)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// Reads `appinfo.vdf` (the binary file Steam keeps of every app it knows) for the names and kinds of `wanted`.
pub fn parse_appinfo(data: &[u8], wanted: &HashSet<u32>) -> HashMap<u32, AppInfo> {
    let mut out = HashMap::new();
    let magic = u32_at(data, 0).unwrap_or(0);
    // 0x07564428 / 0x07564429: version 40 / 41 (keys are numbered in a table at the end); older ones are not read.
    if magic != 0x0756_4429 && magic != 0x0756_4428 {
        return out;
    }
    let Some(table_at) = data.get(8..16).and_then(|b| b.try_into().ok()).map(i64::from_le_bytes).filter(|o| *o > 16).map(|o| o as usize) else { return out };
    let mut table: Vec<String> = Vec::new();
    if let Some(count) = u32_at(data, table_at) {
        let mut p = table_at + 4;
        for _ in 0..count {
            match cstr(data, &mut p) {
                Some(s) => table.push(s),
                None => break,
            }
        }
    }
    let mut pos = 16usize;
    while let (Some(id), Some(size)) = (u32_at(data, pos), u32_at(data, pos + 4)) {
        if id == 0 {
            break;
        }
        let body = pos + 8;
        let end = body + size as usize;
        if end > data.len() || size < 60 {
            break;
        }
        if wanted.contains(&id) {
            out.insert(id, read_app(&data[body + 60..end], &table));
        }
        pos = end;
    }
    out
}

/// The `appinfo/common` name and type out of one app's binary key-values.
fn read_app(kv: &[u8], table: &[String]) -> AppInfo {
    let mut info = AppInfo::default();
    let mut stack: Vec<String> = Vec::new();
    let mut p = 0usize;
    while p < kv.len() {
        let kind = kv[p];
        p += 1;
        if kind == 0x08 {
            if stack.pop().is_none() {
                break;
            }
            if stack.is_empty() {
                break;
            }
            continue;
        }
        let Some(key) = u32_at(kv, p).and_then(|i| table.get(i as usize)) else { break };
        p += 4;
        match kind {
            0x00 => stack.push(key.clone()),
            0x01 => {
                let Some(text) = cstr(kv, &mut p) else { break };
                if stack.len() == 2 && stack[0] == "appinfo" && stack[1] == "common" {
                    match key.as_str() {
                        "name" => info.name = Some(text),
                        "type" => info.kind = Some(text),
                        _ => {}
                    }
                }
            }
            0x02 | 0x03 | 0x04 | 0x06 => p += 4,
            0x07 | 0x0A => p += 8,
            _ => break,
        }
    }
    info
}

/// The names and kinds of `wanted` from Steam's app info file.
pub fn app_infos(root: &Path, wanted: &HashSet<u32>) -> HashMap<u32, AppInfo> {
    std::fs::read(root.join("appcache").join("appinfo.vdf")).map(|d| parse_appinfo(&d, wanted)).unwrap_or_default()
}

/// The games of a collection key: every installed game for [`INSTALLED`] (tools and the like left out), else
/// what the collection holds. Sorted by name.
pub fn games_of(root: &Path, key: &str) -> Vec<(u32, String)> {
    let installed = installed(root);
    let wanted: Vec<u32> = if key == INSTALLED { installed.iter().map(|(id, _)| *id).collect() } else { collections(root).into_iter().find(|c| c.key == key).map(|c| c.apps).unwrap_or_default() };
    let set: HashSet<u32> = wanted.iter().copied().collect();
    let infos = app_infos(root, &set);
    let own: HashMap<u32, &String> = installed.iter().map(|(id, n)| (*id, n)).collect();
    let mut games: Vec<(u32, String)> = wanted
        .into_iter()
        .filter(|id| key != INSTALLED || infos.get(id).and_then(|i| i.kind.as_deref()).map_or(true, |k| k.eq_ignore_ascii_case("game")))
        .filter_map(|id| {
            let name = infos.get(&id).and_then(|i| i.name.clone()).or_else(|| own.get(&id).map(|n| (*n).clone()))?;
            Some((id, name))
        })
        .collect();
    games.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    games.dedup_by_key(|g| g.0);
    games
}

/// The cover art of a game, portrait first (the box art), else the wide header; `None` when Steam has not
/// cached one. Steam keeps them in `appcache/librarycache/<id>`, directly or in a folder named by a hash.
pub fn cover(root: &Path, app: u32) -> Option<PathBuf> {
    let dir = root.join("appcache").join("librarycache").join(app.to_string());
    let mut files: Vec<PathBuf> = Vec::new();
    for entry in std::fs::read_dir(&dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Ok(inner) = std::fs::read_dir(&path) {
                files.extend(inner.flatten().map(|e| e.path()));
            }
        } else {
            files.push(path);
        }
    }
    let named = |names: &[&str]| files.iter().find(|f| f.file_name().is_some_and(|n| names.iter().any(|w| n.eq_ignore_ascii_case(w)))).cloned();
    named(&["library_600x900.jpg", "library_capsule.jpg", "library_600x900_2x.jpg"]).or_else(|| named(&["library_header.jpg", "header.jpg", "library_hero.jpg"]))
}

/// The id of the Steam game a shortcut or link points at: `steam://rungameid/<id>`, `steam://run/<id>` or a
/// store page `store.steampowered.com/app/<id>`.
pub fn app_id_of_url(url: &str) -> Option<u32> {
    let u = url.trim();
    for marker in ["steam://rungameid/", "steam://run/", "steam://launch/", "store.steampowered.com/app/"] {
        if let Some(i) = u.find(marker) {
            let digits: String = u[i + marker.len()..].chars().take_while(char::is_ascii_digit).collect();
            if let Ok(id) = digits.parse() {
                return Some(id);
            }
        }
    }
    None
}

/// A game dragged out of Steam's library: its id and, when the drag said it, its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedGame {
    pub app: u32,
    pub name: Option<String>,
}

/// The games named in the text of a drag out of Steam: a line per game, `Title: https://store.steampowered.com/app/<id>`
/// (or just the link, or a `steam://` link).
pub fn games_in_text(text: &str) -> Vec<DroppedGame> {
    let mut out: Vec<DroppedGame> = Vec::new();
    for line in text.lines() {
        let Some(app) = app_id_of_url(line) else { continue };
        let name = ["https://", "http://", "steam://"].iter().filter_map(|m| line.find(m)).min().map(|i| line[..i].trim().trim_end_matches(':').trim().to_string()).filter(|n| !n.is_empty());
        if !out.iter().any(|g| g.app == app) {
            out.push(DroppedGame { app, name });
        }
    }
    out
}

/// Writes the shortcut of a game into `dir` (named after the game) and gives its path. The title comes from
/// Steam's own data when it knows the game, else from the drag.
pub fn write_shortcut(dir: &Path, game: &DroppedGame) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let known = root().and_then(|r| app_infos(r, &HashSet::from([game.app])).remove(&game.app)).and_then(|i| i.name);
    let name = known.or_else(|| game.name.clone()).unwrap_or_else(|| format!("Steam game {}", game.app));
    let path = dir.join(format!("{}.url", crate::clip::file_safe(&name)));
    std::fs::write(&path, format!("[InternetShortcut]\r\nURL=steam://rungameid/{}\r\nDesquName={name}\r\n", game.app))?;
    Ok(path)
}

/// Where the shortcuts of games dropped into a vial are kept.
pub fn dropped_folder() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("io.github.wolfskii.vials").join("steam-dropped")
}

/// The Steam game an Internet Shortcut file (`.url`) is for.
pub fn app_id_of_file(path: &Path) -> Option<u32> {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("url")) {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().find_map(|l| l.strip_prefix("URL=").or_else(|| l.strip_prefix("url=")).and_then(app_id_of_url))
}

/// [`find_root`], looked up once (it asks the registry).
pub fn root() -> Option<&'static Path> {
    static ROOT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    ROOT.get_or_init(find_root).as_deref()
}

/// What can be shown in a Steam vial: (key, name), every installed game first, then the collections.
pub fn choices() -> Vec<(String, String)> {
    let Some(root) = root() else { return Vec::new() };
    let mut out = vec![(INSTALLED.to_string(), "Installed games".to_string())];
    out.extend(collections(root).into_iter().map(|c| (c.key, c.name)));
    out
}

/// The real title of a game a shortcut of ours was written for.
pub fn name_of_file(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().find_map(|l| l.strip_prefix("DesquName=")).map(|n| n.trim().to_string()).filter(|n| !n.is_empty())
}

/// The folder the shortcuts of a collection are written to.
pub fn folder_for(key: &str) -> PathBuf {
    let safe: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("io.github.wolfskii.vials").join("steam").join(safe)
}

/// Whether a portal over `source` is a folder of Steam shortcuts.
pub fn is_steam_folder(source: &str) -> bool {
    Path::new(source).starts_with(std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default().join("io.github.wolfskii.vials").join("steam"))
}

/// Makes `dir` hold one `.url` per game (and nothing else of ours): shortcuts that are missing are written,
/// the ones for games that are gone are removed. Whether anything changed.
pub fn sync_folder(dir: &Path, games: &[(u32, String)]) -> std::io::Result<bool> {
    std::fs::create_dir_all(dir)?;
    let mut changed = false;
    let mut wanted: HashMap<String, (u32, String)> = HashMap::new();
    let mut used: HashSet<String> = HashSet::new();
    for (id, name) in games {
        let mut file = format!("{}.url", crate::clip::file_safe(name));
        if !used.insert(file.to_lowercase()) {
            file = format!("{} ({id}).url", crate::clip::file_safe(name));
            used.insert(file.to_lowercase());
        }
        wanted.insert(file, (*id, name.clone()));
    }
    for entry in std::fs::read_dir(dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.to_lowercase().ends_with(".url") && !wanted.contains_key(&name) {
            std::fs::remove_file(entry.path())?;
            changed = true;
        }
    }
    for (file, (id, _)) in &wanted {
        let path = dir.join(file);
        // `DesquName` is ours (Windows ignores it): the real title, which a file name cannot always hold (":").
        let text = format!("[InternetShortcut]\r\nURL=steam://rungameid/{id}\r\nDesquName={}\r\n", wanted[file].1);
        if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            std::fs::write(&path, text)?;
            changed = true;
        }
    }
    Ok(changed)
}

/// Writes the shortcuts of a collection key into its folder. Whether anything changed.
pub fn sync_collection(root: &Path, key: &str) -> std::io::Result<bool> {
    sync_folder(&folder_for(key), &games_of(root, key))
}

/// Which games are installed, by id.
pub fn installed_ids(root: &Path) -> HashSet<u32> {
    installed(root).into_iter().map(|(id, _)| id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("desqu-steam-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_last_used_account_is_the_one_marked_most_recent() {
        let vdf = "\"users\"\n{\n\t\"76561198018543189\"\n\t{\n\t\t\"AccountName\"\t\t\"a\"\n\t\t\"MostRecent\"\t\t\"1\"\n\t}\n\t\"76561198255937991\"\n\t{\n\t\t\"MostRecent\"\t\t\"0\"\n\t}\n}\n";
        assert_eq!(parse_active_user(vdf), Some(58_277_461));
    }

    #[test]
    fn collections_keep_games_one_by_one_and_leave_out_filters_hidden_and_empty_ones() {
        let value = |name: &str, added: &str, extra: &str| serde_json::json!({ "id": "x", "name": name, "added": serde_json::from_str::<serde_json::Value>(added).unwrap(), "removed": [] }).to_string() + extra;
        let entry = |key: &str, v: String| serde_json::json!([key, { "key": key, "value": v, "is_deleted": false }]);
        let dynamic = serde_json::json!({ "name": "Co-op", "added": [1], "filterSpec": { "nFormatVersion": 2 } }).to_string();
        let all = serde_json::Value::Array(vec![
            entry("user-collections.favorite", value("Favoriter", "[570, 892970]", "")),
            entry("user-collections.hidden", value("Dolda", "[1]", "")),
            entry("user-collections.uc-a", dynamic),
            entry("user-collections.uc-b", value("Empty", "[]", "")),
            entry("user-collections.uc-c", value("Alpha", "[400]", "")),
            serde_json::json!(["something-else", { "value": "{}" }]),
        ]);
        let found = parse_collections(&all.to_string());
        let names: Vec<&str> = found.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Favoriter"]);
        assert_eq!(found[1].key, "favorite");
        assert_eq!(found[1].apps, vec![570, 892970]);
    }

    #[test]
    fn a_link_to_a_game_names_its_id_whichever_way_it_is_written() {
        assert_eq!(app_id_of_url("steam://rungameid/570"), Some(570));
        assert_eq!(app_id_of_url("steam://run/1086940//-foo"), Some(1_086_940));
        assert_eq!(app_id_of_url("https://store.steampowered.com/app/252490/Rust/"), Some(252_490));
        assert_eq!(app_id_of_url("https://example.com/app/5"), None);
        assert_eq!(app_id_of_url("steam://rungameid/"), None);
    }

    /// An `appinfo.vdf` of the given version 41 shape with two apps.
    fn appinfo(apps: &[(u32, &str, &str)]) -> Vec<u8> {
        let table = ["appinfo", "common", "name", "type", "other"];
        let key = |s: &str| table.iter().position(|t| *t == s).unwrap() as u32;
        let mut body = Vec::new();
        for (id, name, kind) in apps {
            let mut kv = vec![0u8];
            kv.extend(key("appinfo").to_le_bytes());
            kv.push(0);
            kv.extend(key("common").to_le_bytes());
            kv.push(2);
            kv.extend(key("other").to_le_bytes());
            kv.extend(7u32.to_le_bytes());
            kv.push(1);
            kv.extend(key("name").to_le_bytes());
            kv.extend(name.as_bytes());
            kv.push(0);
            kv.push(1);
            kv.extend(key("type").to_le_bytes());
            kv.extend(kind.as_bytes());
            kv.push(0);
            kv.extend([8, 8, 8]);
            let size = 60 + kv.len() as u32;
            body.extend(id.to_le_bytes());
            body.extend(size.to_le_bytes());
            body.extend(vec![0u8; 60]);
            body.extend(kv);
        }
        body.extend(0u32.to_le_bytes());
        let table_at = 16 + body.len();
        let mut out = Vec::new();
        out.extend(0x0756_4429u32.to_le_bytes());
        out.extend(1u32.to_le_bytes());
        out.extend((table_at as i64).to_le_bytes());
        out.extend(body);
        out.extend((table.len() as u32).to_le_bytes());
        for t in table {
            out.extend(t.as_bytes());
            out.push(0);
        }
        out
    }

    #[test]
    fn the_name_and_kind_of_an_app_are_read_from_the_binary_app_info() {
        let data = appinfo(&[(570, "Dota 2", "Game"), (228_980, "Steamworks Common Redistributables", "Tool"), (7, "Not wanted", "Game")]);
        let found = parse_appinfo(&data, &HashSet::from([570, 228_980]));
        assert_eq!(found.len(), 2);
        assert_eq!(found[&570], AppInfo { name: Some("Dota 2".into()), kind: Some("Game".into()) });
        assert_eq!(found[&228_980].kind.as_deref(), Some("Tool"));
        assert!(parse_appinfo(b"not a steam file at all", &HashSet::from([1])).is_empty());
    }

    #[test]
    fn a_drag_out_of_steams_library_names_its_games() {
        let one = games_in_text("ARC Raiders: https://store.steampowered.com/app/1808500");
        assert_eq!(one, vec![DroppedGame { app: 1_808_500, name: Some("ARC Raiders".into()) }]);
        let many = games_in_text("Age of Empires II: Definitive Edition: https://store.steampowered.com/app/813780\r\nhttps://store.steampowered.com/app/105600\r\nnothing here\r\nhttps://store.steampowered.com/app/105600");
        assert_eq!(many.len(), 2, "each game once");
        assert_eq!(many[0].name.as_deref(), Some("Age of Empires II: Definitive Edition"));
        assert_eq!(many[1], DroppedGame { app: 105_600, name: None });
        assert!(games_in_text("just some words https://example.com").is_empty());
    }

    #[test]
    fn a_games_cover_is_the_portrait_art_in_either_place_steam_keeps_it() {
        let root = scratch("cover");
        let lib = root.join("appcache").join("librarycache");
        std::fs::create_dir_all(lib.join("10")).unwrap();
        std::fs::write(lib.join("10").join("library_600x900.jpg"), b"x").unwrap();
        std::fs::write(lib.join("10").join("header.jpg"), b"x").unwrap();
        std::fs::create_dir_all(lib.join("20").join("abc")).unwrap();
        std::fs::write(lib.join("20").join("abc").join("library_capsule.jpg"), b"x").unwrap();
        std::fs::create_dir_all(lib.join("30")).unwrap();
        std::fs::write(lib.join("30").join("header.jpg"), b"x").unwrap();
        std::fs::create_dir_all(lib.join("40")).unwrap();
        assert!(cover(&root, 10).unwrap().ends_with("library_600x900.jpg"));
        assert!(cover(&root, 20).unwrap().ends_with("library_capsule.jpg"));
        assert!(cover(&root, 30).unwrap().ends_with("header.jpg"), "the wide art when there is no box");
        assert!(cover(&root, 40).is_none());
        assert!(cover(&root, 50).is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_folder_of_shortcuts_follows_the_games_and_names_stay_unique() {
        let dir = scratch("sync");
        let games = vec![(1, "Terraria".to_string()), (2, "Valheim".to_string()), (3, "Terraria".to_string())];
        assert!(sync_folder(&dir, &games).unwrap());
        let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["Terraria (3).url", "Terraria.url", "Valheim.url"]);
        assert_eq!(app_id_of_file(&dir.join("Valheim.url")), Some(2));
        assert!(!sync_folder(&dir, &games).unwrap(), "nothing changed the second time");
        std::fs::write(dir.join("Mine.txt"), b"keep").unwrap();
        assert!(sync_folder(&dir, &games[..2]).unwrap());
        assert!(!dir.join("Terraria (3).url").exists() && dir.join("Mine.txt").exists(), "only shortcuts are ever removed");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    #[ignore = "reads the real Steam folder of this PC"]
    fn the_real_steam_library_can_be_read() {
        let root = find_root().expect("Steam is installed");
        let user = active_user(&root).expect("an account");
        let cols = collections(&root);
        eprintln!("user {user}, {} collections", cols.len());
        for c in &cols {
            eprintln!("  {} ({}) {} games", c.name, c.key, c.apps.len());
        }
        let favourites = games_of(&root, "favorite");
        for (id, name) in &favourites {
            eprintln!("  fav {id} {name} cover={:?}", cover(&root, *id).map(|p| p.file_name().unwrap().to_string_lossy().into_owned()));
        }
        let installed = games_of(&root, INSTALLED);
        eprintln!("{} installed games: {:?}", installed.len(), installed.iter().map(|g| g.1.as_str()).collect::<Vec<_>>());
        assert!(!favourites.is_empty());
    }
}
