//! beMAIL for Windows, macOS and Linux.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod accountform;
mod calendar_view;
mod css;
mod demo;
mod eventform;
mod format;
mod html;
mod icons;
mod mail;
mod paging;
mod platform;
mod reminders;
mod richtext;
mod selection;
mod service;
mod settings;
mod smoke;
mod suggest;
mod theme;
mod transfer;
mod ui;
mod webview;

use std::borrow::Cow;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyWindowHandle, App, Bounds, Context, Entity, QuitMode, TitlebarOptions, WeakEntity, Window,
    WindowBounds, WindowDecorations, WindowOptions, div, point, px, size,
};

use crate::settings::{Settings, ThemeChoice};
use crate::ui::showcase::Part;
use crate::ui::widgets::{Kind, pill};
use crate::ui::{Config, Layout, Mail, Quit};

pub const FONT: &str = "Outfit";
/// Static weights cut from `design/fonts/outfit_variable.ttf` (`assets/gen_fonts.py`).
const FONT_FILES: [&[u8]; 6] = [
    include_bytes!("../assets/fonts/Outfit-Regular.ttf"),
    include_bytes!("../assets/fonts/Outfit-Medium.ttf"),
    include_bytes!("../assets/fonts/Outfit-SemiBold.ttf"),
    include_bytes!("../assets/fonts/Outfit-Bold.ttf"),
    include_bytes!("../assets/fonts/Outfit-Italic.ttf"),
    include_bytes!("../assets/fonts/Outfit-BoldItalic.ttf"),
];

const USAGE: &str = "usage: bemail [mailto:address] [--demo] [--demo-empty] [--demo-offline] \
[--demo-conflict] [--demo-bulk N] [--layout mac|windows|linux] [--theme light|dark] [--data-dir DIR] \
[--search TEXT] [--phone] \
[--show calendar|week|event|event-form|calendars|suggestions|original-colours|mail-menu] [--smoke OUT.json]";

#[derive(Default)]
struct Args {
    demo: bool,
    options: demo::Options,
    layout: Option<Layout>,
    theme: Option<ThemeChoice>,
    data_dir: Option<PathBuf>,
    smoke: Option<PathBuf>,
    mailto: Option<String>,
    search: Option<String>,
    phone: bool,
    show: Option<Part>,
}

fn parse_args(args: impl IntoIterator<Item = std::ffi::OsString>) -> Result<Args> {
    let mut parsed = Args::default();
    let mut rest = args.into_iter();
    while let Some(arg) = rest.next() {
        let mut value = |name: &str| {
            rest.next()
                .with_context(|| format!("{name} needs a value\n{USAGE}"))
        };
        match arg.to_str() {
            Some("--demo") => parsed.demo = true,
            Some("--demo-empty") => {
                parsed.demo = true;
                parsed.options.empty = true;
            }
            Some("--demo-offline") => {
                parsed.demo = true;
                parsed.options.offline = true;
            }
            Some("--demo-conflict") => {
                parsed.demo = true;
                parsed.options.conflict = true;
            }
            Some("--demo-bulk") => {
                parsed.demo = true;
                parsed.options.bulk = value("--demo-bulk")?
                    .to_str()
                    .and_then(|n| n.parse().ok())
                    .context("--demo-bulk needs a number")?;
            }
            Some("--layout") => {
                parsed.layout = Some(match value("--layout")?.to_str() {
                    Some("mac") => Layout::Mac,
                    Some("windows") => Layout::Windows,
                    Some("linux") => Layout::Linux,
                    _ => anyhow::bail!("{USAGE}"),
                });
            }
            Some("--theme") => {
                parsed.theme = Some(match value("--theme")?.to_str() {
                    Some("light") => ThemeChoice::Light,
                    Some("dark") => ThemeChoice::Dark,
                    _ => anyhow::bail!("{USAGE}"),
                });
            }
            Some("--data-dir") => parsed.data_dir = Some(value("--data-dir")?.into()),
            Some("--search") => {
                parsed.search = Some(value("--search")?.to_string_lossy().into_owned());
            }
            Some("--phone") => parsed.phone = true,
            Some("--show") => {
                parsed.demo = true;
                let part = value("--show")?.to_str().and_then(Part::named);
                parsed.show = Some(part.context(USAGE)?);
            }
            Some("--smoke") => parsed.smoke = Some(value("--smoke")?.into()),
            Some(url) if url.to_ascii_lowercase().starts_with("mailto:") => {
                parsed.mailto = Some(url.to_string());
            }
            // macOS passes a process serial number when the Finder starts an app.
            Some(other) if other.starts_with("-psn_") => {}
            _ => anyhow::bail!("{USAGE}"),
        }
    }
    Ok(parsed)
}

