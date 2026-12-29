//! The main window. Every call to the mail service, and the sanitising of HTML mail, runs
//! off the UI thread; a generation number drops answers that arrive too late.

pub mod accounts;
pub mod calendar;
mod calendar_settings;
mod chrome;
pub mod compose;
#[cfg(all(test, target_os = "linux"))]
mod e2e;
pub mod event;
mod list;
mod ops;
mod overlay;
mod phone;
mod reader;
mod reminding;
mod settings_screen;
pub mod showcase;
#[cfg(test)]
mod tests;
pub mod widgets;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use bemail_engine::colour::HtmlTheme;
use bemail_engine::{
    Account, AccountId, AttachmentId, Counts, Draft, DraftId, Event, Folder, FolderId, FolderRole,
    Message, MessageId, MessageRow, Query, Scope, SyncState,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable as _, KeyBinding, ScrollHandle, ScrollStrategy,
    Subscription, Task, UniformListScrollHandle, WeakEntity, Window, actions, div, px,
};
use gpui_webview::WebView;

use crate::html;
use crate::paging::Pages;
use crate::selection::Selection;
use crate::service::{self, Service};
use crate::settings::{Settings, ThemeChoice};
use crate::theme::Theme;
use crate::webview::{self, WebEvent};

pub use overlay::{Overlay, Toast};

/// How the engine words a send it cannot vouch for.
const MAYBE_SENT: &str = "may or may not";

actions!(
    mail,
    [
        NewMessage,
        Reply,
        ReplyAll,
        Forward,
        Archive,
        MoveMessage,
        Spam,
        Delete,
        ToggleRead,
        ToggleStar,
        CheckMail,
        FocusSearch,
        OpenSettings,
        OpenCalendar,
        Escape,
        SelectPrevious,
        SelectNext,
        ExtendPrevious,
        ExtendNext,
        SelectEvery,
        UndoLast,
        Quit,
        MenuPrevious,
        MenuNext,
        MenuChoose
    ]
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Mac,
    Windows,
    Linux,
}

impl Layout {
    pub fn native() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }

    /// The name of the key that shortcuts hang off, as this system writes it.
    pub fn key(self, letter: &str) -> String {
        if cfg!(target_os = "macos") {
            format!("⌘{letter}")
        } else {
            format!("Ctrl+{letter}")
        }
    }
}

/// Too little room for the columns at their usual widths: a small window, or a small
/// screen that the system squeezes the window onto. The rail leaves more room than a sidebar.
pub fn narrow(layout: Layout, window: &Window) -> bool {
    let needed = if layout == Layout::Windows {
        1100.
    } else {
        1200.
    };
    window.viewport_size().width < px(needed)
}

/// The shortcuts, for binding and for the list in Settings.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("mod-n", "New message"),
    ("mod-r", "Reply"),
    ("mod-shift-r", "Reply to all"),
    ("mod-shift-f", "Forward"),
    ("mod-e", "Archive"),
    ("mod-shift-v", "Move to folder"),
    ("mod-j", "Mark as spam"),
    ("delete", "Delete"),
    ("mod-u", "Mark read or unread"),
    ("mod-shift-s", "Star"),
    ("mod-z", "Undo"),
    ("mod-shift-m", "Check mail now"),
    ("mod-k", "Search"),
    ("mod-shift-c", "Calendar"),
    ("mod-,", "Settings"),
    ("up / down", "Previous or next message"),
    ("shift-up / down", "Extend the selection"),
    ("mod-a", "Select all"),
    ("tab / shift-tab", "Move between controls"),
    ("enter / space", "Press the focused control"),
    ("escape", "Close, or clear the search"),
    ("mod-enter", "Send (in the editor)"),
    ("mod-b / i / u", "Bold, italic, underline"),
    ("mod-shift-l", "Bulleted list"),
];

