//! `--smoke`: drives the real window with demo mail, measures, and writes a JSON report.

mod listener;
mod metrics;
mod web;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use bemail_engine::MessageId;
use gpui_kit::{AnyWindowHandle, App, AsyncApp, Context, Entity, ScrollStrategy, Window};
use serde::Serialize;

use crate::demo;
use crate::settings::ThemeChoice;
use crate::ui::showcase::Part;
use crate::ui::{Content, Mail, Screen};
use listener::Listener;
use metrics::{Summary, round, summarise};

const BULK: usize = 50_000;
const SCROLL_STEPS: usize = 300;
const ROWS_PER_STEP: usize = 5;
const WATCHDOG: Duration = Duration::from_secs(300);

pub struct Setup {
    out: PathBuf,
    pub data_dir: PathBuf,
    started: Instant,
    listener: Listener,
}

impl Setup {
    pub fn new(out: PathBuf, started: Instant) -> Result<Self> {
        let listener = Listener::start()?;
        let data_dir = std::env::temp_dir().join(format!("bemail-smoke-{}", std::process::id()));
        let report = out.clone();
        std::thread::spawn(move || {
            std::thread::sleep(WATCHDOG);
            let _ = std::fs::write(
                &report,
                "{\n  \"passed\": false,\n  \"failures\": [\"smoke test hung\"]\n}\n",
            );
            eprintln!("smoke test hung");
            std::process::exit(2);
        });
        Ok(Self {
            out,
            data_dir,
            started,
            listener,
        })
    }

    pub fn options(&self) -> demo::Options {
        demo::Options {
            bulk: BULK,
            beacon: self.listener.base.clone(),
            ..Default::default()
        }
    }
}

#[derive(Serialize, Default)]
struct Report {
    passed: bool,
    failures: Vec<String>,
    os: &'static str,
    arch: &'static str,
    build: &'static str,
    display_backend: String,
    software_rendering: Option<bool>,
    window: String,
    first_frame_ms: f64,
    first_list_ms: f64,
    resident_mb_after_first_list: Option<f64>,
    resident_mb_at_end: Option<f64>,
    web_engine_processes_mb_at_end: Option<f64>,
    messages: usize,
    scroll_frame_interval: Summary,
    placeholder_rows_drawn: u64,
    search_applied: Summary,
    /// Time creating the web view blocked the UI thread, once per run.
    webview_create_ms: Option<f64>,
    html: Vec<web::SampleResult>,
    hostile: Option<web::Hostile>,
    web_view_hidden_for_plain_text: bool,
    web_view_hidden_under_menu: bool,
    web_view_hidden_on_other_screens: bool,
    editor_window_opened: bool,
    /// Until the calendar's events were read.
    calendar_ms: f64,
    event_opened: bool,
    event_form_opened: bool,
}

/// The window and its state, from the driving task.
struct Driver {
    window: AnyWindowHandle,
    mail: Entity<Mail>,
}

impl Driver {
    fn update<R>(
        &self,
        cx: &mut AsyncApp,
        f: impl FnOnce(&mut Mail, &mut Window, &mut Context<Mail>) -> R,
    ) -> Result<R> {
        let mail = self.mail.clone();
        self.window.update(cx, |_, window, cx| {
            mail.update(cx, |m, cx| f(m, window, cx))
        })
    }

    async fn wait(
        &self,
        cx: &mut AsyncApp,
        what: &str,
        mut done: impl FnMut(&Mail, &App) -> bool,
    ) -> Result<()> {
        let start = Instant::now();
        loop {
            if self.update(cx, |m, _, cx| done(m, cx))? {
                return Ok(());
            }
            if start.elapsed() > Duration::from_secs(30) {
                bail!("timed out waiting for {what}");
            }
            sleep(cx, 2).await;
        }
    }

    async fn open(&self, cx: &mut AsyncApp, id: MessageId) -> Result<()> {
        self.update(cx, |m, window, cx| {
            m.selection.click(&[id], id, crate::selection::Click::One);
            m.open(id, window, cx);
        })?;
        self.wait(cx, "the message to open", |m, _| {
            m.message.as_ref().is_some_and(|msg| msg.row.id == id)
        })
        .await
    }

