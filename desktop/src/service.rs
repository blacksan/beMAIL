//! Which [`MailService`] the app talks to, and running its calls off the UI thread.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, RwLockReadGuard};
use std::time::Duration;

use bemail_engine::*;
use gpui_kit::{App, AsyncApp, Task};

use crate::demo::{self, DemoService};

/// The contract plus what the engine offers beyond it.
pub trait AppService: MailService {
    /// Why a draft came back from the outbox, or why it is still waiting there.
    fn draft_error(&self, id: DraftId) -> Result<Option<String>>;
    /// The draft behind a row of [`Scope::Outbox`].
    fn outbox_draft(&self, id: MessageId) -> Option<DraftId>;
    /// Something to tell the user about an account. Cleared by reading it.
    fn take_notice(&self, account: AccountId) -> Option<String>;
    /// People from the user's mail for what has been typed so far.
    fn suggest_addresses(&self, prefix: &str, limit: usize) -> Result<Vec<Address>>;
    /// *Network.* People the account's own server knows, for the same; empty if it has no
    /// directory.
    fn search_directory(&self, account: AccountId, text: &str) -> Result<Vec<Address>>;
    // ---- the calendar, as in `bemail_engine`'s `calendar::api` ----
    /// Every calendar of every account that has one.
    fn calendars(&self) -> Result<Vec<CalendarInfo>>;
    fn set_calendar_shown(&self, calendar: CalendarId, shown: bool) -> Result<()>;
    /// Where new events go.
    fn set_default_calendar(&self, calendar: CalendarId) -> Result<()>;
    fn calendar_state(&self, account: AccountId) -> Result<CalendarState>;
    /// The address given by hand, if any.
    fn calendar_url(&self, account: AccountId) -> Result<Option<String>>;
    fn set_calendar_url(&self, account: AccountId, url: Option<String>) -> Result<()>;
    fn set_calendar_enabled(&self, account: AccountId, enabled: bool) -> Result<()>;
    /// Waits for the servers; `false` if `limit` ran out first.
    fn refresh_calendars(&self, limit: Duration) -> Result<bool>;
    fn occurrences(&self, from: Timestamp, to: Timestamp, zone: &str) -> Result<Vec<Occurrence>>;
    fn event_detail(&self, event: EventId, occurrence: i64, zone: &str) -> Result<EventDetail>;
    /// Saves here at once and sends in the background, like [`Self::delete_event`].
    fn save_event(&self, draft: EventDraft, scope: EditScope) -> Result<EventId>;
    fn delete_event(&self, event: EventId, occurrence: i64, scope: EditScope) -> Result<()>;
    fn event_reminders(&self, from: Timestamp, to: Timestamp, zone: &str) -> Result<Vec<Reminder>>;
    fn calendar_conflicts(&self) -> Result<Vec<CalendarConflict>>;
    fn dismiss_calendar_conflict(&self, conflict: ConflictId) -> Result<()>;
    /// Something wrong with this computer's set-up that the user must know about.
    /// May wait on the system.
    fn warning(&self) -> Option<String> {
        None
    }
    /// Stops all background work. May take as long as a slow connection does.
    fn shutdown(&self) {}
}

pub type Service = Arc<dyn AppService>;

/// The real engine, which can be closed while others still hold the service.
struct Real {
    engine: RwLock<Option<Engine>>,
    secrets: Arc<dyn SecretStore>,
}

/// What can be said about a keychain that does not answer.
const NO_KEYCHAIN: &str = if cfg!(target_os = "linux") {
    "The system keychain is not available, so passwords cannot be saved or read. \
     Install and unlock a Secret Service such as GNOME Keyring or KWallet, then start beMAIL again."
} else {
    "The system keychain is not available, so passwords cannot be saved or read. \
     Unlock it, then start beMAIL again."
};

impl Real {
    fn engine(&self) -> RwLockReadGuard<'_, Option<Engine>> {
        self.engine.read().unwrap_or_else(|e| e.into_inner())
    }

    fn with<T>(&self, work: impl FnOnce(&Engine) -> Result<T>) -> Result<T> {
        match self.engine().as_ref() {
            Some(engine) => work(engine),
            None => Err(Error::Storage("beMAIL is closing".into())),
        }
    }
}

