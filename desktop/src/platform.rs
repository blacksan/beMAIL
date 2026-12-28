//! The few things that differ by operating system.

use bemail_engine::MessageRow;
use gpui_kit::Application;

/// Which display server GPUI uses, decided before anything connects to one.
pub struct Display {
    pub application: Application,
    /// Why HTML mail cannot use a web view, if it cannot.
    pub no_webview: Option<String>,
    /// A Wayland session where the app chose XWayland.
    pub xwayland: bool,
}

#[cfg(target_os = "linux")]
pub fn display() -> Display {
    use gpui_kit::WindowingModes;

    let wayland_session = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    // DISPLAY can name a server that is not there, so try it.
    if x11rb::connect(None).is_ok() {
        // GTK and WebKit helper processes must stay on X11 too.
        // SAFETY: nothing else is running yet, so no other thread reads the environment.
        unsafe { std::env::set_var("GDK_BACKEND", "x11") };
        return Display {
            application: gpui_kit::platform::linux(WindowingModes::X11),
            no_webview: None,
            xwayland: wayland_session,
        };
    }
    Display {
        application: gpui_kit::platform::linux(WindowingModes::WAYLAND),
        no_webview: Some("the web view needs X11 or XWayland".into()),
        xwayland: false,
    }
}

#[cfg(not(target_os = "linux"))]
pub fn display() -> Display {
    Display {
        application: gpui_kit::application(),
        no_webview: None,
        xwayland: false,
    }
}

/// One notification per new message, or a count when many arrive at once.
fn summaries(rows: &[MessageRow]) -> Vec<(String, String)> {
    if rows.len() > 3 {
        return vec![("beMAIL".into(), format!("{} new messages", rows.len()))];
    }
    rows.iter()
        .filter(|row| row.unread)
        .map(|row| {
            (
                crate::format::name(&row.from).to_string(),
                row.subject.clone(),
            )
        })
        .collect()
}

/// Blocks while the system takes it, so call it off the UI thread.
pub fn notify(rows: &[MessageRow]) {
    for (title, body) in summaries(rows) {
        // Linux notification servers read a little markup in the body.
        let body = if cfg!(target_os = "linux") {
            crate::html::escape(&body)
        } else {
            body
        };
        let shown = notify_rust::Notification::new()
            .appname("beMAIL")
            .summary(&title)
            .body(&body)
            .show();
        if let Err(error) = shown {
            eprintln!("could not show a notification: {error}");
        }
    }
}