    /// Resolves at the next frame request from the platform.
    async fn next_frame(&self, cx: &mut AsyncApp) -> Result<Instant> {
        let (tx, rx) = async_channel::bounded(1);
        self.window.update(cx, |_, window, _| {
            window.on_next_frame(move |_, _| {
                let _ = tx.try_send(Instant::now());
            });
            window.refresh();
        })?;
        Ok(rx.recv().await?)
    }

    async fn wait_for_web(&self, cx: &mut AsyncApp, what: &str) -> Result<()> {
        self.wait(cx, what, |m, cx| {
            m.web_shown() && m.webview.as_ref().is_some_and(|w| w.read(cx).visible())
        })
        .await
    }

    fn web_visible(&self, cx: &mut AsyncApp) -> Result<bool> {
        self.update(cx, |m, _, cx| {
            m.webview.as_ref().is_some_and(|w| w.read(cx).visible())
        })
    }
}

async fn sleep(cx: &mut AsyncApp, ms: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(ms))
        .await;
}

fn ms(duration: Duration) -> f64 {
    round(duration.as_secs_f64() * 1000.)
}

pub fn run(
    setup: Setup,
    xwayland: bool,
    window: AnyWindowHandle,
    mail: Entity<Mail>,
    cx: &mut App,
) {
    cx.spawn(async move |cx| {
        let driver = Driver { window, mail };
        let mut report = Report {
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
            build: if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            },
            ..Default::default()
        };
        if let Err(error) = drive(&setup, xwayland, &driver, &mut report, cx).await {
            report.failures.push(format!("{error:#}"));
        }
        report.resident_mb_at_end = metrics::resident_mb();
        report.web_engine_processes_mb_at_end = metrics::children_resident_mb();
        report.passed = report.failures.is_empty();

        let json = serde_json::to_string_pretty(&report).unwrap_or_default();
        let written = std::fs::write(&setup.out, json + "\n");
        let _ = std::fs::remove_dir_all(&setup.data_dir);
        for failure in &report.failures {
            eprintln!("smoke: {failure}");
        }
        if let Err(error) = &written {
            eprintln!("smoke: cannot write {}: {error}", setup.out.display());
        }
        // `quit` cannot set an exit code.
        std::process::exit(i32::from(!(report.passed && written.is_ok())));
    })
    .detach();
}

async fn drive(
    setup: &Setup,
    xwayland: bool,
    driver: &Driver,
    report: &mut Report,
    cx: &mut AsyncApp,
) -> Result<()> {
    driver.next_frame(cx).await?;
    report.first_frame_ms = ms(setup.started.elapsed());
    driver
        .wait(cx, "the first list", |m, _| {
            m.view_applied > 0 && !m.ids.is_empty() && m.message.is_some()
        })
        .await?;
    driver.next_frame(cx).await?;
    report.first_list_ms = ms(setup.started.elapsed());
    report.resident_mb_after_first_list = metrics::resident_mb();

    let (compositor, gpu, viewport, scale) = driver.window.update(cx, |_, window, cx| {
        (
            cx.compositor_name(),
            window.gpu_specs(),
            window.viewport_size(),
            window.scale_factor(),
        )
    })?;
    report.display_backend = match compositor {
        "" => std::env::consts::OS.to_string(),
        "X11" if xwayland => "x11 (XWayland)".into(),
        name => name.to_lowercase(),
    };
    report.software_rendering = gpu.map(|g| g.is_software_emulated);
    report.window = format!(
        "{:.0}x{:.0} at scale {scale}",
        f32::from(viewport.width),
        f32::from(viewport.height)
    );

    let ids = driver.update(cx, |m, _, _| m.ids.clone())?;
    report.messages = ids.len();
    // A plain-text message near the top.
    let (service, query) = driver.update(cx, |m, _, cx| (m.service.clone(), m.query(cx)))?;
    let mut plain = None;
    for id in ids.iter().take(10) {
        if service.message(*id)?.html.is_none() {
            plain = Some(*id);
            break;
        }
    }
    let plain = plain.ok_or_else(|| anyhow!("no plain message near the top"))?;
    let mut samples = Vec::new();
    for id in service.list(&bemail_engine::Query {
        search: "HTML".into(),
        ..query
    })? {
        let message = service.message(id)?;
        if let Some(source) = message.html {
            samples.push((id, message.row.subject, source));
        }
    }

    web::check(setup, driver, report, samples, plain, cx).await?;
    overlays(driver, report, cx).await?;
    scroll(driver, report, ids.len(), cx).await?;
    search(driver, report, cx).await?;
    calendar(driver, report, cx).await?;
    editor(driver, report, plain, cx).await
}

