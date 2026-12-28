//! Main window state. Database work and sanitising run on the background executor.

mod list;
mod reader;
mod sidebar;
mod titlebar;
mod widgets;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, FocusHandle, KeyBinding, ScrollStrategy, Subscription,
    UniformListScrollHandle, Window, actions, div, px,
};
use gpui_webview::WebView;

use crate::html;
use crate::store::{Chip, Counts, Message, Row, Scope, Store, ViewQuery};
use crate::theme::Theme;
use crate::webview::{self, WebEvent};

actions!(mail, [SelectPrevious, SelectNext, Reply, FocusSearch]);

pub const PAGE: usize = 64;
const PAGES_KEPT: usize = 6;

pub fn bind_keys(cx: &mut App) {
    let (reply, find) = if cfg!(target_os = "macos") {
        ("cmd-r", "cmd-k")
    } else {
        ("ctrl-r", "ctrl-k")
    };
    cx.bind_keys([
        KeyBinding::new("up", SelectPrevious, Some("Mail")),
        KeyBinding::new("down", SelectNext, Some("Mail")),
        KeyBinding::new(reply, Reply, None),
        KeyBinding::new(find, FocusSearch, None),
    ]);
}

pub type SharedStore = Arc<Mutex<Store>>;

/// Runs `work` against the store. Call only from the background executor.
pub fn with_store<R>(store: &SharedStore, work: impl FnOnce(&Store) -> R) -> R {
    let guard = store.lock().unwrap_or_else(|poison| poison.into_inner());
    work(&guard)
}

/// How the body of an HTML message is being shown.
pub enum Content {
    Text,
    Loading,
    Web { blocked_remote: bool },
    Fallback { reason: String, text: String },
}

pub struct Sent {
    pub message: Option<i64>,
    pub body: String,
}

pub struct Config {
    pub dark: bool,
    /// Why no web view can be used, if it cannot (for example native Wayland).
    pub no_webview: Option<String>,
    /// Off in the smoke test, so it never launches a browser.
    pub open_links: bool,
}

pub struct Mail {
    pub theme: Theme,
    store: SharedStore,
    pub query: ViewQuery,
    pub ids: Arc<Vec<i64>>,
    pub counts: Counts,
    view_generation: u64,
    pub view_applied: u64,
    pages: HashMap<usize, Vec<Row>>,
    page_order: VecDeque<usize>,
    pages_loading: HashSet<usize>,
    pub placeholders_drawn: u64,
    pub selected: Option<i64>,
    pub message: Option<Arc<Message>>,
    pub content: Content,
    open_generation: u64,
    pub scroll: UniformListScrollHandle,
    pub focus: FocusHandle,
    search: Entity<InputState>,
    quick: Entity<InputState>,
    pub sent: Vec<Sent>,
    pub webview: Option<Entity<WebView>>,
    /// How long creating the web view held up the UI thread.
    pub webview_create: Option<std::time::Duration>,
    no_webview: Option<String>,
    web_events: async_channel::Sender<WebEvent>,
    /// Everything the web view reported, oldest first.
    pub web_log: Vec<WebEvent>,
    open_links: bool,
    _subscriptions: Vec<Subscription>,
}

