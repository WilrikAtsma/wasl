use std::process::Command;

/// Best-effort class name of the focused app (e.g. `firefox`, `code`).
///
/// GNOME on Wayland tells other programs nothing about native windows, so that needs an extension:
/// ours (packaging/gnome-extension) or "Focused Window D-Bus". X11 windows work without one.
pub async fn detect(conn: &zbus::Connection) -> Option<String> {
    if let Some(app) = call_shell(
        conn,
        "/org/logilinux/FocusedApp",
        "org.logilinux.FocusedApp",
    )
    .await
    {
        return Some(app).filter(|a| !a.is_empty());
    }
    if let Some(json) = call_shell(
        conn,
        "/org/gnome/shell/extensions/FocusedWindow",
        "org.gnome.shell.extensions.FocusedWindow",
    )
    .await
    {
        return window_class(&json);
    }
    std::env::var_os("DISPLAY")?;
    tokio::task::spawn_blocking(detect_x11).await.ok().flatten()
}

async fn call_shell(conn: &zbus::Connection, path: &str, interface: &str) -> Option<String> {
    conn.call_method(Some("org.gnome.Shell"), path, Some(interface), "Get", &())
        .await
        .ok()?
        .body()
        .deserialize()
        .ok()
}

/// The extension also returns the window title; matching on that would hit unrelated windows.
fn window_class(json: &str) -> Option<String> {
    let window: serde_json::Value = serde_json::from_str(json).ok()?;
    Some(window.get("wm_class")?.as_str()?.to_string())
}

fn detect_x11() -> Option<String> {
    let root = Command::new("xprop")
        .args(["-root", "_NET_ACTIVE_WINDOW"])
        .output()
        .ok()?;
    let out = String::from_utf8_lossy(&root.stdout);
    let win_id = out.split_whitespace().last()?;
    if !win_id.starts_with("0x") || win_id == "0x0" {
        return None;
    }

    let cls = Command::new("xprop")
        .args(["-id", win_id, "WM_CLASS"])
        .output()
        .ok()?;
    let cls_out = String::from_utf8_lossy(&cls.stdout);
    let last_quote = cls_out.rsplit('"').nth(1)?;
    Some(last_quote.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_the_window_class_and_not_the_title() {
        let json = r#"{"title":"test - Firefox","wm_class":"firefox","pid":1}"#;
        assert_eq!(window_class(json).as_deref(), Some("firefox"));
        assert_eq!(window_class("{}"), None);
    }
}