/// The web view is above everything GPUI draws, so it must go when something opens.
async fn overlays(driver: &Driver, report: &mut Report, cx: &mut AsyncApp) -> Result<()> {
    let html = report.html.iter().position(|s| s.webview_loaded);
    if html.is_none() {
        return Ok(());
    }
    let id = driver.update(cx, |m, _, cx| {
        let query = bemail_engine::Query {
            search: "HTML".into(),
            ..m.query(cx)
        };
        m.service.list(&query).map(|ids| ids.first().copied())
    })??;
    let id = id.ok_or_else(|| anyhow!("no HTML message"))?;
    driver.open(cx, id).await?;
    driver.wait_for_web(cx, "HTML mail in the web view").await?;

    // Colours change on the open message, with the web view away until the page is made.
    let dark = driver.update(cx, |m, _, _| m.theme.dark)?;
    for theme in [ThemeChoice::Dark, ThemeChoice::Light] {
        driver.update(cx, |m, window, cx| m.set_theme_choice(theme, window, cx))?;
        driver.wait_for_web(cx, "the mail in the new theme").await?;
    }
    driver.update(cx, |m, window, cx| {
        m.set_theme_choice(ThemeChoice::Dark, window, cx);
        m.toggle_original_colours(window, cx);
    })?;
    driver
        .wait_for_web(cx, "the mail in its original colours")
        .await?;
    driver.update(cx, |m, window, cx| {
        m.toggle_original_colours(window, cx);
        let before = if dark {
            ThemeChoice::Dark
        } else {
            ThemeChoice::Light
        };
        m.set_theme_choice(before, window, cx);
    })?;
    driver
        .wait_for_web(cx, "the mail in the app's colours")
        .await?;

    driver.update(cx, |m, window, cx| {
        // Over the middle of the page, so the menu cannot keep off it.
        let at = m
            .webview
            .as_ref()
            .map(|view| view.read(cx).bounds().center())
            .unwrap_or_default();
        m.open_move_menu(at, window, cx)
    })?;
    driver.next_frame(cx).await?;
    sleep(cx, 100).await;
    report.web_view_hidden_under_menu = !driver.web_visible(cx)?;
    driver.update(cx, |m, window, cx| m.close_overlay(window, cx))?;
    driver.next_frame(cx).await?;
    sleep(cx, 100).await;
    if !report.web_view_hidden_under_menu {
        report
            .failures
            .push("the web view stayed above a menu".into());
    }
    if !driver.web_visible(cx)? {
        report
            .failures
            .push("the web view did not come back after the menu".into());
    }

    driver.update(cx, |m, window, cx| m.set_up_phone(window, cx))?;
    driver.next_frame(cx).await?;
    sleep(cx, 100).await;
    if driver.web_visible(cx)? {
        report
            .failures
            .push("the web view stayed above \"Set up a phone\"".into());
    }
    driver.update(cx, |m, window, cx| m.close_overlay(window, cx))?;

    driver.update(cx, |m, _, cx| {
        m.screen = Screen::Settings;
        cx.notify();
    })?;
    driver.next_frame(cx).await?;
    sleep(cx, 100).await;
    report.web_view_hidden_on_other_screens = !driver.web_visible(cx)?;
    driver.update(cx, |m, _, cx| {
        m.screen = Screen::Mail;
        cx.notify();
    })?;
    if !report.web_view_hidden_on_other_screens {
        report
            .failures
            .push("the web view stayed above Settings".into());
    }
    Ok(())
}

async fn scroll(driver: &Driver, report: &mut Report, len: usize, cx: &mut AsyncApp) -> Result<()> {
    let placeholders = driver.update(cx, |m, _, _| m.placeholders_drawn)?;
    let mut intervals = Vec::new();
    let mut last = driver.next_frame(cx).await?;
    for i in 1..=SCROLL_STEPS {
        driver.update(cx, |m, _, cx| {
            let row = (i * ROWS_PER_STEP).min(len - 1);
            m.scroll.scroll_to_item(row, ScrollStrategy::Top);
            cx.notify();
        })?;
        let now = driver.next_frame(cx).await?;
        intervals.push((now - last).as_secs_f64() * 1000.);
        last = now;
    }
    report.scroll_frame_interval = summarise(intervals);
    report.placeholder_rows_drawn =
        driver.update(cx, |m, _, _| m.placeholders_drawn)? - placeholders;
    Ok(())
}