impl AppService for Real {
    fn draft_error(&self, id: DraftId) -> Result<Option<String>> {
        self.with(|e| e.draft_error(id))
    }
    fn outbox_draft(&self, id: MessageId) -> Option<DraftId> {
        self.engine().as_ref().and_then(|e| e.outbox_draft(id))
    }
    fn take_notice(&self, account: AccountId) -> Option<String> {
        self.engine().as_ref().and_then(|e| e.take_notice(account))
    }
    fn suggest_addresses(&self, prefix: &str, limit: usize) -> Result<Vec<Address>> {
        self.with(|e| e.suggest_addresses(prefix, limit))
    }
    fn search_directory(&self, account: AccountId, text: &str) -> Result<Vec<Address>> {
        self.with(|e| e.search_directory(account, text))
    }
    fn calendars(&self) -> Result<Vec<CalendarInfo>> {
        self.with(|e| e.calendars())
    }
    fn set_calendar_shown(&self, calendar: CalendarId, shown: bool) -> Result<()> {
        self.with(|e| e.set_calendar_shown(calendar, shown))
    }
    fn set_default_calendar(&self, calendar: CalendarId) -> Result<()> {
        self.with(|e| e.set_default_calendar(calendar))
    }
    fn calendar_state(&self, account: AccountId) -> Result<CalendarState> {
        self.with(|e| e.calendar_state(account))
    }
    fn calendar_url(&self, account: AccountId) -> Result<Option<String>> {
        self.with(|e| e.calendar_url(account))
    }
    fn set_calendar_url(&self, account: AccountId, url: Option<String>) -> Result<()> {
        self.with(|e| e.set_calendar_url(account, url))
    }
    fn set_calendar_enabled(&self, account: AccountId, enabled: bool) -> Result<()> {
        self.with(|e| e.set_calendar_enabled(account, enabled))
    }
    fn refresh_calendars(&self, limit: Duration) -> Result<bool> {
        self.with(|e| e.refresh_calendars(limit))
    }
    fn occurrences(&self, from: Timestamp, to: Timestamp, zone: &str) -> Result<Vec<Occurrence>> {
        self.with(|e| e.occurrences(from, to, zone))
    }
    fn event_detail(&self, event: EventId, occurrence: i64, zone: &str) -> Result<EventDetail> {
        self.with(|e| e.event_detail(event, occurrence, zone))
    }
    fn save_event(&self, draft: EventDraft, scope: EditScope) -> Result<EventId> {
        self.with(|e| e.save_event(draft, scope))
    }
    fn delete_event(&self, event: EventId, occurrence: i64, scope: EditScope) -> Result<()> {
        self.with(|e| e.delete_event(event, occurrence, scope))
    }
    fn event_reminders(&self, from: Timestamp, to: Timestamp, zone: &str) -> Result<Vec<Reminder>> {
        self.with(|e| e.reminders(from, to, zone))
    }
    fn calendar_conflicts(&self) -> Result<Vec<CalendarConflict>> {
        self.with(|e| e.calendar_conflicts())
    }
    fn dismiss_calendar_conflict(&self, conflict: ConflictId) -> Result<()> {
        self.with(|e| e.dismiss_calendar_conflict(conflict))
    }
    fn warning(&self) -> Option<String> {
        // Reading a key that is not there succeeds where the keychain works.
        self.secrets
            .get("availability-check")
            .err()
            .map(|_| NO_KEYCHAIN.to_string())
    }
    fn shutdown(&self) {
        let engine = self
            .engine
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        drop(engine);
    }
}

