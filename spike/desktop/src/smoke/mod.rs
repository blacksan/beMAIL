//! `--smoke`: drives the real window, measures, and writes a JSON report.

mod listener;
mod metrics;
mod web;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use gpui_kit::{AnyWindowHandle, App, AsyncApp, Context, Entity, ScrollStrategy, Window};
use serde::Serialize;

use crate::app::Mail;
use crate::store::{self, Store, ViewQuery};
use listener::Listener;
use metrics::{Summary, round, summarise};

const SCROLL_STEPS: usize = 600;
const ROWS_PER_STEP: usize = 5;
const WATCHDOG: Duration = Duration::from_secs(300);

pub struct Setup {
    out: PathBuf,
    pub database: PathBuf,
    started: Instant,
    seed: Duration,
    listener: Listener,
}

impl Setup {
    pub fn new(out: PathBuf, started: Instant, messages: usize) -> Result<Self> {
        let listener = Listener::start()?;
        let database = std::env::temp_dir().join(format!("bemail-smoke-{}.db", std::process::id()));
        let seeding = Instant::now();
        store::seed(
            &database,
            &store::Seed {
                count: messages,
                beacon: &listener.base,
            },
        )?;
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
            database,
            started,
            seed: seeding.elapsed(),
            listener,
        })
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
    gpu: Option<Gpu>,
    window: String,
    seed_ms: f64,
    first_frame_ms: f64,
    first_list_ms: f64,
    memory: Memory,
    rows_in_db: i64,
    scroll: Scroll,
    search: Search,
    /// Time creating the web view blocked the UI thread, once per run. Part of the first `load_ms`.
    webview_create_ms: Option<f64>,
    html: Vec<web::SampleResult>,
    hostile: Option<web::Hostile>,
    web_view_hidden_for_plain_text: bool,
}

#[derive(Serialize)]
struct Gpu {
    device: String,
    driver: String,
    driver_info: String,
    software_rendering: bool,
}

#[derive(Serialize, Default)]
struct Memory {
    resident_mb_after_first_list: Option<f64>,
    resident_mb_at_end: Option<f64>,
    web_engine_processes_mb_at_end: Option<f64>,
}

#[derive(Serialize, Default)]
struct Scroll {
    rows_per_frame: usize,
    rows_covered: usize,
    frame_interval_measures: &'static str,
    frame_interval: Summary,
    cpu_draw_measures: &'static str,
    cpu_draw: Summary,
    placeholder_rows_drawn: u64,
}

#[derive(Serialize, Default)]
struct Search {
    database_measures: &'static str,
    database: Summary,
    applied_measures: &'static str,
    applied: Summary,
    matches: Vec<(String, usize)>,
}

/// The window and its state, from the driving task.
pub(crate) struct Driver {
    window: AnyWindowHandle,
    mail: Entity<Mail>,
}

impl Driver {
    pub(crate) fn update<R>(
        &self,
        cx: &mut AsyncApp,
        f: impl FnOnce(&mut Mail, &mut Window, &mut Context<Mail>) -> R,
    ) -> Result<R> {
        let mail = self.mail.clone();
        self.window.update(cx, |_, window, cx| {
            mail.update(cx, |m, cx| f(m, window, cx))
        })
    }

    pub(crate) async fn wait(
        &self,
        cx: &mut AsyncApp,
        what: &str,
        limit: Duration,
        mut done: impl FnMut(&Mail) -> bool,
    ) -> Result<()> {
        let start = Instant::now();
        loop {
            if self.update(cx, |m, _, _| done(m))? {
                return Ok(());
            }
            if start.elapsed() > limit {
                bail!("timed out after {} s waiting for {what}", limit.as_secs());
            }
            sleep(cx, 2).await;
        }
    }

    pub(crate) async fn open(&self, cx: &mut AsyncApp, id: i64) -> Result<()> {
        self.update(cx, |m, window, cx| m.open(id, window, cx))?;
        self.wait(cx, "the message to open", Duration::from_secs(30), |m| {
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
        })?;
        Ok(rx.recv().await?)
    }
}

pub(crate) async fn sleep(cx: &mut AsyncApp, ms: u64) {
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
            seed_ms: ms(setup.seed),
            ..Default::default()
        };
        if let Err(error) = drive(&setup, xwayland, &driver, &mut report, cx).await {
            report.failures.push(format!("{error:#}"));
        }
        report.memory.resident_mb_at_end = metrics::resident_mb();
        report.memory.web_engine_processes_mb_at_end = metrics::children_resident_mb();
        report.passed = report.failures.is_empty();

        let json = serde_json::to_string_pretty(&report).unwrap_or_default();
        let written = std::fs::write(&setup.out, json + "\n");
        let _ = std::fs::remove_file(&setup.database);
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
    // Startup: the task resumes after the frame the callback belongs to was drawn.
    driver.next_frame(cx).await?;
    sleep(cx, 0).await;
    report.first_frame_ms = ms(setup.started.elapsed().saturating_sub(setup.seed));

    driver
        .wait(cx, "the first list", Duration::from_secs(30), |m| {
            m.view_applied > 0 && !m.ids.is_empty()
        })
        .await?;
    driver.next_frame(cx).await?;
    report.first_list_ms = ms(setup.started.elapsed().saturating_sub(setup.seed));
    report.memory.resident_mb_after_first_list = metrics::resident_mb();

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
    report.gpu = gpu.map(|g| Gpu {
        device: g.device_name,
        driver: g.driver_name,
        driver_info: g.driver_info,
        software_rendering: g.is_software_emulated,
    });
    report.window = format!(
        "{:.0}x{:.0} at scale {scale}",
        f32::from(viewport.width),
        f32::from(viewport.height)
    );
    report.rows_in_db = Store::open(&setup.database)?.total()?;

    let ids = driver.update(cx, |m, _, _| m.ids.clone())?;
    let plain = *ids.get(1).ok_or_else(|| anyhow!("too few messages"))?;
    driver.open(cx, plain).await?;

    web::check(setup, driver, report, &ids, plain, cx).await?;
    scroll(driver, report, ids.len(), cx).await?;
    search(setup, driver, report, cx).await
}

