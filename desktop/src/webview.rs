//! The Wry web view that shows HTML mail: script off, no navigation.

use std::path::Path;

use async_channel::Sender;
use gpui_kit::{AppContext as _, Context, Entity, Window};
use gpui_webview::WebView;
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebViewBuilder};

#[derive(Clone, Debug, PartialEq)]
pub enum WebEvent {
    Loaded,
    Title(String),
    /// A link the user may want in the system browser.
    External(String),
    /// Any other navigation, refused.
    Blocked(String),
}

/// `0xRRGGBB` as the web view takes it.
pub fn rgba(colour: u32) -> wry::RGBA {
    let [_, r, g, b] = colour.to_be_bytes();
    (r, g, b, 255)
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

/// `profile` is where WebView2 keeps its data; the default, beside the executable, is not
/// writable once installed. `background` shows until a page is painted.
pub fn create<T>(
    events: Sender<WebEvent>,
    profile: &Path,
    background: u32,
    window: &mut Window,
    cx: &mut Context<T>,
) -> wry::Result<Entity<WebView>> {
    let (navigation, new_window, load, title) =
        (events.clone(), events.clone(), events.clone(), events);
    // Making a WebContext needs GTK already running. gpui-webview starts it, but only when
    // the view is built, and it drives the main loop either way.
    #[cfg(target_os = "linux")]
    if !gtk::is_initialized_main_thread() {
        gtk::gdk::set_allowed_backends("x11");
        gtk::init().map_err(|error| wry::Error::Io(std::io::Error::other(error)))?;
    }
    // The context has to live as long as the view, and the app makes only one.
    let context: &'static mut WebContext =
        Box::leak(Box::new(WebContext::new(Some(profile.to_path_buf()))));
    let builder = WebViewBuilder::new_with_web_context(context)
        .with_javascript_disabled()
        .with_incognito(true)
        .with_devtools(false)
        .with_focused(false)
        .with_background_color(rgba(background))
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
