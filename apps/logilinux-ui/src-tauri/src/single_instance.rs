//! Closing the window keeps the app in the tray, so starting it again must bring that window back
//! instead of opening a second copy.

use tauri::{AppHandle, Manager};

const NAME: &str = "org.logilinux.App";
const PATH: &str = "/org/logilinux/App";

struct Window(AppHandle);

#[zbus::interface(name = "org.logilinux.App")]
impl Window {
    async fn show(&self) {
        show_window(&self.0);
    }
}

pub fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Ask a copy that is already running to show its window. `false` when there is none.
pub async fn show_running_app() -> bool {
    let Ok(conn) = zbus::Connection::session().await else {
        return false;
    };
    conn.call_method(Some(NAME), PATH, Some(NAME), "Show", &())
        .await
        .is_ok()
}

/// Answer later copies for as long as the returned connection is kept.
pub async fn listen(app: AppHandle) -> zbus::Result<zbus::Connection> {
    zbus::connection::Builder::session()?
        .name(NAME)?
        .allow_name_replacements(false)
        .replace_existing_names(false)
        .serve_at(PATH, Window(app))?
        .build()
        .await
}