fn window_options(layout: Layout, saved: Option<(f32, f32)>, cx: &mut App) -> WindowOptions {
    let (width, height) = saved.unwrap_or((1440., 900.));
    let lights = if layout == Layout::Mac {
        point(px(34.), px(33.))
    } else {
        point(px(20.), px(22.))
    };
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(width.max(1100.)), px(height.max(640.))),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("beMAIL".into()),
            // Keeps the native traffic lights on macOS and drops the Windows caption.
            appears_transparent: true,
            traffic_light_position: Some(lights),
        }),
        window_decorations: cfg!(target_os = "linux").then_some(WindowDecorations::Client),
        window_min_size: Some(size(px(1100.), px(640.))),
        app_id: Some("bemail".into()),
        ..Default::default()
    }
}

/// The main window's state, for quitting.
struct MainMail(WeakEntity<Mail>, AnyWindowHandle);

impl gpui_kit::Global for MainMail {}

struct Quitting;

impl gpui_kit::Global for Quitting {}

/// Keeps what is being written, takes the windows away at once and then stops the engine,
/// which can wait on a slow connection.
fn quit(cx: &mut App) {
    if cx.has_global::<Quitting>() {
        return;
    }
    cx.set_global(Quitting);
    let mail = cx
        .try_global::<MainMail>()
        .and_then(|main| main.0.upgrade());
    let mut flushes = Vec::new();
    let mut service = None;
    if let Some(mail) = mail {
        let composers = mail.read(cx).composers.clone();
        for composer in composers {
            if let Ok(done) = composer.update(cx, |composer, cx| composer.flush(cx)) {
                flushes.push(done);
            }
        }
        service = Some(mail.read(cx).service.clone());
    }
    for window in cx.windows() {
        window
            .update(cx, |_, window, _| window.remove_window())
            .ok();
    }
    cx.spawn(async move |cx| {
        cx.background_executor()
            .spawn(async move {
                for done in flushes {
                    let _ = done.recv().await;
                }
                if let Some(service) = service {
                    service.shutdown();
                }
            })
            .await;
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// Quits, unless the main window has something to ask first.
fn quit_if_free(cx: &mut App) {
    let main = cx
        .try_global::<MainMail>()
        .and_then(|main| Some((main.0.upgrade()?, main.1)));
    let free = main.is_none_or(|(mail, window)| {
        window
            .update(cx, |_, window, cx| {
                mail.update(cx, |mail, cx| mail.may_close(window, cx))
            })
            .unwrap_or(true)
    });
    if free {
        quit(cx);
    }
}

/// Closing this window ends the app, editor windows included.
fn quit_with(window: AnyWindowHandle, mail: &Entity<Mail>, cx: &mut App) {
    let main = window.window_id();
    cx.set_global(MainMail(mail.downgrade(), window));
    cx.on_window_closed(move |cx, id| {
        if id == main {
            quit(cx);
        }
    })
    .detach();
}

pub fn open_main_window(
    config: Config,
    cx: &mut App,
    opened: impl FnOnce(AnyWindowHandle, Entity<Mail>, &mut App) + 'static,
) {
    let options = window_options(config.layout, config.settings.window, cx);
    let task = gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| Mail::new(config, window, cx))
    });
    cx.spawn(async move |cx| match task.await {
        Ok((window, mail)) => {
            cx.update(|cx| {
                quit_with(window, &mail, cx);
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

/// Shown when the mail on this computer cannot be opened.
struct NoEngine {
    reason: String,
    /// Taken by the button that opens the demo instead.
    demo: Option<Config>,
}

impl Render for NoEngine {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::Theme::new(true);
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(14.))
            .p(px(24.))
            .bg(t.bg)
            .text_color(t.ink)
            .font_family(FONT)
            .child(gpui_kit::img(icons::mark()).size(px(64.)))
            .child(
                div()
                    .text_size(px(20.))
                    .child("beMAIL could not open your mail"),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .text_color(t.mut_)
                    .child(self.reason.clone()),
            )
            .child(
                pill(&t, "open-demo", "Open demo mail", None, Kind::Primary).on_click(cx.listener(
                    |this, _, window, cx| {
                        let Some(config) = this.demo.take() else {
                            return;
                        };
                        let old = window.window_handle();
                        open_main_window(config, cx, move |new, mail, cx| {
                            // The new window first, so closing this one does not end the app.
                            old.update(cx, |_, window, _| window.remove_window()).ok();
                            start(new, mail, None, false, None, cx);
                        });
                    },
                )),
            )
    }
}

fn open_no_engine_window(reason: String, demo: Config, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(520.), px(360.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("beMAIL".into()),
            ..Default::default()
        }),
        app_id: Some("bemail".into()),
        ..Default::default()
    };
    let task = gpui_kit::open_window(options, cx, move |_, cx| {
        cx.new(|_| NoEngine {
            reason,
            demo: Some(demo),
        })
    });
    cx.spawn(async move |cx| match task.await {
        Ok((window, _)) => {
            cx.update(|cx| {
                let first = window.window_id();
                cx.on_window_closed(move |cx, id| {
                    // Only while it is still the one window.
                    if id == first && cx.windows().is_empty() {
                        cx.quit();
                    }
                })
                .detach();
                cx.activate(true);
            });
        }
        Err(error) => {
            eprintln!("could not open the window: {error:#}");
            std::process::exit(1);
        }
    })
    .detach();
}

/// What happens once the main window is up.
fn start(
    window: AnyWindowHandle,
    mail: Entity<Mail>,
    mailto: Option<String>,
    phone: bool,
    show: Option<Part>,
    cx: &mut App,
) {
    cx.activate(true);
    if let Some(url) = mailto {
        mail.update(cx, |mail, cx| mail.compose_mailto(&url, cx));
    }
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(400))
            .await;
        window
            .update(cx, |_, window, cx| {
                mail.update(cx, |mail, cx| {
                    mail.warm_webview(window, cx);
                    if phone {
                        mail.set_up_phone(window, cx);
                    }
                    if let Some(part) = show {
                        mail.show_part(part, window, cx);
                    }
                });
            })
            .ok();
        // Links handed over by the system while running.
        while let Ok(url) = cx
            .update(|cx| cx.global::<OpenUrls>().0.clone())
            .recv()
            .await
        {
            mail.update(cx, |mail, cx| mail.compose_mailto(&url, cx));
        }
    })
    .detach();
}

