//! beMAIL's engine for Android, through UniFFI.
//!
//! Every method of [`MailCore`] may block on disk or network: call it off the main thread.
//! Records that the engine already defines are declared here as UniFFI "remote" types, so
//! the compiler checks that they stay the same as the engine's.

mod calendar;
mod html;

pub use bemail_engine::colour::HtmlTheme;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use bemail_engine::{
    AccountKind, AccountSettings, AddStep, Address, Attachment, ComposeKind, Counts, Engine,
    EngineOptions, Error, Event, Folder, FolderRole, MailService, Message, MessageRow, Pop3Options,
    Query, SEND_INTERRUPTED, Scope, Secret, SecretStore, Security, Server, SyncState,
};
use zeroize::Zeroize;

uniffi::setup_scaffolding!("bemail");

#[uniffi::remote(Enum)]
pub enum AccountKind {
    Gmail,
    Outlook,
    Imap,
    Pop3,
}

#[uniffi::remote(Enum)]
pub enum Security {
    Tls,
    StartTls,
}

#[uniffi::remote(Enum)]
pub enum FolderRole {
    Inbox,
    Sent,
    Drafts,
    Archive,
    Spam,
    Trash,
    Custom,
}

#[uniffi::remote(Enum)]
pub enum ComposeKind {
    New,
    Reply,
    ReplyAll,
    Forward,
}

#[uniffi::remote(Enum)]
pub enum AddStep {
    Incoming,
    Outgoing,
    Saving,
}

#[uniffi::remote(Enum)]
pub enum Scope {
    AllInboxes,
    Starred,
    Outbox,
    Folder(i64),
}

#[uniffi::remote(Record)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub security: Security,
}

#[uniffi::remote(Record)]
pub struct Pop3Options {
    pub leave_on_server: bool,
    pub delete_after_days: Option<u32>,
}

#[uniffi::remote(Record)]
pub struct AccountSettings {
    pub name: String,
    pub display_name: String,
    pub email: String,
    pub username: String,
    pub kind: AccountKind,
    pub incoming: Server,
    pub outgoing: Server,
    pub pop3: Option<Pop3Options>,
    pub check_every_minutes: u32,
    pub in_all_inboxes: bool,
}

#[uniffi::remote(Record)]
pub struct Folder {
    pub id: i64,
    pub account: i64,
    pub name: String,
    pub role: FolderRole,
    pub unread: u32,
    pub total: u32,
}

#[uniffi::remote(Record)]
pub struct Address {
    pub name: String,
    pub email: String,
}

#[uniffi::remote(Record)]
pub struct Query {
    pub scope: Scope,
    pub account: Option<i64>,
    pub unread_only: bool,
    pub search: String,
    pub oldest_first: bool,
}

#[uniffi::remote(Record)]
pub struct MessageRow {
    pub id: i64,
    pub account: i64,
    pub from: Address,
    pub subject: String,
    pub preview: String,
    pub date: i64,
    pub unread: bool,
    pub starred: bool,
    pub has_attachments: bool,
}

#[uniffi::remote(Record)]
pub struct Attachment {
    pub id: i64,
    pub name: String,
    pub mime_type: String,
    pub size: u64,
}

#[uniffi::remote(Record)]
pub struct Message {
    pub row: MessageRow,
    pub folder: i64,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub reply_to: Vec<Address>,
    pub text: String,
    pub html: Option<String>,
    pub attachments: Vec<Attachment>,
}

#[uniffi::remote(Record)]
pub struct Counts {
    pub all_inboxes_unread: u32,
    pub starred: u32,
    pub drafts: u32,
    pub outbox: u32,
}

/// The engine's [`Error`]; `text` is safe to show and never holds a password.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum MailError {
    #[error("{text}")]
    Auth { text: String },
    #[error("{text}")]
    Connect { text: String },
    #[error("{text}")]
    Tls { text: String },
    #[error("{text}")]
    Server { text: String },
    #[error("{text}")]
    Unsupported { text: String },
    #[error("{text}")]
    Invalid { field: String, text: String },
    #[error("{text}")]
    NotFound { text: String },
    #[error("{text}")]
    Secrets { text: String },
    #[error("{text}")]
    Storage { text: String },
}