async fn scroll(driver: &Driver, report: &mut Report, len: usize, cx: &mut AsyncApp) -> Result<()> {
    let step = |m: &mut Mail, i: usize, cx: &mut Context<Mail>| {
        let row = (i * ROWS_PER_STEP).min(len - 1);
        m.scroll.scroll_to_item(row, ScrollStrategy::Top);
        cx.notify();
    };
    let placeholders = driver.update(cx, |m, _, _| m.placeholders_drawn)?;

    let mut intervals = Vec::new();
    let mut last = driver.next_frame(cx).await?;
    for i in 1..=SCROLL_STEPS {
        driver.update(cx, |m, _, cx| step(m, i, cx))?;
        let now = driver.next_frame(cx).await?;
        intervals.push((now - last).as_secs_f64() * 1000.);
        last = now;
    }

    let mut draws = Vec::new();
    for i in 1..=SCROLL_STEPS {
        // A different stretch of the list, so pages are loaded afresh.
        driver.update(cx, |m, _, cx| step(m, SCROLL_STEPS + i, cx))?;
        let mail = driver.mail.clone();
        let taken = driver.window.update(cx, |_, window, cx| {
            window.refresh();
            let start = Instant::now();
            window.draw(cx).clear(cx);
            let taken = start.elapsed();
            mail.update(cx, |_, cx| cx.notify());
            taken
        })?;
        draws.push(taken.as_secs_f64() * 1000.);
        sleep(cx, 2).await;
    }

    report.scroll = Scroll {
        rows_per_frame: ROWS_PER_STEP,
        rows_covered: (2 * SCROLL_STEPS * ROWS_PER_STEP).min(len),
        frame_interval_measures: "time between successive platform frame callbacks while \
            scrolling: CPU work, GPU submit and present, and the wait for the refresh timer \
            (about 16.7 ms at 60 Hz is the floor)",
        frame_interval: summarise(intervals),
        cpu_draw_measures: "Window::draw of the whole window after scrolling: layout, prepaint \
            and paint on the CPU. No GPU work or present",
        cpu_draw: summarise(draws),
        placeholder_rows_drawn: driver.update(cx, |m, _, _| m.placeholders_drawn)? - placeholders,
    };
    Ok(())
}

async fn search(
    setup: &Setup,
    driver: &Driver,
    report: &mut Report,
    cx: &mut AsyncApp,
) -> Result<()> {
    let store = Store::open(&setup.database)?;
    let terms = [
        "venue",
        "budget review",
        "mori",
        "invoice",
        "delivery sched",
        "a",
        "tomas",
        "zzzqqq",
    ];
    let mut database = Vec::new();
    let mut applied = Vec::new();
    let mut matches = Vec::new();
    for term in terms {
        for attempt in 0..5 {
            let query = ViewQuery {
                search: term.into(),
                ..Default::default()
            };
            let start = Instant::now();
            let ids = store.ids(&query)?;
            store.rows(&ids[..ids.len().min(crate::app::PAGE)])?;
            database.push(start.elapsed().as_secs_f64() * 1000.);
            if attempt == 0 {
                matches.push((term.to_string(), ids.len()));
            }

            let start = Instant::now();
            driver.update(cx, |m, _, cx| {
                m.query = query;
                m.refresh_view(cx);
            })?;
            driver
                .wait(cx, "search results", Duration::from_secs(30), |m| {
                    !m.view_pending()
                })
                .await?;
            applied.push(start.elapsed().as_secs_f64() * 1000.);
            if driver.update(cx, |m, _, _| m.ids.len())? != ids.len() {
                bail!("the list does not match the database for {term:?}");
            }
        }
    }
    if matches[0].1 == 0 || matches[7].1 != 0 {
        bail!("search returned the wrong results: {matches:?}");
    }
    report.search = Search {
        database_measures: "FTS5 query for the ids plus reading the first page, same thread",
        database: summarise(database),
        applied_measures: "from asking the app for a search until the window holds the result \
            (background query and hand-back, 2 ms polling, no frame)",
        applied: summarise(applied),
        matches,
    };
    Ok(())
}
