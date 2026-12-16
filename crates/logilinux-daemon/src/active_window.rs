use std::process::Command;

/// Best-effort active application detector for GNOME (Wayland), KDE (Wayland), and X11.
pub fn detect_active_app() -> Option<String> {
    // 1. X11 fallback via xprop
    if std::env::var_os("DISPLAY").is_some() {
        if let Some(cls) = detect_x11() {
            return Some(cls);
        }
    }

    // 2. GNOME / KDE Wayland via focused-window D-Bus extensions when available
    if let Ok(out) = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.gnome.Shell",
            "--object-path",
            "/org/gnome/shell/extensions/FocusedWindow",
            "--method",
            "org.gnome.shell.extensions.FocusedWindow.Get",
        ])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if !text.trim().is_empty() {
                return Some(text.trim().to_string());
            }
        }
    }

    None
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