impl From<Error> for MailError {
    fn from(error: Error) -> Self {
        let text = error.to_string();
        match error {
            Error::Auth | Error::Refused { .. } => Self::Auth { text },
            Error::Connect { .. } => Self::Connect { text },
            Error::Tls { .. } => Self::Tls { text },
            Error::Server(_) => Self::Server { text },
            Error::Unsupported(_) => Self::Unsupported { text },
            Error::Invalid { field, .. } => Self::Invalid {
                field: field.to_owned(),
                text,
            },
            Error::NotFound => Self::NotFound { text },
            Error::Secrets(_) => Self::Secrets { text },
            Error::Storage(_) => Self::Storage { text },
        }
    }
}

type Result<T> = std::result::Result<T, MailError>;

/// Why an account needs the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum Problem {
    Password,
    Certificate,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum AccountState {
    New,
    Syncing { done: u32, total: u32 },
    UpToDate { at: i64 },
    Offline { since: i64 },
    Failed { problem: Problem, text: String },
}

impl From<SyncState> for AccountState {
    fn from(state: SyncState) -> Self {
        match state {
            SyncState::New => Self::New,
            SyncState::Syncing { done, total } => Self::Syncing { done, total },
            SyncState::UpToDate { at } => Self::UpToDate { at },
            SyncState::Offline { since } => Self::Offline { since },
            SyncState::Failed(error) => Self::Failed {
                problem: match error {
                    Error::Auth | Error::Refused { .. } => Problem::Password,
                    Error::Tls { .. } => Problem::Certificate,
                    _ => Problem::Other,
                },
                text: error.to_string(),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct AccountInfo {
    pub id: i64,
    pub settings: AccountSettings,
    pub state: AccountState,
    pub unread: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Draft {
    pub id: Option<i64>,
    pub account: i64,
    pub kind: ComposeKind,
    pub source: Option<i64>,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub bcc: Vec<Address>,
    pub subject: String,
    pub text: String,
    pub html: Option<String>,
    /// Paths of files in the app's own storage.
    pub attachments: Vec<String>,
}

impl From<Draft> for bemail_engine::Draft {
    fn from(d: Draft) -> Self {
        Self {
            id: d.id,
            account: d.account,
            kind: d.kind,
            source: d.source,
            to: d.to,
            cc: d.cc,
            bcc: d.bcc,
            subject: d.subject,
            text: d.text,
            html: d.html,
            attachments: d.attachments.into_iter().map(PathBuf::from).collect(),
        }
    }
}

impl From<bemail_engine::Draft> for Draft {
    fn from(d: bemail_engine::Draft) -> Self {
        Self {
            id: d.id,
            account: d.account,
            kind: d.kind,
            source: d.source,
            to: d.to,
            cc: d.cc,
            bcc: d.bcc,
            subject: d.subject,
            text: d.text,
            html: d.html,
            attachments: d
                .attachments
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SavedDraft {
    pub draft: Draft,
    /// Why it came back from the outbox.
    pub error: Option<String>,
    /// It may already have been delivered: ask before sending it again.
    pub maybe_sent: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct MessageList {
    pub ids: Vec<i64>,
    /// How many of the first ids are dated `today_from` or later.
    pub today: u32,
}

/// A message that arrived unread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct Arrival {
    pub account: i64,
    pub message: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MailEvent {
    AccountsChanged,
    MailChanged {
        account: i64,
    },
    DraftsChanged,
    /// Calendars, events, their states or conflicts changed.
    CalendarChanged,
    Sent {
        account: i64,
        subject: String,
    },
    SendFailed {
        account: i64,
        subject: String,
        text: String,
    },
}

/// The colours of the page a mail is shown on, as `0xRRGGBB`.
#[uniffi::remote(Record)]
pub struct HtmlTheme {
    pub dark: bool,
    pub background: u32,
    pub text: u32,
    pub muted: u32,
    pub link: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct RenderedHtml {
    /// A complete, sanitised document with its own content security policy.
    pub document: String,
    /// Remote pictures were left out.
    pub blocked_remote: bool,
}

/// Turns an untrusted mail body into a document that runs nothing and, unless
/// `allow_remote`, loads nothing. With a `theme` it takes the app's colours; without, it
/// lies on a white sheet as it was written.
#[uniffi::export]
pub fn render_html(html: String, allow_remote: bool, theme: Option<HtmlTheme>) -> RenderedHtml {
    html::render(&html, allow_remote, theme)
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum SecretError {
    #[error("{reason}")]
    Unavailable { reason: String },
}

impl From<uniffi::UnexpectedUniFFICallbackError> for SecretError {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Unavailable {
            reason: error.reason,
        }
    }
}

/// Passwords, kept by the app under an Android Keystore key.
#[uniffi::export(with_foreign)]
pub trait PlatformSecrets: Send + Sync {
    fn get(&self, key: String) -> std::result::Result<Option<Vec<u8>>, SecretError>;
    fn set(&self, key: String, secret: Vec<u8>) -> std::result::Result<(), SecretError>;
    fn delete(&self, key: String) -> std::result::Result<(), SecretError>;
}

#[uniffi::export(with_foreign)]
pub trait MailListener: Send + Sync {
    fn on_event(&self, event: MailEvent);
}

#[uniffi::export(with_foreign)]
pub trait AddProgress: Send + Sync {
    fn on_step(&self, step: AddStep);
}

struct Secrets(Arc<dyn PlatformSecrets>);

fn secret_error(e: SecretError) -> Error {
    Error::Secrets(e.to_string())
}

/// Takes the bytes of a secret without leaving a copy behind.
fn to_secret(bytes: Vec<u8>) -> std::result::Result<Secret, Error> {
    String::from_utf8(bytes).map(Secret::new).map_err(|e| {
        e.into_bytes().zeroize();
        Error::Invalid {
            field: "password",
            reason: "it is not text".into(),
        }
    })
}

impl SecretStore for Secrets {
    fn get(&self, key: &str) -> bemail_engine::Result<Option<Secret>> {
        self.0
            .get(key.to_owned())
            .map_err(secret_error)?
            .map(to_secret)
            .transpose()
    }

    fn set(&self, key: &str, secret: &Secret) -> bemail_engine::Result<()> {
        self.0
            .set(key.to_owned(), secret.expose().as_bytes().to_vec())
            .map_err(secret_error)
    }

    fn delete(&self, key: &str) -> bemail_engine::Result<()> {
        self.0.delete(key.to_owned()).map_err(secret_error)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
struct Pumped {
    arrivals: Vec<Arrival>,
}

#[derive(uniffi::Object)]
pub struct MailCore {
    engine: Option<Engine>,
    events: async_channel::Receiver<Event>,
    pumped: Arc<Mutex<Pumped>>,
    /// Held while an event is being handled.
    handling: Arc<Mutex<()>>,
    pump: Mutex<Option<JoinHandle<()>>>,
}

impl MailCore {
    fn engine(&self) -> &Engine {
        // Only `drop` takes it.
        self.engine.as_ref().expect("the engine is open")
    }

    fn start(
        data_dir: String,
        secrets: Arc<dyn PlatformSecrets>,
        listener: Arc<dyn MailListener>,
        options: EngineOptions,
    ) -> Result<Arc<Self>> {
        let engine = Engine::open_with(data_dir.into(), Arc::new(Secrets(secrets)), options)?;
        let events = engine.events();
        let pumped = Arc::new(Mutex::new(Pumped::default()));
        let handling = Arc::new(Mutex::new(()));
        let pump = {
            let (events, pumped, handling) = (events.clone(), pumped.clone(), handling.clone());
            thread::Builder::new()
                .name("bemail-events".into())
                .spawn(move || {
                    while let Ok(event) = events.recv_blocking() {
                        let _busy = lock(&handling);
                        let event = match event {
                            Event::AccountsChanged => MailEvent::AccountsChanged,
                            Event::DraftsChanged => MailEvent::DraftsChanged,
                            Event::CalendarChanged => MailEvent::CalendarChanged,
                            Event::MailChanged { account, new } => {
                                lock(&pumped).arrivals.extend(
                                    new.into_iter().map(|message| Arrival { account, message }),
                                );
                                MailEvent::MailChanged { account }
                            }
                            Event::Sent { account, subject } => {
                                MailEvent::Sent { account, subject }
                            }
                            Event::SendFailed {
                                account,
                                subject,
                                error,
                            } => MailEvent::SendFailed {
                                account,
                                subject,
                                text: match error {
                                    // Say it as it is, without "the server answered".
                                    Error::Server(t) if t == SEND_INTERRUPTED => t,
                                    e => e.to_string(),
                                },
                            },
                        };
                        listener.on_event(event);
                    }
                })
                .map_err(|e| MailError::Storage {
                    text: e.to_string(),
                })?
        };
        Ok(Arc::new(Self {
            engine: Some(engine),
            events,
            pumped,
            handling,
            pump: Mutex::new(Some(pump)),
        }))
    }
}

impl Drop for MailCore {
    fn drop(&mut self) {
        // Dropping the engine stops its threads and closes the event channel.
        self.engine = None;
        if let Some(pump) = lock(&self.pump).take()
            && pump.thread().id() != thread::current().id()
        {
            let _ = pump.join();
        }
    }
}

#[uniffi::export]
impl MailCore {
    /// Opens the mail in `data_dir`. With `watch`, stays connected and checks on a timer.
    #[uniffi::constructor]
    pub fn open(
        data_dir: String,
        secrets: Arc<dyn PlatformSecrets>,
        listener: Arc<dyn MailListener>,
        watch: bool,
    ) -> Result<Arc<Self>> {
        let options = EngineOptions {
            watch,
            ..EngineOptions::default()
        };
        Self::start(data_dir, secrets, listener, options)
    }

    pub fn accounts(&self) -> Result<Vec<AccountInfo>> {
        Ok(self
            .engine()
            .accounts()?
            .into_iter()
            .map(|a| AccountInfo {
                id: a.id,
                settings: a.settings,
                state: a.state.into(),
                unread: a.unread,
            })
            .collect())
    }

    pub fn folders(&self) -> Result<Vec<Folder>> {
        Ok(self.engine().folders()?)
    }

    pub fn counts(&self) -> Result<Counts> {
        Ok(self.engine().counts()?)
    }

    pub fn discover(&self, email: String) -> Result<Option<AccountSettings>> {
        Ok(self.engine().discover(&email)?)
    }

    pub fn add_account(
        &self,
        settings: AccountSettings,
        password: Vec<u8>,
        progress: Arc<dyn AddProgress>,
    ) -> Result<i64> {
        let password = to_secret(password)?;
        Ok(self
            .engine()
            .add_account_reporting(settings, password, &mut |step| progress.on_step(step))?)
    }

    /// `password` of `None` keeps the stored one.
    pub fn update_account(
        &self,
        id: i64,
        settings: AccountSettings,
        password: Option<Vec<u8>>,
    ) -> Result<()> {
        let password = password.map(to_secret).transpose()?;
        Ok(self.engine().update_account(id, settings, password)?)
    }

    pub fn remove_account(&self, id: i64) -> Result<()> {
        Ok(self.engine().remove_account(id)?)
    }

    pub fn sync(&self, account: Option<i64>) -> Result<()> {
        Ok(self.engine().sync(account)?)
    }

    pub fn set_watching(&self, watching: bool) {
        self.engine().set_watching(watching);
    }

    /// Checks everything and returns when done; `false` if `timeout_ms` passed first.
    pub fn check(&self, timeout_ms: u64) -> Result<bool> {
        let done = self.engine().check(Duration::from_millis(timeout_ms))?;
        // Let the arrivals of this check be counted before returning.
        while !self.events.is_empty() {
            thread::sleep(Duration::from_millis(10));
        }
        thread::sleep(Duration::from_millis(20));
        drop(lock(&self.handling));
        Ok(done)
    }

    /// The check a user watches: returns once the message lists are up to date, without
    /// waiting for bodies or the outbox; `false` if `timeout_ms` passed first.
    pub fn refresh(&self, timeout_ms: u64) -> Result<bool> {
        Ok(self.engine().refresh(Duration::from_millis(timeout_ms))?)
    }

    /// The unread arrivals since the last call.
    pub fn take_arrivals(&self) -> Vec<Arrival> {
        std::mem::take(&mut lock(&self.pumped).arrivals)
    }

    /// All matches, newest first unless the query says otherwise. `today_from` splits off
    /// today's mail for the list's headings.
    pub fn list(&self, query: Query, today_from: i64) -> Result<MessageList> {
        let engine = self.engine();
        let ids = engine.list(&query)?;
        let mut today = 0;
        if !query.oldest_first {
            // The ids are in date order: find the first one from before today.
            let (mut low, mut high) = (0, ids.len());
            while low < high {
                let middle = low + (high - low) / 2;
                let row = engine.rows(&ids[middle..=middle])?;
                if row.first().is_some_and(|r| r.date >= today_from) {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            today = low as u32;
        }
        Ok(MessageList { ids, today })
    }

    pub fn rows(&self, ids: Vec<i64>) -> Result<Vec<MessageRow>> {
        Ok(self.engine().rows(&ids)?)
    }

    pub fn message(&self, id: i64) -> Result<Message> {
        Ok(self.engine().message(id)?)
    }

    /// Where a message is, without downloading anything.
    pub fn folder_of(&self, id: i64) -> Result<i64> {
        Ok(self.engine().folder_of(id)?)
    }

    pub fn conversation(&self, id: i64) -> Result<Vec<MessageRow>> {
        Ok(self.engine().conversation(id)?)
    }

    pub fn save_attachment(&self, id: i64, path: String) -> Result<()> {
        Ok(self.engine().save_attachment(id, path.into())?)
    }

    pub fn set_read(&self, ids: Vec<i64>, read: bool) -> Result<()> {
        Ok(self.engine().set_read(&ids, read)?)
    }

    pub fn set_starred(&self, ids: Vec<i64>, starred: bool) -> Result<()> {
        Ok(self.engine().set_starred(&ids, starred)?)
    }

    pub fn move_to(&self, ids: Vec<i64>, folder: i64) -> Result<()> {
        Ok(self.engine().move_to(&ids, folder)?)
    }

    pub fn move_to_role(&self, ids: Vec<i64>, role: FolderRole) -> Result<()> {
        Ok(self.engine().move_to_role(&ids, role)?)
    }

    pub fn delete_forever(&self, ids: Vec<i64>) -> Result<()> {
        Ok(self.engine().delete_forever(&ids)?)
    }

    pub fn drafts(&self) -> Result<Vec<SavedDraft>> {
        let engine = self.engine();
        engine
            .drafts()?
            .into_iter()
            .map(|d| {
                let error = match d.id {
                    Some(id) => engine.draft_error(id)?,
                    None => None,
                };
                Ok(SavedDraft {
                    maybe_sent: error.as_deref() == Some(SEND_INTERRUPTED),
                    error,
                    draft: d.into(),
                })
            })
            .collect()
    }

    pub fn save_draft(&self, draft: Draft) -> Result<i64> {
        Ok(self.engine().save_draft(draft.into())?)
    }

    pub fn delete_draft(&self, id: i64) -> Result<()> {
        Ok(self.engine().delete_draft(id)?)
    }

    pub fn send(&self, draft: Draft, delay_seconds: u32) -> Result<i64> {
        Ok(self.engine().send(draft.into(), delay_seconds)?)
    }

    /// `false` if the message has already left.
    pub fn cancel_send(&self, draft: i64) -> Result<bool> {
        Ok(self.engine().cancel_send(draft)?)
    }

    /// For a message listed under the outbox: its draft, and why it is still waiting.
    pub fn outbox_draft(&self, message: i64) -> Option<i64> {
        self.engine().outbox_draft(message)
    }

    pub fn draft_error(&self, draft: i64) -> Result<Option<String>> {
        Ok(self.engine().draft_error(draft)?)
    }

    /// Something the user should know about an account. Cleared by reading it.
    /// Addresses from the user's mail that begin, or are named, like `prefix`.
    pub fn suggest_addresses(&self, prefix: String, limit: u32) -> Result<Vec<Address>> {
        Ok(self.engine().suggest_addresses(&prefix, limit as usize)?)
    }

    /// People the account's own server knows. Waits for the server, up to some seconds.
    pub fn search_directory(&self, account: i64, text: String) -> Result<Vec<Address>> {
        Ok(self.engine().search_directory(account, &text)?)
    }

    pub fn take_notice(&self, account: i64) -> Option<String> {
        self.engine().take_notice(account)
    }
}

/// Gives the system's certificate verifier what it needs; called once from Kotlin before
/// the engine is opened.
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bemail_core_engine_NativeTls_init<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: jni::objects::JClass<'local>,
    context: jni::objects::JObject<'local>,
) {
    env.with_env(|env| rustls_platform_verifier::android::init_with_env(env, context))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
}

#[cfg(test)]
mod tests;