struct OpenUrls(async_channel::Receiver<String>);

impl gpui_kit::Global for OpenUrls {}

#[cfg(target_os = "macos")]
fn menus(cx: &mut App) {
    use gpui_kit::{Menu, MenuItem};

    cx.set_menus([
        Menu::new("beMAIL").items([
            MenuItem::action("Settings\u{2026}", ui::OpenSettings),
            MenuItem::separator(),
            MenuItem::action("Quit beMAIL", Quit),
        ]),
        Menu::new("Message").items([
            MenuItem::action("New message", ui::NewMessage),
            MenuItem::action("Reply", ui::Reply),
            MenuItem::action("Reply to all", ui::ReplyAll),
            MenuItem::action("Forward", ui::Forward),
            MenuItem::separator(),
            MenuItem::action("Archive", ui::Archive),
            MenuItem::action("Check mail", ui::CheckMail),
        ]),
        Menu::new("Calendar").items([MenuItem::action("Show calendar", ui::OpenCalendar)]),
    ]);
}

#[cfg(not(target_os = "macos"))]
fn menus(_: &mut App) {}

fn main() -> Result<()> {
    let started = Instant::now();
    let args = parse_args(std::env::args_os().skip(1))?;
    let display = platform::display();
    let xwayland = display.xwayland;

    let smoke = match &args.smoke {
        Some(out) => Some(smoke::Setup::new(out.clone(), started)?),
        None => None,
    };
    let root = match &smoke {
        Some(smoke) => smoke.data_dir.clone(),
        None => args.data_dir.clone().unwrap_or_else(settings::data_dir),
    };

    // Without `--demo` the real engine is the only thing that will do.
    let real = if args.demo || smoke.is_some() {
        None
    } else {
        Some(service::engine(&root))
    };
    let (service, is_demo, failed) = match real {
        Some(Ok(service)) => (service, false, None),
        other => {
            let mut options = args.options.clone();
            if let Some(smoke) = &smoke {
                options = smoke.options();
            }
            let service: service::Service = service::demo(options);
            (service, true, other.and_then(|r| r.err()))
        }
    };
    // Demo mail keeps its settings apart from the real ones.
    let data_dir = if is_demo { root.join("demo") } else { root };
    let settings_path = data_dir.join("settings.json");
    let mut settings = Settings::load(&settings_path);
    if smoke.is_some() {
        settings.window = None;
    }
    let config = Config {
        service,
        demo: is_demo,
        layout: args.layout.unwrap_or_else(Layout::native),
        settings,
        settings_path: smoke.is_none().then_some(settings_path),
        theme: args.theme,
        data_dir,
        no_webview: display.no_webview,
        external: smoke.is_none(),
        search: args.search,
    };
    let mailto = args.mailto;
    let (phone, show) = (args.phone, args.show);

    let (urls, opened_urls) = async_channel::unbounded();
    let application = display.application.with_assets(icons::Assets);
    application.on_open_urls(move |list| {
        for url in list {
            if url.to_ascii_lowercase().starts_with("mailto:") {
                let _ = urls.try_send(url);
            }
        }
    });
    application.run(move |cx| {
        gpui_kit::init(cx);
        cx.set_global(OpenUrls(opened_urls));
        if let Err(error) = cx
            .text_system()
            .add_fonts(FONT_FILES.map(Cow::Borrowed).to_vec())
        {
            eprintln!("could not load the Outfit font: {error:#}");
        }
        ui::bind_keys(cx);
        // Quitting is done by `quit`, not by the last window going.
        cx.set_quit_mode(QuitMode::Explicit);
        // Deferred: the action arrives from inside a window that is about to go.
        cx.on_action(|_: &Quit, cx| cx.defer(quit_if_free));
        // The system can also end the app, as from the macOS dock.
        cx.on_app_quit(|cx| {
            let service = cx
                .try_global::<MainMail>()
                .and_then(|main| main.0.upgrade())
                .map(|mail| mail.read(cx).service.clone());
            if let Some(service) = service {
                cx.hide();
                service.shutdown();
            }
            async {}
        })
        .detach();
        menus(cx);
        match failed {
            Some(error) => open_no_engine_window(error.to_string(), config, cx),
            None => open_main_window(config, cx, move |window, mail, cx| match smoke {
                Some(smoke) => {
                    cx.activate(true);
                    smoke::run(smoke, xwayland, window, mail, cx);
                }
                None => start(window, mail, mailto, phone, show, cx),
            }),
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args> {
        parse_args(args.iter().map(Into::into))
    }

    #[test]
    fn arguments() {
        let args = parse(&["--demo", "--layout", "mac", "mailto:a@example.com"]).expect("parse");
        assert!(args.demo);
        assert_eq!(args.layout, Some(Layout::Mac));
        assert_eq!(args.mailto.as_deref(), Some("mailto:a@example.com"));
        assert!(parse(&["--layout", "amiga"]).is_err());
        assert!(parse(&["--smoke"]).is_err());
        assert_eq!(
            parse(&["--show", "week"]).expect("parse").show,
            Some(Part::Week)
        );
        assert!(parse(&["--show", "moon"]).is_err());
    }
}
