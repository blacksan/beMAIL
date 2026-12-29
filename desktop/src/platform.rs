//! The few things that differ by operating system.

use bemail_engine::{EventId, MessageRow};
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

fn notification(title: &str, body: &str) -> notify_rust::Notification {
    // macOS shows notifications in the name of an installed app. Named here, so that the
    // library does not go looking for one with AppleScript.
    #[cfg(target_os = "macos")]
    {
        static NAMED: std::sync::Once = std::sync::Once::new();
        NAMED.call_once(|| {
            if let Err(error) = notify_rust::set_application("io.github.blacksan.bemail") {
                eprintln!("notifications will not carry beMAIL's name: {error}");
            }
        });
    }
    // Linux notification servers read a little markup in the body.
    let body = if cfg!(target_os = "linux") {
        crate::html::escape(body)
    } else {
        body.into()
    };
    let mut notification = notify_rust::Notification::new();
    notification.appname("beMAIL").summary(title).body(&body);
    notification
}

/// Blocks while the system takes it, so call it off the UI thread.
pub fn notify(rows: &[MessageRow]) {
    for (title, body) in summaries(rows) {
        if let Err(error) = notification(&title, &body).show() {
            eprintln!("could not show a notification: {error}");
        }
    }
}

/// Shows a calendar reminder and passes `event` on if it is clicked. The answer can take as
/// long as the user does, so each has a thread of its own.
pub fn remind(
    title: &str,
    body: &str,
    event: (EventId, i64),
    clicked: async_channel::Sender<(EventId, i64)>,
) {
    use notify_rust::{NotificationResponse, Timeout};

    let mut notification = notification(title, body);
    // It stays until it has been seen, where the system allows that.
    notification.timeout(Timeout::Never);
    // What clicking the notification itself is called on Linux. Elsewhere it would be a button.
    #[cfg(target_os = "linux")]
    notification.action("default", "Open");
    let started = std::thread::Builder::new()
        .name("bemail-reminder".into())
        .spawn(move || {
            let answered = notification.show().and_then(|shown| {
                shown.wait_for_response(|answer: &NotificationResponse| {
                    if matches!(
                        answer,
                        NotificationResponse::Default | NotificationResponse::Action(_)
                    ) {
                        let _ = clicked.try_send(event);
                    }
                })
            });
            if let Err(error) = answered {
                eprintln!("could not show a reminder: {error}");
            }
        });
    if let Err(error) = started {
        eprintln!("could not show a reminder: {error}");
    }
}
