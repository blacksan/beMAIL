//! HTML samples in the web view, and checks that hostile content did nothing.

use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use gpui_kit::AsyncApp;
use serde::Serialize;

use super::{Driver, Report, Setup, ms, sleep};
use crate::app::Content;
use crate::html;
use crate::samples::HOSTILE_SUBJECT;
use crate::store::Store;
use crate::webview::WebEvent;

const LOAD_LIMIT: Duration = Duration::from_secs(30);
/// How long a page is left to make requests before the listener is read.
const SETTLE: u64 = 3000;
const SCRIPT_TITLE: &str = "SCRIPT-RAN";

#[derive(Serialize)]
pub struct SampleResult {
    subject: String,
    webview_loaded: bool,
    load_ms: Option<f64>,
    error: Option<String>,
}

#[derive(Serialize)]
pub struct Hostile {
    /// Sanitised and behind the CSP: what the app shows.
    app: Layer,
    /// The raw mail behind the CSP alone, to test that layer without the sanitiser.
    csp_only: Layer,
    /// A page that is allowed to fetch an image did reach the listener, so an
    /// empty request list above means something.
    listener_reached_by_web_view: bool,
}

#[derive(Serialize)]
pub struct Layer {
    script_executed: bool,
    requests_received: Vec<String>,
    navigations_refused: Vec<String>,
}

/// Waits for the load-finished event and for the page to report `title`.
async fn loaded(driver: &Driver, cx: &mut AsyncApp, from: usize, title: &str) -> Result<()> {
    driver
        .wait(cx, "the page to finish loading", LOAD_LIMIT, |m| {
            let new = &m.web_log[from.min(m.web_log.len())..];
            matches!(m.content, Content::Fallback { .. })
                || (new.contains(&WebEvent::Loaded)
                    && new
                        .iter()
                        .any(|e| matches!(e, WebEvent::Title(t) if t == title)))
        })
        .await?;
    driver.update(cx, |m, _, _| match &m.content {
        Content::Fallback { reason, .. } => bail!("{reason}"),
        _ => Ok(()),
    })?
}

fn layer(driver: &Driver, cx: &mut AsyncApp, from: usize, hits: Vec<String>) -> Result<Layer> {
    driver.update(cx, |m, _, _| {
        let events = &m.web_log[from.min(m.web_log.len())..];
        Layer {
            script_executed: events.contains(&WebEvent::Title(SCRIPT_TITLE.into()))
                || hits.iter().any(|h| h.contains("script-ran")),
            requests_received: hits.clone(),
            navigations_refused: events
                .iter()
                .filter_map(|e| match e {
                    WebEvent::External(url) | WebEvent::Blocked(url) => Some(url.clone()),
                    _ => None,
                })
                .collect(),
        }
    })
}

pub(super) async fn check(
    setup: &Setup,
    driver: &Driver,
    report: &mut Report,
    ids: &[i64],
    plain: i64,
    cx: &mut AsyncApp,
) -> Result<()> {
    let store = Store::open(&setup.database)?;
    let mut samples = Vec::new();
    for id in ids.iter().take(40) {
        if let Some(m) = store.message(*id)?
            && let Some(source) = m.html
        {
            samples.push((*id, m.row.subject, source));
        }
    }
    if samples.len() < 4 {
        bail!("expected 4 HTML samples, found {}", samples.len());
    }

    let mut hostile_app = None;
    let mut hostile_source = None;
    for (id, subject, source) in samples {
        let from = driver.update(cx, |m, _, _| m.web_log.len())?;
        let hits_before = setup.listener.hits().len();
        let start = Instant::now();
        let outcome = match driver.open(cx, id).await {
            Ok(()) => loaded(driver, cx, from, &subject).await,
            Err(error) => Err(error),
        };
        let load_ms = outcome.is_ok().then(|| ms(start.elapsed()));
        sleep(cx, 500).await;
        if subject == HOSTILE_SUBJECT {
            sleep(cx, SETTLE).await;
            let hits = setup.listener.hits().split_off(hits_before);
            hostile_app = Some(layer(driver, cx, from, hits)?);
            hostile_source = Some(source);
        }
        if let Err(error) = &outcome {
            report.failures.push(format!("{subject}: {error:#}"));
        }
        report.html.push(SampleResult {
            subject,
            webview_loaded: outcome.is_ok(),
            load_ms,
            error: outcome.err().map(|e| format!("{e:#}")),
        });
    }
    report.webview_create_ms = driver.update(cx, |m, _, _| m.webview_create.map(ms))?;
    let (Some(app), Some(source)) = (hostile_app, hostile_source) else {
        bail!("the hostile sample is missing");
    };

    if report.html.iter().all(|s| s.webview_loaded) {
        let from = driver.update(cx, |m, _, _| m.web_log.len())?;
        let hits_before = setup.listener.hits().len();
        let title = "raw hostile mail";
        // A CSP does not govern navigation, so the page refresh is left out here. Refusing
        // it is the sanitiser's job: WebView2 contacts the server before the app can refuse.
        let source: String = source
            .lines()
            .filter(|line| !line.contains("http-equiv=\"refresh\""))
            .collect();
        let document = html::unsanitised_for_test(&source, title);
        driver.update(cx, |m, window, cx| {
            m.show_document(document, false, window, cx)
        })?;
        loaded(driver, cx, from, title).await?;
        sleep(cx, SETTLE).await;
        let hits = setup.listener.hits().split_off(hits_before);
        let csp_only = layer(driver, cx, from, hits)?;

        let control = format!(
            "<!doctype html><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src http:\">\
             <title>control</title><img src=\"{}/control\">",
            setup.listener.base
        );
        driver.update(cx, |m, window, cx| {
            m.show_document(control, false, window, cx)
        })?;
        let start = Instant::now();
        let reached = loop {
            if setup.listener.hits().iter().any(|h| h == "/control") {
                break true;
            }
            if start.elapsed() > Duration::from_secs(10) {
                break false;
            }
            sleep(cx, 50).await;
        };

        for (name, result) in [("app", &app), ("CSP only", &csp_only)] {
            if result.script_executed {
                report.failures.push(format!("{name}: a script ran"));
            }
            // WebView2 opens bare connections ahead of time for raw remote URLs, before the
            // CSP applies. Nothing is sent, but it is contact, so the app itself may not do it.
            let requests: Vec<_> = result
                .requests_received
                .iter()
                .filter(|hit| name == "app" || *hit != "(connect)")
                .collect();
            if !requests.is_empty() {
                report
                    .failures
                    .push(format!("{name}: remote requests {requests:?}"));
            }
        }
        if !reached {
            report
                .failures
                .push("control request never arrived, so the hostile check proves nothing".into());
        }
        report.hostile = Some(Hostile {
            app,
            csp_only,
            listener_reached_by_web_view: reached,
        });
    }

    driver.open(cx, plain).await?;
    report.web_view_hidden_for_plain_text = driver.update(cx, |m, _, cx| {
        m.webview.as_ref().is_none_or(|w| !w.read(cx).visible())
    })?;
    if !report.web_view_hidden_for_plain_text {
        report
            .failures
            .push("the web view stayed visible for plain text".into());
    }
    Ok(())
}
