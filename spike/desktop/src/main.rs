//! beMAIL desktop spike: is GPUI good enough for the desktop apps?

mod app;
mod compose;
mod html;
mod icons;
mod samples;
mod smoke;
mod store;
mod theme;
mod webview;

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context as _, Result};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Application, Bounds, Entity, TitlebarOptions, WindowBounds,
    WindowDecorations, WindowOptions, point, px, size,
};

use crate::app::{Config, Mail, SharedStore};
use crate::store::Store;

pub const FONT: &str = "Outfit";
/// Static weights cut from `design/fonts/outfit_variable.ttf` (`assets/gen_fonts.py`).
const FONT_FILES: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/Outfit-Regular.ttf"),
    include_bytes!("../assets/fonts/Outfit-Medium.ttf"),
    include_bytes!("../assets/fonts/Outfit-SemiBold.ttf"),
];
const MESSAGES: usize = 50_000;

struct Args {
    light: bool,
    smoke: Option<PathBuf>,
}

fn parse_args() -> Result<Args> {
    let mut args = Args {
        light: false,
        smoke: None,
    };
    let mut rest = std::env::args_os().skip(1);
    while let Some(arg) = rest.next() {
        match arg.to_str() {
            Some("--light") => args.light = true,
            Some("--smoke") => {
                args.smoke = Some(rest.next().context("--smoke needs an output path")?.into());
            }
            _ => anyhow::bail!("usage: bemail-desktop-spike [--light] [--smoke <out.json>]"),
        }
    }
    Ok(args)
}

/// Which display server GPUI should use, decided before anything connects to one.
struct Display {
    application: Application,
    no_webview: Option<String>,
    /// A Wayland session where the app chose XWayland.
    xwayland: bool,
}

#[cfg(target_os = "linux")]
fn display() -> Display {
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
fn display() -> Display {
    Display {
        application: gpui_kit::application(),
        no_webview: None,
        xwayland: false,
    }
}

/// The sample database, kept in the temp directory between runs.
fn cached_store() -> Result<PathBuf> {
    let path = std::env::temp_dir().join(format!(
        "bemail-spike-v{}-{MESSAGES}.db",
        store::SEED_VERSION
    ));
    let ready = path.exists()
        && Store::open(&path)
            .and_then(|s| s.total())
            .is_ok_and(|n| n >= MESSAGES as i64);
    if !ready {
        // Seed beside it and rename, so an interrupted run leaves no half file.
        let partial = path.with_extension(format!("{}.part", std::process::id()));
        store::seed(
            &partial,
            &store::Seed {
                count: MESSAGES,
                beacon: "http://tracker.example.com",
            },
        )?;
        std::fs::rename(&partial, &path)?;
    }
    Ok(path)
}

pub fn open_main_window(
    store: SharedStore,
    config: Config,
    cx: &mut App,
    opened: impl FnOnce(AnyWindowHandle, Entity<Mail>, &mut App) + 'static,
) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1440.), px(900.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("beMAIL".into()),
            // Keeps the native traffic lights on macOS and drops the Windows caption.
            appears_transparent: true,
            traffic_light_position: Some(point(px(20.), px(22.))),
        }),
        window_decorations: cfg!(target_os = "linux").then_some(WindowDecorations::Client),
        window_min_size: Some(size(px(1100.), px(640.))),
        app_id: Some("bemail-spike".into()),
        ..Default::default()
    };
    let task = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| Mail::new(store, config, window, cx))
    });
    cx.spawn(async move |cx| match task.await {
        Ok((window, mail)) => {
            cx.update(|cx| {
                // Closing the main window ends the app, compose windows included.
                let main_id = window.window_id();
                cx.on_window_closed(move |cx, id| {
                    if id == main_id {
                        cx.quit();
                    }
                })
                .detach();
                opened(window, mail, cx);
            });
        }
        Err(error) => {
            eprintln!("could not open the window: {error:#}");
            std::process::exit(1);
        }
    })
    .detach();
}

fn main() -> Result<()> {
    let started = Instant::now();
    let args = parse_args()?;
    let display = display();

    let smoke = match &args.smoke {
        Some(out) => Some(smoke::Setup::new(out.clone(), started, MESSAGES)?),
        None => None,
    };
    let database = match &smoke {
        Some(smoke) => smoke.database.clone(),
        None => cached_store()?,
    };
    let store: SharedStore = Arc::new(Mutex::new(Store::open(&database)?));
    let config = Config {
        dark: !args.light,
        no_webview: display.no_webview,
        open_links: smoke.is_none(),
    };
    let xwayland = display.xwayland;

    display
        .application
        .with_assets(icons::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            if let Err(error) = cx
                .text_system()
                .add_fonts(FONT_FILES.map(Cow::Borrowed).to_vec())
            {
                eprintln!("could not load the Outfit font: {error:#}");
            }
            app::bind_keys(cx);
            open_main_window(store, config, cx, move |window, mail, cx| {
                cx.activate(true);
                if let Some(smoke) = smoke {
                    smoke::run(smoke, xwayland, window, mail, cx);
                } else {
                    cx.spawn(async move |cx| {
                        let pause = std::time::Duration::from_millis(400);
                        cx.background_executor().timer(pause).await;
                        window
                            .update(cx, |_, window, cx| {
                                mail.update(cx, |mail, cx| mail.warm_webview(window, cx));
                            })
                            .ok();
                    })
                    .detach();
                }
            });
        });
    Ok(())
}
