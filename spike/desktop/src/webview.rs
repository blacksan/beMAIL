//! The Wry web view that shows HTML mail: script off, no navigation.

use async_channel::Sender;
use gpui_kit::{AppContext as _, Context, Entity, Window};
use gpui_webview::WebView;
use wry::{NewWindowResponse, PageLoadEvent, WebViewBuilder};

#[derive(Clone, Debug, PartialEq)]
pub enum WebEvent {
    Loaded,
    Title(String),
    /// A link the user may want in the system browser.
    External(String),
    /// Any other navigation, refused.
    Blocked(String),
}

fn is_own_document(url: &str) -> bool {
    // WebView2 reports a loaded HTML string as a data: URL, the others as about:blank.
    url == "about:blank" || (cfg!(windows) && url.starts_with("data:text/html"))
}

fn refused(url: String) -> WebEvent {
    let lower = url.to_ascii_lowercase();
    if ["http:", "https:", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
    {
        WebEvent::External(url)
    } else {
        WebEvent::Blocked(url)
    }
}

pub fn create<T>(
    events: Sender<WebEvent>,
    window: &mut Window,
    cx: &mut Context<T>,
) -> wry::Result<Entity<WebView>> {
    let (navigation, new_window, load, title) =
        (events.clone(), events.clone(), events.clone(), events);
    let builder = WebViewBuilder::new()
        .with_javascript_disabled()
        .with_incognito(true)
        .with_devtools(false)
        .with_focused(false)
        .with_navigation_handler(move |url| {
            let own = is_own_document(&url);
            if !own {
                let _ = navigation.try_send(refused(url));
            }
            own
        })
        .with_new_window_req_handler(move |url, _| {
            let _ = new_window.try_send(refused(url));
            NewWindowResponse::Deny
        })
        .with_download_started_handler(|_, _| false)
        .with_on_page_load_handler(move |event, _| {
            if matches!(event, PageLoadEvent::Finished) {
                let _ = load.try_send(WebEvent::Loaded);
            }
        })
        .with_document_title_changed_handler(move |text| {
            let _ = title.try_send(WebEvent::Title(text));
        });
    let view = WebView::build(builder, window, cx)?;
    Ok(cx.new(|_| view))
}