async fn search(driver: &Driver, report: &mut Report, cx: &mut AsyncApp) -> Result<()> {
    let mut applied = Vec::new();
    let mut found = Vec::new();
    for term in ["venue", "invoice", "mori", "a", "zzzqqq"] {
        let start = Instant::now();
        driver.update(cx, |m, window, cx| {
            m.search
                .update(cx, |input, cx| input.set_value(term, window, cx));
            m.refresh_view(true, cx);
        })?;
        driver
            .wait(cx, "search results", |m, _| !m.view_pending())
            .await?;
        applied.push(start.elapsed().as_secs_f64() * 1000.);
        found.push(driver.update(cx, |m, _, _| m.ids.len())?);
    }
    driver.update(cx, |m, window, cx| {
        m.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        m.refresh_view(true, cx);
    })?;
    if found.first() == Some(&0) || found.last() != Some(&0) {
        bail!("search returned the wrong results: {found:?}");
    }
    report.search_applied = summarise(applied);
    Ok(())
}

/// The calendar, one of its events and the form for a new one.
async fn calendar(driver: &Driver, report: &mut Report, cx: &mut AsyncApp) -> Result<()> {
    let start = Instant::now();
    driver.update(cx, |m, window, cx| m.show_part(Part::Calendar, window, cx))?;
    driver
        .wait(cx, "the calendar", |m, cx| {
            m.calendar.as_ref().is_some_and(|c| c.read(cx).is_loaded())
        })
        .await?;
    driver.next_frame(cx).await?;
    report.calendar_ms = ms(start.elapsed());
    sleep(cx, 100).await;
    if driver.web_visible(cx)? {
        report
            .failures
            .push("the web view stayed above the calendar".into());
    }
    let pane = |m: &Mail, cx: &App| {
        let calendar = m.calendar.as_ref()?.read(cx);
        let pane = calendar.pane()?.read(cx);
        Some((pane.is_shown(), pane.is_editing()))
    };
    for (part, wanted) in [
        (Part::Event, (true, false)),
        (Part::Week, (true, false)),
        (Part::EventForm, (false, true)),
    ] {
        driver.update(cx, |m, window, cx| m.show_part(part, window, cx))?;
        driver
            .wait(cx, &format!("{part:?} in the calendar"), |m, cx| {
                pane(m, cx) == Some(wanted)
            })
            .await?;
        // Drawn, not only made.
        driver.next_frame(cx).await?;
        driver.next_frame(cx).await?;
        match part {
            Part::EventForm => report.event_form_opened = true,
            _ => report.event_opened = true,
        }
    }
    driver.update(cx, |m, window, cx| {
        m.show_part(Part::Calendars, window, cx);
    })?;
    driver.next_frame(cx).await?;
    driver.update(cx, |m, _, cx| {
        m.screen = Screen::Mail;
        cx.notify();
    })?;
    Ok(())
}

/// Reply opens a second window that holds what was typed in the quick reply bar.
async fn editor(
    driver: &Driver,
    report: &mut Report,
    plain: MessageId,
    cx: &mut AsyncApp,
) -> Result<()> {
    const TYPED: &str = "carried over from the quick reply";
    driver.open(cx, plain).await?;
    driver.update(cx, |m, window, cx| {
        m.quick
            .update(cx, |quick, cx| quick.set_value(TYPED, window, cx));
        m.reply(false, cx);
    })?;
    driver
        .wait(cx, "the editor window", |m, _| {
            m.composers.iter().any(|c| c.upgrade().is_some())
        })
        .await?;
    let carried = driver.update(cx, |m, _, cx| {
        m.composers
            .iter()
            .filter_map(|c| c.upgrade())
            .any(|c| c.read(cx).draft(cx).text.starts_with(TYPED))
    })?;
    report.editor_window_opened = carried;
    if !carried {
        report
            .failures
            .push("the editor did not receive the quick reply text".into());
    }
    let content_is_text = driver.update(cx, |m, _, _| matches!(m.content, Content::Text))?;
    if !content_is_text {
        report
            .failures
            .push("plain mail was not drawn as text".into());
    }
    Ok(())
}
