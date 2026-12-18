//! Installed apps to choose from in per-app rules, and the GNOME extension those rules need.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;

const EXTENSION: &str = "focused-app@wasl.org";
const EXTENSION_FILES: [(&str, &str); 2] = [
    (
        "metadata.json",
        include_str!("../../../../packaging/gnome-extension/focused-app@wasl.org/metadata.json"),
    ),
    (
        "extension.js",
        include_str!("../../../../packaging/gnome-extension/focused-app@wasl.org/extension.js"),
    ),
];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct InstalledApp {
    name: String,
    /// What a rule compares with the focused window.
    app_match: String,
}

fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

fn data_dirs() -> Vec<PathBuf> {
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share:/var/lib/snapd/desktop".into());
    data_home()
        .into_iter()
        .chain(system.split(':').map(PathBuf::from))
        .collect()
}

/// Read one `.desktop` file. `None` for entries that are not shown in the app menu.
fn parse_desktop_entry(id: &str, text: &str) -> Option<InstalledApp> {
    let fields: HashMap<&str, &str> = text
        .lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect();
    let is = |key: &str, value: &str| fields.get(key).is_some_and(|v| *v == value);
    if !is("Type", "Application") || is("NoDisplay", "true") || is("Hidden", "true") {
        return None;
    }
    Some(InstalledApp {
        name: fields.get("Name")?.to_string(),
        app_match: fields
            .get("StartupWMClass")
            .filter(|class| !class.is_empty())
            .unwrap_or(&id)
            .to_string(),
    })
}

pub fn installed_apps() -> Vec<InstalledApp> {
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for dir in data_dirs() {
        let Ok(files) = std::fs::read_dir(dir.join("applications")) else {
            continue;
        };
        for path in files.flatten().map(|f| f.path()) {
            if path.extension().is_none_or(|e| e != "desktop") {
                continue;
            }
            let Some(id) = path.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            // An entry in an earlier folder replaces, or hides, one with the same name later on
            if seen.insert(id.clone()) {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                apps.extend(parse_desktop_entry(&id, &text));
            }
        }
    }
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps.dedup_by(|a, b| a.name == b.name && a.app_match == b.app_match);
    apps
}

async fn shell_tells_focused_app() -> bool {
    let Ok(conn) = zbus::Connection::session().await else {
        return false;
    };
    for (path, interface) in [
        ("/org/wasl/FocusedApp", "org.wasl.FocusedApp"),
        (
            "/org/gnome/shell/extensions/FocusedWindow",
            "org.gnome.shell.extensions.FocusedWindow",
        ),
    ] {
        let reply = conn
            .call_method(Some("org.gnome.Shell"), path, Some(interface), "Get", &())
            .await;
        if reply.is_ok() {
            return true;
        }
    }
    false
}

fn gsettings(args: &[&str]) -> Result<String, String> {
    let out = Command::new("gsettings")
        .args(args)
        .output()
        .map_err(|e| format!("Cannot run gsettings: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn extension_installed() -> bool {
    data_dirs().iter().any(|dir| {
        extension_dir(dir).join("metadata.json").exists()
    })
}

fn extension_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("gnome-shell/extensions").join(EXTENSION)
}

/// Which apps rules can see: `all`, `needs_login` (GNOME loads new extensions at login),
/// `gnome_x11_only` (our extension can fix it), `extensions_off` (the same, but GNOME's switch for
/// all extensions is off too) or `x11_only`.
pub async fn detection() -> &'static str {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() || shell_tells_focused_app().await {
        return "all";
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if !desktop.contains("GNOME") {
        return "x11_only";
    }
    if gsettings(&["get", "org.gnome.shell", "disable-user-extensions"]).is_ok_and(|off| off == "true") {
        return "extensions_off";
    }
    let enabled = gsettings(&["get", "org.gnome.shell", "enabled-extensions"])
        .is_ok_and(|list| list.contains(EXTENSION));
    if enabled && extension_installed() {
        "needs_login"
    } else {
        "gnome_x11_only"
    }
}

/// Add an item to a list printed by gsettings: `@as []` or `['a', 'b']`.
fn with_item(list: &str, item: &str) -> String {
    match list.strip_suffix(']') {
        Some(start) if !start.ends_with('[') => format!("{start}, '{item}']"),
        _ => format!("['{item}']"),
    }
}

/// Installs and enables our extension. If GNOME's switch for all extensions is off, this turns it
/// on: the app says so before the click (`extensions_off`).
pub fn enable_extension() -> Result<(), String> {
    if gsettings(&["get", "org.gnome.shell", "disable-user-extensions"])? == "true" {
        gsettings(&["set", "org.gnome.shell", "disable-user-extensions", "false"])?;
    }
    if !extension_installed() {
        let dir = extension_dir(&data_home().ok_or("No home folder")?);
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(&dir)?;
            for (name, contents) in EXTENSION_FILES {
                std::fs::write(dir.join(name), contents)?;
            }
            Ok(())
        };
        write().map_err(|e| format!("Cannot install the extension in {}: {e}", dir.display()))?;
    }
    let list = gsettings(&["get", "org.gnome.shell", "enabled-extensions"])?;
    if !list.contains(EXTENSION) {
        let list = with_item(&list, EXTENSION);
        gsettings(&["set", "org.gnome.shell", "enabled-extensions", &list])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_name_and_window_class() {
        let code = "[Desktop Entry]\nType=Application\nName=Visual Studio Code\nStartupWMClass=Code\n\
                    [Desktop Action new]\nName=New Window\n";
        let app = parse_desktop_entry("code", code).unwrap();
        assert_eq!((app.name.as_str(), app.app_match.as_str()), ("Visual Studio Code", "Code"));

        let calc = "# comment\n[Desktop Entry]\nName=Calculator\nType=Application\n";
        assert_eq!(parse_desktop_entry("org.gnome.Calculator", calc).unwrap().app_match, "org.gnome.Calculator");
    }

    #[test]
    fn skips_entries_that_are_not_in_the_menu() {
        for extra in ["Type=Application\nNoDisplay=true", "Type=Application\nHidden=true", "Type=Link"] {
            let text = format!("[Desktop Entry]\nName=X\n{extra}\n");
            assert_eq!(parse_desktop_entry("x", &text), None);
        }
        assert_eq!(parse_desktop_entry("x", ""), None);
    }

    #[test]
    fn adds_to_a_gsettings_list() {
        assert_eq!(with_item("@as []", "b"), "['b']");
        assert_eq!(with_item("[]", "b"), "['b']");
        assert_eq!(with_item("['a']", "b"), "['a', 'b']");
    }

    /// Run with XDG_DATA_HOME and XDG_CONFIG_HOME in a temporary folder and GSETTINGS_BACKEND=keyfile.
    #[test]
    #[ignore = "changes GNOME settings"]
    fn installs_and_enables_the_extension() {
        assert!(!installed_apps().is_empty());
        enable_extension().unwrap();
        enable_extension().unwrap(); // a second time must not add it twice
        let list = gsettings(&["get", "org.gnome.shell", "enabled-extensions"]).unwrap();
        assert_eq!(list.matches(EXTENSION).count(), 1);
        assert!(extension_installed());
        for app in installed_apps() {
            println!("{} = {}", app.name, app.app_match);
        }
    }
}