pub fn bind_keys(cx: &mut App) {
    let m = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    // Bound once when the app starts, so the strings may live as long as it does.
    let key = |keys: &str| -> &'static str { keys.replace("mod", m).leak() };
    let mail = Some("Mail");
    // Keys that text fields use themselves stay theirs while one has focus.
    let list = Some("Mail && !Input");
    let menu = Some("Menu");
    cx.bind_keys([
        KeyBinding::new(key("mod-n"), NewMessage, mail),
        KeyBinding::new(key("mod-r"), Reply, mail),
        KeyBinding::new(key("mod-shift-r"), ReplyAll, mail),
        KeyBinding::new(key("mod-shift-f"), Forward, mail),
        KeyBinding::new(key("mod-e"), Archive, mail),
        KeyBinding::new(key("mod-shift-v"), MoveMessage, mail),
        KeyBinding::new(key("mod-j"), Spam, mail),
        KeyBinding::new("delete", Delete, list),
        KeyBinding::new("backspace", Delete, list),
        KeyBinding::new(key("mod-u"), ToggleRead, mail),
        KeyBinding::new(key("mod-shift-s"), ToggleStar, mail),
        KeyBinding::new(key("mod-z"), UndoLast, list),
        KeyBinding::new(key("mod-shift-m"), CheckMail, mail),
        KeyBinding::new("f5", CheckMail, mail),
        KeyBinding::new(key("mod-k"), FocusSearch, mail),
        KeyBinding::new(key("mod-f"), FocusSearch, mail),
        KeyBinding::new(key("mod-,"), OpenSettings, mail),
        KeyBinding::new(key("mod-shift-c"), OpenCalendar, mail),
        KeyBinding::new("escape", Escape, mail),
        KeyBinding::new("up", SelectPrevious, mail),
        KeyBinding::new("down", SelectNext, mail),
        KeyBinding::new("shift-up", ExtendPrevious, list),
        KeyBinding::new("shift-down", ExtendNext, list),
        KeyBinding::new(key("mod-a"), SelectEvery, list),
        KeyBinding::new("up", MenuPrevious, menu),
        KeyBinding::new("down", MenuNext, menu),
        KeyBinding::new("enter", MenuChoose, menu),
        KeyBinding::new("escape", Escape, menu),
        KeyBinding::new(key("mod-q"), Quit, None),
    ]);
    calendar::bind_keys(cx);
    compose::bind_keys(cx);
    event::bind_keys(cx);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Mail,
    Calendar,
    Accounts,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum View {
    AllInboxes,
    Starred,
    Drafts,
    Outbox,
    Folder(FolderId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    All,
    Unread,
    Account(AccountId),
}

/// How the body of the open message is shown.
pub enum Content {
    Loading,
    Text,
    Web { blocked_remote: bool },
    Fallback { reason: String },
    Failed(String),
}

pub struct Config {
    pub service: Service,
    pub demo: bool,
    pub layout: Layout,
    pub settings: Settings,
    /// `None` keeps nothing, as in tests.
    pub settings_path: Option<PathBuf>,
    /// Overrides the theme setting for this run.
    pub theme: Option<ThemeChoice>,
    pub data_dir: PathBuf,
    /// Why no web view can be used, if it cannot (for example native Wayland).
    pub no_webview: Option<String>,
    /// Off in tests, so they never launch a browser or show a notification.
    pub external: bool,
    /// Already typed in the search box at launch.
    pub search: Option<String>,
}

pub struct Mail {
    pub service: Service,
    pub demo: bool,
    pub layout: Layout,
    pub theme: Theme,
    pub settings: Settings,
    settings_path: Option<PathBuf>,
    theme_override: Option<ThemeChoice>,
    pub data_dir: PathBuf,
    external: bool,

    pub screen: Screen,
    pub accounts: Vec<Account>,
    pub accounts_loaded: bool,
    pub folders: Vec<Folder>,
    pub counts: Counts,
    pub drafts: Vec<Draft>,
    /// Why drafts came back from the outbox.
    pub draft_errors: HashMap<DraftId, String>,
    /// What the engine had to say about accounts, until dismissed.
    pub notices: HashMap<AccountId, String>,
    /// Something wrong with this computer, such as no keychain.
    pub warning: Option<String>,

    pub view: View,
    pub chip: Chip,
    pub oldest_first: bool,
    /// Windows layout: the folder pane beside the rail.
    pub folder_pane: bool,
    /// Accounts whose Sent, Spam and Trash are unfolded in the sidebar.
    pub expanded: HashSet<AccountId>,
    pub ids: Arc<Vec<MessageId>>,
    pub pages: Pages<MessageRow>,
    view_generation: u64,
    pub view_applied: u64,
    pub list_error: Option<String>,
    pub selection: Selection,
    pub scroll: UniformListScrollHandle,
    visible_rows: std::ops::Range<usize>,
    pub placeholders_drawn: u64,

    pub message: Option<Arc<Message>>,
    pub conversation: Vec<MessageRow>,
    pub content: Content,
    open_generation: u64,
    /// Messages shown with the colours they were written in, until the app is closed.
    pub original_colours: HashSet<MessageId>,
    /// The open message may load its pictures.
    remote_shown: bool,
    /// Counts the pages handed to the web view or being made for it.
    page_generation: u64,
    /// The web view has the page, and no longer the one before it.
    page_ready: bool,
    #[cfg(test)]
    pub last_document: String,
    /// The row of a message whose text could not be fetched, and why.
    pub missing: Option<(MessageRow, String)>,
    /// Why the open outbox message is still waiting.
    pub waiting_error: Option<String>,
    pub previews: HashMap<AttachmentId, PathBuf>,

    pub focus: FocusHandle,
    pub search: Entity<InputState>,
    pub quick: Entity<InputState>,
    /// Text to put back into the quick reply bar at the next frame.
    pub quick_restore: Option<String>,

    pub overlay: Option<Overlay>,
    pub overlay_focus: FocusHandle,
    pub toast: Option<Toast>,
    toast_generation: u64,
    pub accounts_view: Entity<accounts::Accounts>,
    /// Made when it is first shown.
    pub calendar: Option<Entity<calendar::CalendarScreen>>,
    calendar_settings: Entity<calendar_settings::CalendarSettings>,
    pub settings_scroll: ScrollHandle,
    reminding: reminding::Reminding,
    /// Reminders clicked in the system's notifications.
    clicks: reminding::Clicks,
    pub composers: Vec<WeakEntity<compose::Compose>>,
    /// The next editor opens its file picker at once.
    pub attach_on_open: bool,
    /// A mailto link received before the accounts were known.
    pub waiting_mailto: Option<String>,

    pub webview: Option<Entity<WebView>>,
    /// How long creating the web view held up the UI thread.
    pub webview_create: Option<std::time::Duration>,
    no_webview: Option<String>,
    web_events: async_channel::Sender<WebEvent>,
    /// Everything the web view reported, oldest first.
    pub web_log: Vec<WebEvent>,
    size_save: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

fn choose_theme(choice: ThemeChoice, window: &Window) -> bool {
    use gpui_kit::WindowAppearance as A;
    match choice {
        ThemeChoice::Dark => true,
        ThemeChoice::Light => false,
        ThemeChoice::System => matches!(window.appearance(), A::Dark | A::VibrantDark),
    }
}

impl Mail {
    pub fn new(config: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let choice = config.theme.unwrap_or(config.settings.theme);
        let theme = Theme::new(choose_theme(choice, window));
        theme.apply_to_components(cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search all mail"));
        let quick = cx.new(|cx| InputState::new(window, cx).placeholder("Quick reply"));
        let accounts_view = cx.new(|cx| {
            accounts::Accounts::new(
                config.service.clone(),
                theme,
                config.settings.check_every_minutes,
                window,
                cx,
            )
        });
        let calendar_settings =
            cx.new(|_| calendar_settings::CalendarSettings::new(config.service.clone(), theme));
        let subscriptions = vec![
            cx.subscribe_in(&calendar_settings, window, Self::calendar_settings_event),
            cx.subscribe_in(&search, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    this.screen = Screen::Mail;
                    this.refresh_view(true, cx);
                } else if matches!(event, InputEvent::PressEnter { .. }) {
                    window.focus(&this.focus, cx);
                }
            }),
            cx.subscribe_in(&quick, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.send_quick(window, cx);
                }
            }),
            cx.subscribe_in(&accounts_view, window, Self::accounts_event),
            cx.observe_window_appearance(window, |this, window, cx| this.apply_theme(window, cx)),
            cx.observe_window_bounds(window, |this, window, cx| this.remember_size(window, cx)),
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

        let events = config.service.events();
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(first) = events.recv().await {
                // Take everything already waiting, so a burst means one refresh.
                let mut batch = vec![first];
                while let Ok(more) = events.try_recv() {
                    batch.push(more);
                }
                if this
                    .update_in(cx, |this, window, cx| this.engine_events(batch, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.may_close(window, cx))
                .unwrap_or(true)
        });

        // Kept wherever the settings are.
        let rung = crate::reminders::Rung::load(
            config
                .settings_path
                .as_ref()
                .map(|path| path.with_file_name("reminders.json")),
        );
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut this = Self {
            service: config.service,
            demo: config.demo,
            layout: config.layout,
            theme,
            settings: config.settings,
            settings_path: config.settings_path,
            theme_override: config.theme,
            data_dir: config.data_dir,
            external: config.external,
            screen: Screen::Mail,
            accounts: Vec::new(),
            accounts_loaded: false,
            folders: Vec::new(),
            counts: Counts::default(),
            drafts: Vec::new(),
            draft_errors: HashMap::new(),
            notices: HashMap::new(),
            warning: None,
            view: View::AllInboxes,
            chip: Chip::All,
            oldest_first: false,
            folder_pane: false,
            expanded: Default::default(),
            ids: Arc::default(),
            pages: Pages::default(),
            view_generation: 0,
            view_applied: 0,
            list_error: None,
            selection: Selection::default(),
            scroll: UniformListScrollHandle::new(),
            visible_rows: 0..0,
            placeholders_drawn: 0,
            message: None,
            conversation: Vec::new(),
            content: Content::Text,
            open_generation: 0,
            original_colours: HashSet::new(),
            remote_shown: false,
            page_generation: 0,
            page_ready: false,
            #[cfg(test)]
            last_document: String::new(),
            missing: None,
            waiting_error: None,
            previews: HashMap::new(),
            focus,
            search,
            quick,
            quick_restore: None,
            overlay: None,
            overlay_focus: cx.focus_handle(),
            toast: None,
            toast_generation: 0,
            accounts_view,
            calendar: None,
            calendar_settings,
            settings_scroll: ScrollHandle::new(),
            reminding: reminding::Reminding::new(rung),
            clicks: reminding::Clicks::default(),
            composers: Vec::new(),
            attach_on_open: false,
            waiting_mailto: None,
            webview: None,
            webview_create: None,
            no_webview: config.no_webview,
            web_events,
            web_log: Vec::new(),
            size_save: None,
            _subscriptions: subscriptions,
        };
        if let Some(text) = config.search {
            this.search
                .update(cx, |search, cx| search.set_value(text, window, cx));
        }
        this.refresh_accounts(cx);
        this.refresh_view(true, cx);
        this.open_first(window, cx);
        this.check_setup(cx);
        this.calendar_settings
            .update(cx, |view, cx| view.refresh(window, cx));
        this.start_reminders(window, cx);
        this
    }

    /// Asks the service whether this computer can keep passwords.
    fn check_setup(&mut self, cx: &mut Context<Self>) {
        let service = self.service.clone();
        cx.spawn(async move |this, cx| {
            let warning = service::network(service, cx, |s| s.warning()).await;
            if let Ok(Some(warning)) = warning {
                this.update(cx, |this, cx| {
                    this.accounts_view
                        .update(cx, |view, cx| view.set_warning(warning.clone(), cx));
                    this.warning = Some(warning);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choice = self.theme_override.unwrap_or(self.settings.theme);
        let theme = Theme::new(choose_theme(choice, window));
        if theme.dark != self.theme.dark {
            self.theme = theme;
            theme.apply_to_components(cx);
            self.accounts_view
                .update(cx, |view, cx| view.set_theme(theme, cx));
            self.calendar_settings
                .update(cx, |view, cx| view.set_theme(theme, cx));
            if let Some(calendar) = &self.calendar {
                calendar.update(cx, |view, cx| view.set_theme(theme, cx));
            }
            for composer in &self.composers {
                composer
                    .update(cx, |composer, cx| composer.set_theme(theme, cx))
                    .ok();
            }
            self.render_again(window, cx);
        }
        cx.notify();
    }

    pub fn set_theme_choice(
        &mut self,
        choice: ThemeChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.theme_override = None;
        self.settings.theme = choice;
        self.save_settings(cx);
        self.apply_theme(window, cx);
    }

    /// Writes the settings in the background.
    pub fn save_settings(&self, cx: &mut Context<Self>) {
        let Some(path) = self.settings_path.clone() else {
            return;
        };
        let settings = self.settings.clone();
        cx.background_executor()
            .spawn(async move {
                if let Err(error) = settings.save(&path) {
                    eprintln!("could not save settings: {error}");
                }
            })
            .detach();
    }

    fn remember_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let gpui_kit::WindowBounds::Windowed(bounds) = window.window_bounds() else {
            return;
        };
        let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
        if self.settings.window == Some(size) {
            return;
        }
        self.settings.window = Some(size);
        let timer = cx
            .background_executor()
            .timer(std::time::Duration::from_millis(500));
        // Replacing the task drops the older wait.
        self.size_save = Some(cx.spawn(async move |this, cx| {
            timer.await;
            this.update(cx, |this, cx| this.save_settings(cx)).ok();
        }));
    }

    fn engine_events(&mut self, batch: Vec<Event>, window: &mut Window, cx: &mut Context<Self>) {
        let mut arrivals = Vec::new();
        let calendar = batch.contains(&Event::CalendarChanged);
        let mail = batch.iter().any(|event| *event != Event::CalendarChanged);
        // An account that comes or goes brings or takes its calendars.
        if calendar || batch.contains(&Event::AccountsChanged) {
            self.calendar_settings
                .update(cx, |view, cx| view.refresh(window, cx));
        }
        if calendar {
            if let Some(calendar) = &self.calendar {
                calendar.update(cx, |view, cx| view.refresh(cx));
            }
            self.read_reminders(cx);
        }
        if !mail {
            return;
        }
        for event in batch {
            match event {
                Event::MailChanged { new, .. } => arrivals.extend(new),
                Event::Sent { subject, .. } => {
                    self.show_toast(Toast::info(format!("Sent \u{201c}{subject}\u{201d}")), cx);
                }
                Event::SendFailed {
                    subject,
                    error: bemail_engine::Error::Server(reason),
                    ..
                } if reason.contains(MAYBE_SENT) => {
                    self.confirm(
                        "It may or may not have been sent",
                        format!("\u{201c}{subject}\u{201d}: {reason}. It is in Drafts and will not be sent unless you press Send."),
                        "Open Drafts",
                        overlay::Confirmed::ShowDrafts,
                        window,
                        cx,
                    );
                }
                Event::SendFailed { subject, error, .. } => {
                    self.show_toast(
                        Toast::error(format!(
                            "\u{201c}{subject}\u{201d} was not sent: {error}. It is in Drafts."
                        )),
                        cx,
                    );
                }
                Event::AccountsChanged | Event::DraftsChanged | Event::CalendarChanged => {}
            }
        }
        if !arrivals.is_empty() && self.settings.notifications && self.external {
            let service = self.service.clone();
            cx.background_executor()
                .spawn(async move {
                    if let Ok(rows) = service.rows(&arrivals) {
                        crate::platform::notify(&rows);
                    }
                })
                .detach();
        }
        self.refresh_accounts(cx);
        self.refresh_view(false, cx);
        self.refresh_open(window, cx);
    }

    /// Accounts, folders, counts and drafts.
    pub fn refresh_accounts(&mut self, cx: &mut Context<Self>) {
        let task = service::disk(&self.service, cx, |s| {
            let (accounts, drafts) = (s.accounts()?, s.drafts()?);
            let errors: HashMap<DraftId, String> = drafts
                .iter()
                .filter_map(|d| d.id)
                .filter_map(|id| Some((id, s.draft_error(id).ok()??)))
                .collect();
            let notices: Vec<(AccountId, String)> = accounts
                .iter()
                .filter_map(|a| Some((a.id, s.take_notice(a.id)?)))
                .collect();
            let lists = (s.folders()?, s.counts()?);
            Ok::<_, bemail_engine::Error>((accounts, lists, drafts, errors, notices))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok((accounts, (folders, counts), drafts, errors, notices)) => {
                        this.draft_errors = errors;
                        this.notices.extend(notices);
                        this.notices
                            .retain(|id, _| accounts.iter().any(|a| a.id == *id));
                        this.accounts = accounts;
                        this.folders = folders;
                        this.counts = counts;
                        this.drafts = drafts;
                        this.accounts_loaded = true;
                        // What the view or filter named may be gone.
                        let gone_folder = matches!(this.view, View::Folder(id)
                            if !this.folders.iter().any(|f| f.id == id));
                        let gone_account = matches!(this.chip, Chip::Account(id)
                            if !this.accounts.iter().any(|a| a.id == id));
                        if gone_folder || gone_account {
                            this.view = View::AllInboxes;
                            this.chip = Chip::All;
                            this.refresh_view(true, cx);
                        }
                        if let Some(url) = this.waiting_mailto.take() {
                            this.compose_mailto(&url, cx);
                        }
                        let accounts = this.accounts.clone();
                        let notices = this.notices.clone();
                        this.accounts_view.update(cx, |view, cx| {
                            view.notices = notices;
                            view.set_accounts(accounts, cx)
                        });
                        for composer in &this.composers {
                            let accounts = this.accounts.clone();
                            composer
                                .update(cx, |c, cx| c.set_accounts(accounts, cx))
                                .ok();
                        }
                    }
                    Err(error) => this.show_toast(Toast::error(error.to_string()), cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn query(&self, cx: &App) -> Query {
        Query {
            scope: match self.view {
                View::AllInboxes | View::Drafts => Scope::AllInboxes,
                View::Starred => Scope::Starred,
                View::Outbox => Scope::Outbox,
                View::Folder(id) => Scope::Folder(id),
            },
            account: match self.chip {
                Chip::Account(id) => Some(id),
                _ => None,
            },
            unread_only: self.chip == Chip::Unread,
            search: self.search.read(cx).value().trim().to_string(),
            oldest_first: self.oldest_first,
        }
    }

    pub fn view_pending(&self) -> bool {
        self.view_applied != self.view_generation
    }

    /// Re-runs the query. The old list stays up until the new one arrives. `from_top` when
    /// the user asked for something else, not when mail changed underneath.
    pub fn refresh_view(&mut self, from_top: bool, cx: &mut Context<Self>) {
        self.view_generation += 1;
        let generation = self.view_generation;
        let query = self.query(cx);
        let visible = if from_top {
            0..0
        } else {
            self.visible_rows.clone()
        };
        let task = service::disk(&self.service, cx, move |s| {
            let ids = s.list(&query)?;
            let mut pages = Vec::new();
            let first = visible.start / crate::paging::PAGE;
            let last = visible.end.saturating_sub(1) / crate::paging::PAGE;
            for page in first..=last.max(first) {
                let span = Pages::<MessageRow>::span(page, ids.len());
                pages.push((page, s.rows(&ids[span])?));
            }
            Ok::<_, bemail_engine::Error>((ids, pages))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                // A newer query has been asked for since.
                if generation != this.view_generation {
                    return;
                }
                match result {
                    Ok((ids, pages)) => {
                        this.ids = Arc::new(ids);
                        this.pages = Pages::default();
                        for (page, rows) in pages {
                            this.pages.put(page, rows);
                        }
                        if this.view != View::Drafts {
                            this.selection.retain(&this.ids);
                        }
                        this.list_error = None;
                        if from_top {
                            this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                        }
                    }
                    Err(error) => this.list_error = Some(error.to_string()),
                }
                this.view_applied = generation;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The row at `ix` if its page is cached; otherwise starts loading the page.
    pub fn row(&mut self, ix: usize, cx: &mut Context<Self>) -> Option<MessageRow> {
        if let Some(row) = self.pages.row(ix) {
            return Some(row.clone());
        }
        if let Some(page) = self.pages.request(ix) {
            let (ids, generation) = (self.ids.clone(), self.view_applied);
            let task = service::disk(&self.service, cx, move |s| {
                s.rows(&ids[Pages::<MessageRow>::span(page, ids.len())])
            });
            cx.spawn(async move |this, cx| {
                let rows = task.await;
                this.update(cx, |this, cx| {
                    if generation != this.view_applied {
                        return;
                    }
                    match rows {
                        Ok(rows) => this.pages.put(page, rows),
                        Err(_) => this.pages.failed(page),
                    }
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        None
    }

    pub fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.screen = Screen::Mail;
        self.view = view;
        self.selection.clear();
        self.close_message(cx);
        self.refresh_view(true, cx);
        cx.notify();
    }

    pub fn set_chip(&mut self, chip: Chip, cx: &mut Context<Self>) {
        self.chip = chip;
        self.refresh_view(true, cx);
        cx.notify();
    }

    fn open_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let query = self.query(cx);
        let task = service::disk(&self.service, cx, move |s| {
            s.list(&query).map(|ids| ids.first().copied())
        });
        cx.spawn_in(window, async move |this, cx| {
            let first = task.await;
            this.update_in(cx, |this, window, cx| {
                if let (Ok(Some(id)), None) = (first, this.selection.lead) {
                    this.selection
                        .click(&[id], id, crate::selection::Click::One);
                    // The newest message is open at start, but stays unread.
                    this.load(id, false, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn close_message(&mut self, cx: &mut Context<Self>) {
        self.open_generation += 1;
        self.message = None;
        self.missing = None;
        self.waiting_error = None;
        self.conversation.clear();
        self.content = Content::Text;
        cx.notify();
    }

    /// Opens a message and marks it read.
    pub fn open(&mut self, id: MessageId, window: &mut Window, cx: &mut Context<Self>) {
        self.load(id, true, window, cx);
    }

    fn load(
        &mut self,
        id: MessageId,
        mark_read: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_generation += 1;
        let generation = self.open_generation;
        if self.message.as_ref().is_none_or(|m| m.row.id != id) {
            self.message = None;
            self.conversation.clear();
            self.content = Content::Loading;
        }
        self.missing = None;
        let service = self.service.clone();
        let header = self.service.clone();
        let allow_remote = self.settings.show_remote_images;
        let look = self.mail_look(id);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let loaded = service::network(service, cx, move |s| {
                let message = s.message(id)?;
                if mark_read && message.row.unread {
                    s.set_read(&[id], true)?;
                }
                let conversation = s.conversation(id)?;
                let waiting = s
                    .outbox_draft(id)
                    .and_then(|draft| s.draft_error(draft).ok().flatten());
                Ok::<_, bemail_engine::Error>((message, conversation, waiting))
            })
            .await
            .and_then(|result| result);
            // Sanitising a large mail takes a while, so it is done off the UI thread too.
            let loaded = match loaded {
                Ok((mut message, conversation, waiting)) => {
                    message.row.unread &= !mark_read;
                    let (message, prepared) = cx
                        .background_executor()
                        .spawn(async move {
                            let prepared = message.html.as_deref().map(|source| {
                                html::prepare(source, &message.row.subject, allow_remote, look)
                            });
                            (message, prepared)
                        })
                        .await;
                    Ok((message, conversation, prepared, waiting))
                }
                // The text may not be here yet; the header is, so show that.
                Err(error) => {
                    let row = cx
                        .background_executor()
                        .spawn(async move { header.rows(&[id]).ok()?.into_iter().next() })
                        .await;
                    Err((error, row))
                }
            };
            this.update_in(cx, |this, window, cx| {
                if generation != this.open_generation {
                    return;
                }
                match loaded {
                    Ok((message, conversation, prepared, waiting)) => {
                        this.waiting_error = waiting;
                        this.remote_shown = allow_remote;
                        this.show_message(message, conversation, prepared, window, cx);
                        // The theme changed in the meantime.
                        if look != this.mail_look(id) {
                            this.render_again(window, cx);
                        }
                    }
                    Err((error, row)) => {
                        this.content = Content::Failed(error.to_string());
                        if let Some(row) = row {
                            this.message = None;
                            this.conversation.clear();
                            this.missing = Some((row, error.to_string()));
                        }
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn show_message(
        &mut self,
        message: Message,
        conversation: Vec<MessageRow>,
        prepared: Option<html::Prepared>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for row in self.pages.rows_mut() {
            if row.id == message.row.id {
                row.unread = message.row.unread;
            }
        }
        let first_name = crate::format::name(&message.row.from)
            .split(' ')
            .next()
            .unwrap_or_default()
            .to_string();
        let changed = self
            .message
            .as_ref()
            .is_none_or(|m| m.row.id != message.row.id);
        if changed {
            let placeholder = format!("Quick reply to {first_name}");
            self.quick.update(cx, |quick, cx| {
                quick.set_value("", window, cx);
                quick.set_placeholder(placeholder, window, cx);
            });
        }
        self.load_previews(&message, cx);
        self.message = Some(Arc::new(message));
        self.conversation = conversation;
        match prepared {
            Some(prepared) => {
                self.show_document(prepared.document, prepared.blocked_remote, window, cx)
            }
            None => self.content = Content::Text,
        }
        cx.notify();
    }

    /// Mail changed: bring the open message up to date without reloading its page.
    fn refresh_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.message.clone() else {
            return;
        };
        let id = open.row.id;
        let generation = self.open_generation;
        let task = service::disk(&self.service, cx, move |s| {
            let waiting = s
                .outbox_draft(id)
                .and_then(|draft| s.draft_error(draft).ok().flatten());
            let conversation = s.conversation(id).unwrap_or_default();
            Ok::<_, bemail_engine::Error>((s.rows(&[id])?, conversation, waiting))
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, _, cx| {
                if generation != this.open_generation {
                    return;
                }
                let Ok((rows, conversation, waiting)) = result else {
                    return;
                };
                this.waiting_error = waiting;
                match rows.into_iter().next() {
                    Some(row) => {
                        if let Some(message) = &mut this.message {
                            Arc::make_mut(message).row = row;
                        }
                        this.conversation = conversation;
                    }
                    None => this.close_message(cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Copies image attachments to the cache so they can be shown.
    fn load_previews(&mut self, message: &Message, cx: &mut Context<Self>) {
        const LIMIT: u64 = 10 * 1024 * 1024;
        let images: Vec<(AttachmentId, PathBuf)> = message
            .attachments
            .iter()
            .filter(|a| {
                matches!(
                    a.mime_type.as_str(),
                    "image/png" | "image/jpeg" | "image/gif" | "image/webp"
                ) && a.size <= LIMIT
                    && !self.previews.contains_key(&a.id)
            })
            .take(6)
            .map(|a| {
                let name = crate::mail::safe_file_name(&a.name);
                let folder = self.data_dir.join("preview").join(a.id.to_string());
                (a.id, folder.join(name))
            })
            .collect();
        for (id, path) in images {
            let service = self.service.clone();
            cx.spawn(async move |this, cx| {
                let target = path.clone();
                let saved = service::network(service, cx, move |s| {
                    if let Some(folder) = target.parent() {
                        std::fs::create_dir_all(folder)
                            .map_err(|e| bemail_engine::Error::Storage(e.to_string()))?;
                    }
                    s.save_attachment(id, target)
                })
                .await
                .and_then(|r| r);
                this.update(cx, |this, cx| {
                    if saved.is_ok() {
                        this.previews.insert(id, path);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
    }

    /// Asks where, then writes the attachment there.
    pub fn save_attachment(
        &mut self,
        id: AttachmentId,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = downloads_dir();
        let name = crate::mail::safe_file_name(name);
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        let service = self.service.clone();
        cx.spawn_in(window, async move |this, cx| {
            let target = match chosen.await {
                Ok(Ok(Some(path))) => path,
                Ok(Err(error)) => {
                    this.update(cx, |this, cx| {
                        this.show_toast(
                            Toast::error(format!("Could not open the file dialog: {error}")),
                            cx,
                        )
                    })
                    .ok();
                    return;
                }
                // Cancelled.
                _ => return,
            };
            let shown = target.display().to_string();
            let saved = service::network(service, cx, move |s| s.save_attachment(id, target))
                .await
                .and_then(|r| r);
            this.update(cx, |this, cx| {
                let toast = match saved {
                    Ok(()) => Toast::info(format!("Saved to {shown}")),
                    Err(error) => Toast::error(error.to_string()),
                };
                this.show_toast(toast, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Loads a complete HTML document into the web view, or falls back to text.
    pub fn show_document(
        &mut self,
        document: String,
        blocked_remote: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.page_generation += 1;
        self.content = match self.load_into_webview(&document, window, cx) {
            Ok(()) => {
                self.await_page(cx);
                Content::Web { blocked_remote }
            }
            Err(reason) => Content::Fallback { reason },
        };
        #[cfg(test)]
        {
            self.last_document = document;
        }
        cx.notify();
    }

    /// Keeps the web view away until it has the new page, so that neither the old one nor
    /// an empty one flashes by. Not for long: pictures from the network can take a while.
    fn await_page(&mut self, cx: &mut Context<Self>) {
        self.page_ready = false;
        self.show_page_in(400, cx);
    }

    fn show_page_in(&self, milliseconds: u64, cx: &mut Context<Self>) {
        let generation = self.page_generation;
        let pause = cx
            .background_executor()
            .timer(std::time::Duration::from_millis(milliseconds));
        cx.spawn(async move |this, cx| {
            pause.await;
            this.update(cx, |this, cx| {
                if generation == this.page_generation && !this.page_ready {
                    this.page_ready = true;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// The colours a message is shown in; `None` for those it was written with.
    fn mail_look(&self, id: MessageId) -> Option<HtmlTheme> {
        // A light page is what mails are written for: there is nothing to go back to.
        let original = self.theme.dark && self.original_colours.contains(&id);
        (!original).then(|| self.theme.mail())
    }

    /// The colour under the open HTML mail.
    fn sheet_colour(&self) -> u32 {
        let id = self.message.as_ref().map(|m| m.row.id);
        id.map_or(Some(self.theme.mail()), |id| self.mail_look(id))
            .map_or(0xff_ffff, |look| look.background)
    }

    /// Whether the open message can switch between the app's dark colours and its own.
    pub fn can_switch_colours(&self) -> bool {
        self.theme.dark && self.message.as_ref().is_some_and(|m| m.html.is_some())
    }

    pub fn toggle_original_colours(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.message.as_ref().map(|m| m.row.id) else {
            return;
        };
        if !self.original_colours.remove(&id) {
            self.original_colours.insert(id);
        }
        self.render_again(window, cx);
    }

    /// Makes the page of the open HTML mail anew: other colours, or its pictures too.
    fn render_again(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message) = self.message.clone().filter(|m| m.html.is_some()) else {
            return;
        };
        self.page_generation += 1;
        // The page on screen has the old colours.
        self.page_ready = false;
        let (opened, page) = (self.open_generation, self.page_generation);
        let (look, allow_remote) = (self.mail_look(message.row.id), self.remote_shown);
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let prepared = cx
                .background_executor()
                .spawn(async move {
                    let source = message.html.as_deref().unwrap_or_default();
                    html::prepare(source, &message.row.subject, allow_remote, look)
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                if opened == this.open_generation && page == this.page_generation {
                    // What is still left out once pictures are allowed stays out.
                    let blocked = prepared.blocked_remote && !allow_remote;
                    this.show_document(prepared.document, blocked, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Starts the web engine before the first HTML mail needs it. It holds the UI thread,
    /// most noticeably on a cold start of WebView2.
    pub fn warm_webview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.no_webview.is_none() && self.webview.is_none() {
            match self.create_webview(window, cx) {
                Ok(view) => {
                    view.update(cx, |view, _| view.hide());
                    self.webview = Some(view);
                }
                Err(error) => eprintln!("web view unavailable: {error}"),
            }
        }
    }

    fn create_webview(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> wry::Result<Entity<WebView>> {
        webview::create(
            self.web_events.clone(),
            &self.data_dir.join("webview"),
            self.sheet_colour(),
            window,
            cx,
        )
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
        let view = match &self.webview {
            Some(view) => view.clone(),
            None => {
                let start = std::time::Instant::now();
                let view = self
                    .create_webview(window, cx)
                    .map_err(|error| format!("web view unavailable: {error}"))?;
                view.update(cx, |view, _| view.hide());
                self.webview = Some(view.clone());
                self.webview_create = Some(start.elapsed());
                view
            }
        };
        let background = webview::rgba(self.sheet_colour());
        view.update(cx, |view, _| {
            // Only the moment before the page is painted depends on it.
            let _ = view.raw().set_background_color(background);
            view.raw()
                .load_html(document)
                .map_err(|error| format!("page failed to load: {error}"))
        })
    }

    /// The web view is a native layer above everything GPUI draws, so it is shown only
    /// while nothing needs to be on top of it.
    pub fn web_wanted(&self) -> bool {
        self.screen == Screen::Mail
            && matches!(
                self.overlay,
                None | Some(Overlay::Menu {
                    covers_page: false,
                    ..
                })
            )
            && self.selection.len() <= 1
            && self.message.is_some()
            && matches!(self.content, Content::Web { .. })
    }

    /// Wanted, and holding the right page.
    pub fn web_shown(&self) -> bool {
        self.web_wanted() && self.page_ready
    }

    fn sync_webview(&mut self, cx: &mut Context<Self>) {
        let wanted = self.web_wanted();
        let Some(view) = &self.webview else {
            return;
        };
        if view.read(cx).visible() != wanted {
            view.update(cx, |view, _| if wanted { view.show() } else { view.hide() });
        }
        if wanted && !self.page_ready {
            // A hidden view paints nothing, so it would come back with the page before. It
            // gets the new one outside the window; laying it out brings it back in.
            view.update(cx, |view, _| {
                let mut size = view.bounds().size;
                if size.width <= px(0.) || size.height <= px(0.) {
                    size = gpui_kit::size(px(640.), px(420.));
                }
                let away = gpui_kit::Bounds::new(gpui_kit::point(px(-10_000.), px(0.)), size);
                let _ = view.set_geometry(away, away);
            });
        }
    }

    pub fn show_remote_images(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.remote_shown = true;
        self.render_again(window, cx);
    }

    fn web_event(&mut self, event: WebEvent, cx: &mut Context<Self>) {
        if let WebEvent::External(url) = &event
            && self.external
        {
            self.open_link(url, cx);
        }
        if event == WebEvent::Loaded && !self.page_ready {
            // A moment more to paint what has been loaded.
            self.show_page_in(40, cx);
        }
        self.web_log.push(event);
    }

    /// Web links go to the browser; `mailto:` opens the editor here.
    pub fn open_link(&mut self, url: &str, cx: &mut Context<Self>) {
        let lower = url.to_ascii_lowercase();
        if lower.starts_with("mailto:") {
            self.compose_mailto(url, cx);
        } else if lower.starts_with("http:") || lower.starts_with("https:") {
            cx.open_url(url);
        }
    }

    pub fn show_accounts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.screen = Screen::Accounts;
        self.folder_pane = false;
        self.accounts_view
            .update(cx, |view, cx| view.show_choices(window, cx));
        cx.notify();
    }

    /// The calendar takes the window; its keys work at once.
    pub fn show_calendar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.screen = Screen::Calendar;
        self.folder_pane = false;
        let calendar = match &self.calendar {
            Some(calendar) => calendar.clone(),
            None => {
                let (service, theme) = (self.service.clone(), self.theme);
                let calendar = cx.new(|cx| {
                    calendar::CalendarScreen::new(service, theme, zone_name(), window, cx)
                });
                self._subscriptions
                    .push(cx.subscribe_in(&calendar, window, Self::calendar_event));
                self.calendar = Some(calendar.clone());
                calendar
            }
        };
        window.focus(&calendar.focus_handle(cx), cx);
        cx.notify();
    }

    fn calendar_event(
        &mut self,
        _: &Entity<calendar::CalendarScreen>,
        event: &calendar::CalendarScreenEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            calendar::CalendarScreenEvent::Calendars => self.show_calendar_settings(window, cx),
            calendar::CalendarScreenEvent::UpdatePassword(id) => {
                self.update_password(*id, window, cx)
            }
            calendar::CalendarScreenEvent::Leave => window.remove_window(),
        }
    }

    /// Whether the window may go now. If an event has unsaved changes, shows them and asks;
    /// giving them up then closes the window.
    pub fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // Without accounts the calendar is not on screen, so it could not ask.
        let Some(calendar) = self
            .calendar
            .clone()
            .filter(|calendar| !self.accounts.is_empty() && calendar.read(cx).unsaved(cx))
        else {
            return true;
        };
        self.overlay = None;
        self.show_calendar(window, cx);
        calendar.update(cx, |calendar, cx| calendar.leave(window, cx));
        // Quit may have been chosen in an editor's window.
        window.activate_window();
        false
    }

    /// The window's own close button.
    pub fn close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(window, cx) {
            window.remove_window();
        }
    }

    /// Settings, with the calendars in view.
    pub fn show_calendar_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.screen = Screen::Settings;
        self.settings_scroll
            .scroll_to_top_of_item(settings_screen::CALENDARS);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn calendar_settings_event(
        &mut self,
        _: &Entity<calendar_settings::CalendarSettings>,
        event: &calendar_settings::CalendarSettingsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use calendar_settings::CalendarSettingsEvent as E;
        match event {
            E::Failed(text) => self.show_toast(Toast::error(text.clone()), cx),
            E::UpdatePassword(id) => self.update_password(*id, window, cx),
        }
    }

    fn update_password(&mut self, id: AccountId, window: &mut Window, cx: &mut Context<Self>) {
        self.show_accounts(window, cx);
        self.accounts_view
            .update(cx, |view, cx| view.edit(id, window, cx));
    }

    fn accounts_event(
        &mut self,
        _: &Entity<accounts::Accounts>,
        event: &accounts::AccountsEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            accounts::AccountsEvent::Done => {
                self.screen = Screen::Mail;
                window.focus(&self.focus, cx);
                self.set_view(View::AllInboxes, cx);
            }
            accounts::AccountsEvent::SetUpPhone => self.set_up_phone(window, cx),
            accounts::AccountsEvent::Changed => {
                self.refresh_accounts(cx);
                self.refresh_view(false, cx);
            }
            accounts::AccountsEvent::AskRemove(id, name) => {
                let id = *id;
                let body = format!(
                    "{name}, its password and the mail saved here will be removed. Nothing changes on the server."
                );
                self.confirm(
                    "Remove account?",
                    body,
                    "Remove",
                    overlay::Confirmed::RemoveAccount(id),
                    window,
                    cx,
                );
            }
        }
    }

    pub fn check_mail(&mut self, cx: &mut Context<Self>) {
        let task = service::disk(&self.service, cx, |s| s.sync(None));
        cx.spawn(async move |this, cx| {
            if let Err(error) = task.await {
                this.update(cx, |this, cx| {
                    this.show_toast(Toast::error(error.to_string()), cx)
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn own_addresses(&self) -> Vec<String> {
        self.accounts
            .iter()
            .map(|a| a.settings.email.clone())
            .collect()
    }

    /// The queued draft behind the open message, when it is waiting to be sent.
    pub fn waiting(&self) -> Option<DraftId> {
        let message = self.message.as_ref()?;
        self.service.outbox_draft(message.row.id)
    }

    pub fn account(&self, id: AccountId) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    pub fn folder_role(&self, folder: FolderId) -> Option<FolderRole> {
        self.folders.iter().find(|f| f.id == folder).map(|f| f.role)
    }

    /// One line on how checking for mail stands.
    pub fn sync_status(&self) -> String {
        let zone = jiff::tz::TimeZone::system();
        let mut last = None;
        for account in &self.accounts {
            match &account.state {
                SyncState::Syncing { done, total } => {
                    return if *total > 1 {
                        format!("Checking\u{2026} {done} of {total}")
                    } else {
                        "Checking\u{2026}".into()
                    };
                }
                SyncState::UpToDate { at } => last = last.max(Some(*at)),
                SyncState::Offline { .. } => return "Offline".into(),
                SyncState::Failed(_) => return "Needs attention".into(),
                SyncState::New => {}
            }
        }
        match last {
            Some(at) => format!("Checked {}", crate::format::clock(at, &zone)),
            None => "Not checked yet".into(),
        }
    }
}

/// This computer's time zone, by the name the engine knows it by.
fn zone_name() -> String {
    jiff::tz::TimeZone::system()
        .iana_name()
        .unwrap_or("UTC")
        .to_string()
}

fn downloads_dir() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let downloads = home.join("Downloads");
    if downloads.is_dir() { downloads } else { home }
}

impl Render for Mail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(text) = self.quick_restore.take() {
            self.quick
                .update(cx, |quick, cx| quick.set_value(text, window, cx));
        }
        self.sync_webview(cx);
        let t = self.theme;
        let mac = self.layout == Layout::Mac;
        let first_run = self.accounts_loaded && self.accounts.is_empty();
        let body = div().flex_1().min_h_0().flex().gap(px(16.)).map(|d| {
            if mac {
                d.p(px(14.))
            } else {
                d.px(px(16.)).pt(px(4.)).pb(px(16.))
            }
        });
        // A toast gets a strip of its own on the other screens, so it covers nothing there.
        let strip = if self.toast.is_some() && (self.screen != Screen::Mail || first_run) {
            px(72.)
        } else {
            px(0.)
        };
        let above_toast = || div().flex_1().min_w_0().min_h_0().flex().pb(strip);
        let body = if first_run {
            body.child(above_toast().child(self.accounts_view.clone()))
        } else {
            let body = body.child(self.navigation(cx));
            match self.screen {
                Screen::Mail => body
                    .child(self.list_column(window, cx))
                    .child(self.reader(window, cx)),
                Screen::Calendar => body.child(above_toast().children(self.calendar.clone())),
                Screen::Accounts => body.child(above_toast().child(self.accounts_view.clone())),
                Screen::Settings => body.child(above_toast().child(self.settings_screen(cx))),
            }
        };
        div()
            .key_context("Mail")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NewMessage, _, cx| this.new_message(cx)))
            .on_action(cx.listener(|this, _: &Reply, _, cx| this.reply(false, cx)))
            .on_action(cx.listener(|this, _: &ReplyAll, _, cx| this.reply(true, cx)))
            .on_action(cx.listener(|this, _: &Forward, _, cx| this.forward(cx)))
            .on_action(cx.listener(|this, _: &Archive, window, cx| {
                this.move_selected(FolderRole::Archive, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Spam, window, cx| {
                this.move_selected(FolderRole::Spam, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Delete, window, cx| this.delete_selected(window, cx)))
            .on_action(cx.listener(|this, _: &MoveMessage, window, cx| {
                let at = gpui_kit::point(window.viewport_size().width - px(300.), px(150.));
                this.open_move_menu(at, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleRead, _, cx| this.toggle_read(cx)))
            .on_action(cx.listener(|this, _: &ToggleStar, _, cx| this.toggle_star(cx)))
            .on_action(cx.listener(|this, _: &CheckMail, _, cx| this.check_mail(cx)))
            .on_action(cx.listener(|this, _: &UndoLast, window, cx| this.undo(window, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| {
                this.screen = Screen::Settings;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &OpenCalendar, window, cx| {
                if this.accounts_loaded && !this.accounts.is_empty() {
                    this.show_calendar(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                this.screen = Screen::Mail;
                this.search
                    .update(cx, |search, cx| search.focus(window, cx));
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.escape(window, cx)))
            .on_action(
                cx.listener(|this, _: &SelectPrevious, window, cx| {
                    this.step(-1, false, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &SelectNext, window, cx| this.step(1, false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ExtendPrevious, window, cx| this.step(-1, true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ExtendNext, window, cx| this.step(1, true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &SelectEvery, _, cx| {
                if this.screen == Screen::Mail {
                    this.selection.all(&this.ids);
                    cx.notify();
                }
            }))
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(t.bg)
            .text_color(t.ink)
            .font_family(crate::FONT)
            .when(!mac, |d| d.child(self.title_bar(window, cx)))
            .child(body)
            .children(self.overlay_layer(window, cx))
    }
}