impl Mail {
    pub fn new(
        store: SharedStore,
        config: Config,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let theme = Theme::new(config.dark);
        theme.apply_to_components(cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search all mail"));
        let quick = cx.new(|cx| InputState::new(window, cx).placeholder("Quick reply"));
        let subscriptions = vec![
            cx.subscribe_in(&search, window, |this, input, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    this.query.search = input.read(cx).value().to_string();
                    this.refresh_view(cx);
                }
            }),
            cx.subscribe_in(&quick, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.send_quick(window, cx);
                }
            }),
        ];

        let (web_events, received) = async_channel::unbounded();
        cx.spawn(async move |this, cx| {
            while let Ok(event) = received.recv().await {
                if this
                    .update(cx, |this, cx| this.web_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut this = Self {
            theme,
            store,
            query: ViewQuery::default(),
            ids: Arc::default(),
            counts: Counts::default(),
            view_generation: 0,
            view_applied: 0,
            pages: HashMap::new(),
            page_order: VecDeque::new(),
            pages_loading: HashSet::new(),
            placeholders_drawn: 0,
            selected: None,
            message: None,
            content: Content::Text,
            open_generation: 0,
            scroll: UniformListScrollHandle::new(),
            focus,
            search,
            quick,
            sent: Vec::new(),
            webview: None,
            webview_create: None,
            no_webview: config.no_webview,
            web_events,
            web_log: Vec::new(),
            open_links: config.open_links,
            _subscriptions: subscriptions,
        };
        this.refresh_view(cx);
        // The newest message is open at start, as in the design.
        this.open_first(window, cx);
        this
    }

    fn open_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.clone();
        cx.spawn_in(window, async move |this, cx| {
            let first = cx
                .background_executor()
                .spawn(async move {
                    with_store(&store, |s| s.ids(&ViewQuery::default()))
                        .ok()
                        .and_then(|ids| ids.first().copied())
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                if let (Some(id), None) = (first, this.selected) {
                    this.open_without_reading(id, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Re-runs the current query. The old list stays up until the new one arrives.
    pub fn refresh_view(&mut self, cx: &mut Context<Self>) {
        self.view_generation += 1;
        let generation = self.view_generation;
        let (store, query) = (self.store.clone(), self.query.clone());
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    with_store(&store, |s| {
                        let ids = s.ids(&query)?;
                        let first = s.rows(&ids[..ids.len().min(PAGE)])?;
                        anyhow::Ok((ids, first, s.counts()?))
                    })
                })
                .await;
            this.update(cx, |this, cx| {
                // A newer query has been asked for since.
                if generation != this.view_generation {
                    return;
                }
                match result {
                    Ok((ids, first, counts)) => {
                        this.ids = Arc::new(ids);
                        this.counts = counts;
                        this.pages = HashMap::from([(0, first)]);
                        this.page_order = VecDeque::from([0]);
                        this.pages_loading.clear();
                        this.view_applied = generation;
                        this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                    }
                    Err(error) => eprintln!("query failed: {error:#}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn view_pending(&self) -> bool {
        self.view_applied != self.view_generation
    }

    /// The row at `ix` if its page is cached; otherwise starts loading the page.
    pub(super) fn row(&mut self, ix: usize, cx: &mut Context<Self>) -> Option<Row> {
        let page = ix / PAGE;
        if let Some(rows) = self.pages.get(&page) {
            return rows.get(ix % PAGE).cloned();
        }
        if self.pages_loading.insert(page) {
            let (store, ids, generation) =
                (self.store.clone(), self.ids.clone(), self.view_applied);
            cx.spawn(async move |this, cx| {
                let rows = cx
                    .background_executor()
                    .spawn(async move {
                        let end = ((page + 1) * PAGE).min(ids.len());
                        with_store(&store, |s| s.rows(&ids[page * PAGE..end]))
                    })
                    .await;
                this.update(cx, |this, cx| {
                    if generation != this.view_applied {
                        return;
                    }
                    this.pages_loading.remove(&page);
                    if let Ok(rows) = rows {
                        this.pages.insert(page, rows);
                        this.page_order.push_back(page);
                        if this.page_order.len() > PAGES_KEPT
                            && let Some(old) = this.page_order.pop_front()
                        {
                            this.pages.remove(&old);
                        }
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
        None
    }

    pub fn set_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        self.query.scope = scope;
        self.refresh_view(cx);
        cx.notify();
    }

    pub fn set_chip(&mut self, chip: Chip, cx: &mut Context<Self>) {
        self.query.chip = chip;
        self.refresh_view(cx);
        cx.notify();
    }

    fn toggle_order(&mut self, cx: &mut Context<Self>) {
        self.query.oldest_first = !self.query.oldest_first;
        self.refresh_view(cx);
    }

    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.theme = Theme::new(!self.theme.dark);
        self.theme.apply_to_components(cx);
        cx.notify();
    }

    /// Opens a message and marks it read.
    pub fn open(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.load(id, true, window, cx);
    }

    fn open_without_reading(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.load(id, false, window, cx);
    }

    fn load(&mut self, id: i64, mark_read: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(id);
        self.open_generation += 1;
        let generation = self.open_generation;
        let store = self.store.clone();
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async move {
                    with_store(&store, |s| {
                        if mark_read {
                            s.mark_read(id)?;
                        }
                        let message = s.message(id)?;
                        let prepared = message.as_ref().and_then(|m| {
                            let html = m.html.as_ref()?;
                            Some(html::prepare(html, &m.row.subject, false))
                        });
                        anyhow::Ok((message, prepared, s.counts()?))
                    })
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                if generation != this.open_generation {
                    return;
                }
                let (message, prepared, counts) = match loaded {
                    Ok((Some(message), prepared, counts)) => (message, prepared, counts),
                    Ok(_) => return,
                    Err(error) => return eprintln!("could not open message: {error:#}"),
                };
                this.counts = counts;
                for row in this.pages.values_mut().flatten() {
                    if row.id == id {
                        row.unread = message.row.unread;
                    }
                }
                let first_name = message.row.sender.split(' ').next().unwrap_or_default();
                let placeholder = format!("Quick reply to {first_name}");
                this.quick.update(cx, |quick, cx| {
                    quick.set_value("", window, cx);
                    quick.set_placeholder(placeholder, window, cx);
                });
                this.message = Some(Arc::new(message));
                match prepared {
                    Some(prepared) => {
                        this.show_document(prepared.document, prepared.blocked_remote, window, cx);
                    }
                    None => {
                        this.content = Content::Text;
                        this.hide_webview(cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn hide_webview(&mut self, cx: &mut Context<Self>) {
        if let Some(view) = &self.webview {
            view.update(cx, |view, _| view.hide());
        }
    }

    /// Loads a complete HTML document into the web view, or falls back to text.
    pub fn show_document(
        &mut self,
        document: String,
        blocked_remote: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.load_into_webview(&document, window, cx) {
            Ok(()) => self.content = Content::Web { blocked_remote },
            Err(reason) => {
                self.hide_webview(cx);
                let text = self
                    .message
                    .as_ref()
                    .map(|m| m.body.clone())
                    .unwrap_or_default();
                self.content = Content::Fallback { reason, text };
            }
        }
        cx.notify();
    }

    /// Starts the web engine before the first HTML mail needs it. It holds the UI
    /// thread, most noticeably on a cold start of WebView2.
    pub fn warm_webview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.no_webview.is_none() && self.webview.is_none() {
            match webview::create(self.web_events.clone(), window, cx) {
                Ok(view) => {
                    view.update(cx, |view, _| view.hide());
                    self.webview = Some(view);
                }
                Err(error) => eprintln!("web view unavailable: {error}"),
            }
        }
    }

    fn load_into_webview(
        &mut self,
        document: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if let Some(reason) = &self.no_webview {
            return Err(reason.clone());
        }
        if self.webview.is_none() {
            let start = std::time::Instant::now();
            let view = webview::create(self.web_events.clone(), window, cx)
                .map_err(|error| format!("web view unavailable: {error}"))?;
            self.webview = Some(view);
            self.webview_create = Some(start.elapsed());
        }
        let view = self.webview.as_ref().expect("created above");
        view.update(cx, |view, _| {
            view.raw()
                .load_html(document)
                .map_err(|error| format!("page failed to load: {error}"))?;
            view.show();
            Ok(())
        })
    }

    fn show_remote_images(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message) = self.message.clone() else {
            return;
        };
        if let Some(html) = &message.html {
            let prepared = html::prepare(html, &message.row.subject, true);
            self.show_document(prepared.document, false, window, cx);
        }
    }

    fn web_event(&mut self, event: WebEvent, cx: &mut Context<Self>) {
        if let WebEvent::External(url) = &event
            && self.open_links
        {
            cx.open_url(url);
        }
        self.web_log.push(event);
    }

    fn step_selection(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.ids.is_empty() {
            return;
        }
        let current = self
            .selected
            .and_then(|id| self.ids.iter().position(|other| *other == id));
        let next = match current {
            Some(ix) => ix.saturating_add_signed(step).min(self.ids.len() - 1),
            None => 0,
        };
        self.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
        let id = self.ids[next];
        self.open(id, window, cx);
    }

    fn move_open(&mut self, folder: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.message.as_ref().map(|m| m.row.id) else {
            return;
        };
        let next = self
            .ids
            .iter()
            .position(|other| *other == id)
            .and_then(|ix| {
                self.ids
                    .get(ix + 1)
                    .or_else(|| ix.checked_sub(1).and_then(|p| self.ids.get(p)))
                    .copied()
            });
        let store = self.store.clone();
        cx.spawn_in(window, async move |this, cx| {
            let moved = cx
                .background_executor()
                .spawn(async move { with_store(&store, |s| s.move_to(id, folder)) })
                .await;
            this.update_in(cx, |this, window, cx| {
                if let Err(error) = moved {
                    return eprintln!("could not move message: {error:#}");
                }
                this.refresh_view(cx);
                this.message = None;
                this.content = Content::Text;
                this.hide_webview(cx);
                if let Some(next) = next {
                    this.open(next, window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn send_quick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.quick.read(cx).value().trim().to_string();
        if body.is_empty() {
            return;
        }
        let message = self.message.as_ref().map(|m| m.row.id);
        self.sent.push(Sent { message, body });
        self.quick
            .update(cx, |quick, cx| quick.set_value("", window, cx));
        cx.notify();
    }

    fn reply(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.message.clone() else {
            return;
        };
        let body = self.quick.read(cx).value().to_string();
        let subject = if m.row.subject.starts_with("Re:") {
            m.row.subject.clone()
        } else {
            format!("Re: {}", m.row.subject)
        };
        self.compose(
            crate::compose::Draft {
                title: "Reply",
                to: m.email.clone(),
                subject,
                body,
                message: Some(m.row.id),
            },
            cx,
        );
    }

    fn forward(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.message.clone() else {
            return;
        };
        self.compose(
            crate::compose::Draft {
                title: "Forward",
                to: String::new(),
                subject: format!("Fwd: {}", m.row.subject),
                body: format!("\n\nFrom {}:\n{}", m.row.sender, m.body),
                message: None,
            },
            cx,
        );
    }

    fn new_message(&mut self, cx: &mut Context<Self>) {
        self.compose(
            crate::compose::Draft {
                title: "New message",
                ..Default::default()
            },
            cx,
        );
    }

    fn compose(&mut self, draft: crate::compose::Draft, cx: &mut Context<Self>) {
        let main = cx.entity();
        let theme = self.theme;
        cx.defer(move |cx| crate::compose::open(draft, theme, main, cx));
    }

    /// A reply written in the compose window.
    pub fn record_sent(
        &mut self,
        message: Option<i64>,
        body: String,
        clear_quick: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sent.push(Sent { message, body });
        if clear_quick {
            self.quick
                .update(cx, |quick, cx| quick.set_value("", window, cx));
        }
        cx.notify();
    }
}

impl Render for Mail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let mac = cfg!(target_os = "macos");
        div()
            .key_context("Mail")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, window, cx| {
                this.step_selection(-1, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &SelectNext, window, cx| this.step_selection(1, window, cx)),
            )
            .on_action(cx.listener(|this, _: &Reply, window, cx| this.reply(window, cx)))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.search
                    .update(cx, |search, cx| search.focus(window, cx))
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg)
            .text_color(t.ink)
            .font_family(crate::FONT)
            .child(self.title_bar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(16.))
                    .px(px(16.))
                    .pt(px(if mac { 0. } else { 4. }))
                    .pb(px(16.))
                    .child(self.sidebar(cx))
                    .child(self.list_column(cx))
                    .child(self.reader(cx)),
            )
    }
}