impl MailService for Real {
    fn events(&self) -> async_channel::Receiver<Event> {
        match self.engine().as_ref() {
            Some(engine) => engine.events(),
            None => async_channel::unbounded().1,
        }
    }
    fn accounts(&self) -> Result<Vec<Account>> {
        self.with(|e| e.accounts())
    }
    fn folders(&self) -> Result<Vec<Folder>> {
        self.with(|e| e.folders())
    }
    fn counts(&self) -> Result<Counts> {
        self.with(|e| e.counts())
    }
    fn discover(&self, email: &str) -> Result<Option<AccountSettings>> {
        self.with(|e| e.discover(email))
    }
    fn test_account(&self, settings: &AccountSettings, secret: &Secret) -> Result<()> {
        self.with(|e| e.test_account(settings, secret))
    }
    fn add_account(&self, settings: AccountSettings, secret: Secret) -> Result<AccountId> {
        self.with(|e| e.add_account(settings, secret))
    }
    fn update_account(
        &self,
        id: AccountId,
        settings: AccountSettings,
        secret: Option<Secret>,
    ) -> Result<()> {
        self.with(|e| e.update_account(id, settings, secret))
    }
    fn remove_account(&self, id: AccountId) -> Result<()> {
        self.with(|e| e.remove_account(id))
    }
    fn sync(&self, account: Option<AccountId>) -> Result<()> {
        self.with(|e| e.sync(account))
    }
    fn list(&self, query: &Query) -> Result<Vec<MessageId>> {
        self.with(|e| e.list(query))
    }
    fn rows(&self, ids: &[MessageId]) -> Result<Vec<MessageRow>> {
        self.with(|e| e.rows(ids))
    }
    fn message(&self, id: MessageId) -> Result<Message> {
        self.with(|e| e.message(id))
    }
    fn conversation(&self, id: MessageId) -> Result<Vec<MessageRow>> {
        self.with(|e| e.conversation(id))
    }
    fn save_attachment(&self, id: AttachmentId, to: PathBuf) -> Result<()> {
        self.with(|e| e.save_attachment(id, to))
    }
    fn set_read(&self, ids: &[MessageId], read: bool) -> Result<()> {
        self.with(|e| e.set_read(ids, read))
    }
    fn set_starred(&self, ids: &[MessageId], starred: bool) -> Result<()> {
        self.with(|e| e.set_starred(ids, starred))
    }
    fn move_to(&self, ids: &[MessageId], folder: FolderId) -> Result<()> {
        self.with(|e| e.move_to(ids, folder))
    }
    fn move_to_role(&self, ids: &[MessageId], role: FolderRole) -> Result<()> {
        self.with(|e| e.move_to_role(ids, role))
    }
    fn delete_forever(&self, ids: &[MessageId]) -> Result<()> {
        self.with(|e| e.delete_forever(ids))
    }
    fn drafts(&self) -> Result<Vec<Draft>> {
        self.with(|e| e.drafts())
    }
    fn save_draft(&self, draft: Draft) -> Result<DraftId> {
        self.with(|e| e.save_draft(draft))
    }
    fn delete_draft(&self, id: DraftId) -> Result<()> {
        self.with(|e| e.delete_draft(id))
    }
    fn send(&self, draft: Draft, delay_seconds: u32) -> Result<DraftId> {
        self.with(|e| e.send(draft, delay_seconds))
    }
    fn cancel_send(&self, id: DraftId) -> Result<bool> {
        self.with(|e| e.cancel_send(id))
    }
}

/// The real engine over the mail kept in `data_dir`, with the given password store.
pub fn engine_with(
    data_dir: &Path,
    secrets: Arc<dyn SecretStore>,
    options: EngineOptions,
) -> Result<Service> {
    let engine = Engine::open_with(data_dir.to_owned(), secrets.clone(), options)?;
    Ok(Arc::new(Real {
        engine: RwLock::new(Some(engine)),
        secrets,
    }))
}

/// As the app runs it: passwords go to the system keychain and nowhere else.
pub fn engine(data_dir: &Path) -> Result<Service> {
    engine_with(
        data_dir,
        Arc::new(KeychainSecrets),
        EngineOptions::default(),
    )
}

pub fn demo(options: demo::Options) -> Arc<DemoService> {
    Arc::new(DemoService::new(options))
}

/// For calls that only touch the disk: the background executor.
pub fn disk<T: Send + 'static>(
    service: &Service,
    cx: &App,
    work: impl FnOnce(&dyn AppService) -> T + Send + 'static,
) -> Task<T> {
    let service = service.clone();
    cx.background_executor()
        .spawn(async move { work(service.as_ref()) })
}

/// For calls that may wait on the network: a thread of their own, so a slow server cannot
/// hold up the background executor. `None` if the thread died.
pub async fn network<T: Send + 'static>(
    service: Service,
    _: &mut AsyncApp,
    work: impl FnOnce(&dyn AppService) -> T + Send + 'static,
) -> Result<T> {
    let (done, result) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("bemail-network".into())
        .spawn(move || {
            let _ = done.send_blocking(work(service.as_ref()));
        })
        .map_err(|e| Error::Storage(e.to_string()))?;
    result
        .recv()
        .await
        .map_err(|_| Error::Server("the request stopped unexpectedly".into()))
}
