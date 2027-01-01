//! An in-memory [`MailService`] with made-up mail and a calendar, for `--demo` and the tests. Nothing here
//! connects anywhere, and nothing is kept after the app closes.

mod calendar;
mod data;
mod people;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use bemail_engine::*;

pub use data::{HOSTILE_SUBJECT, colour};

#[derive(Clone, Default)]
pub struct Options {
    /// Older generated messages, to exercise the long list.
    pub bulk: usize,
    /// Where the hostile sample's trackers point.
    pub beacon: String,
    pub empty: bool,
    pub offline: bool,
    /// Starts with a calendar change the server did not take.
    pub conflict: bool,
    /// Pretend the network takes this long.
    pub latency: Duration,
}

#[derive(Clone)]
struct Stored {
    message: Message,
    /// Messages of one conversation share this.
    thread: i64,
}

struct Queued {
    draft: Draft,
    message: MessageId,
}

#[derive(Default)]
struct State {
    accounts: Vec<Account>,
    folders: Vec<Folder>,
    messages: BTreeMap<MessageId, Stored>,
    files: HashMap<AttachmentId, Vec<u8>>,
    drafts: BTreeMap<DraftId, Draft>,
    queued: BTreeMap<DraftId, Queued>,
    /// Why drafts came back from the outbox.
    failures: BTreeMap<DraftId, String>,
    /// Messages whose text is "not downloaded yet".
    #[cfg(test)]
    unavailable: std::collections::HashSet<MessageId>,
    /// What the directories were asked.
    #[cfg(test)]
    asked: Vec<(AccountId, String)>,
    listeners: Vec<async_channel::Sender<Event>>,
    calendar: calendar::Calendars,
    next_id: i64,
    checked: bool,
}

impl State {
    fn id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }

    fn emit(&mut self, event: Event) {
        self.listeners
            .retain(|listener| listener.try_send(event.clone()).is_ok());
    }

    fn account(&self, id: AccountId) -> Result<&Account> {
        self.accounts
            .iter()
            .find(|a| a.id == id)
            .ok_or(Error::NotFound)
    }

    fn folder(&self, id: FolderId) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }

    fn role_of(&self, folder: FolderId) -> Option<FolderRole> {
        self.folder(folder).map(|f| f.role)
    }

    fn folder_for(&mut self, account: AccountId, role: FolderRole) -> FolderId {
        if let Some(folder) = self
            .folders
            .iter()
            .find(|f| f.account == account && f.role == role)
        {
            return folder.id;
        }
        let id = self.id();
        let name = match role {
            FolderRole::Inbox => "Inbox",
            FolderRole::Sent => "Sent",
            FolderRole::Drafts => "Drafts",
            FolderRole::Archive => "All mail",
            FolderRole::Spam => "Spam",
            FolderRole::Trash => "Trash",
            FolderRole::Custom => "Folder",
        };
        self.folders.push(Folder {
            id,
            account,
            name: name.into(),
            role,
            unread: 0,
            total: 0,
        });
        id
    }

    fn matches(&self, stored: &Stored, query: &Query) -> bool {
        let message = &stored.message;
        let row = &message.row;
        let outbox = self.queued.values().any(|q| q.message == row.id);
        let in_scope = match query.scope {
            Scope::AllInboxes => {
                !outbox
                    && self.role_of(message.folder) == Some(FolderRole::Inbox)
                    && self
                        .account(row.account)
                        .is_ok_and(|a| a.settings.in_all_inboxes)
            }
            Scope::Starred => row.starred && !outbox,
            Scope::Outbox => outbox,
            Scope::Folder(folder) => message.folder == folder && !outbox,
        };
        if !in_scope
            || query.account.is_some_and(|a| a != row.account)
            || (query.unread_only && !row.unread)
        {
            return false;
        }
        let search = query.search.trim().to_lowercase();
        if search.is_empty() {
            return true;
        }
        let mut haystack = format!(
            "{} {} {} {}",
            row.from.name, row.from.email, row.subject, message.text
        );
        for address in message.to.iter().chain(&message.cc) {
            haystack.push(' ');
            haystack.push_str(&address.name);
            haystack.push(' ');
            haystack.push_str(&address.email);
        }
        let haystack = haystack.to_lowercase();
        let words: Vec<&str> = haystack
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        search
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .all(|term| words.iter().any(|word| word.starts_with(term)))
    }
}

#[derive(Clone)]
pub struct DemoService {
    state: Arc<Mutex<State>>,
    options: Options,
}

impl crate::service::AppService for DemoService {
    fn calendars(&self) -> Result<Vec<CalendarInfo>> {
        Ok(self.cal_list())
    }
    fn set_calendar_shown(&self, calendar: CalendarId, shown: bool) -> Result<()> {
        self.cal_set_shown(calendar, shown)
    }
    fn set_default_calendar(&self, calendar: CalendarId) -> Result<()> {
        self.cal_set_default(calendar)
    }
    fn calendar_state(&self, account: AccountId) -> Result<CalendarState> {
        self.cal_state(account)
    }
    fn calendar_url(&self, account: AccountId) -> Result<Option<String>> {
        Ok(self.cal_url(account))
    }
    fn set_calendar_url(&self, account: AccountId, url: Option<String>) -> Result<()> {
        self.cal_set_url(account, url)
    }
    fn set_calendar_enabled(&self, account: AccountId, enabled: bool) -> Result<()> {
        self.cal_set_enabled(account, enabled)
    }
    fn refresh_calendars(&self, _: Duration) -> Result<bool> {
        Ok(self.cal_refresh())
    }
    fn occurrences(&self, from: Timestamp, to: Timestamp, zone: &str) -> Result<Vec<Occurrence>> {
        Ok(self.cal_occurrences(from, to, zone))
    }
    fn event_detail(&self, event: EventId, occurrence: i64, zone: &str) -> Result<EventDetail> {
        self.cal_detail(event, occurrence, zone)
    }
    fn save_event(&self, draft: EventDraft, scope: EditScope) -> Result<EventId> {
        self.cal_save(draft, scope)
    }
    fn delete_event(&self, event: EventId, occurrence: i64, scope: EditScope) -> Result<()> {
        self.cal_delete(event, occurrence, scope)
    }
    fn event_reminders(&self, from: Timestamp, to: Timestamp, zone: &str) -> Result<Vec<Reminder>> {
        Ok(self.cal_reminders(from, to, zone))
    }
    fn calendar_conflicts(&self) -> Result<Vec<CalendarConflict>> {
        Ok(self.cal_conflicts())
    }
    fn dismiss_calendar_conflict(&self, conflict: ConflictId) -> Result<()> {
        self.cal_dismiss(conflict);
        Ok(())
    }
    fn draft_error(&self, id: DraftId) -> Result<Option<String>> {
        Ok(self.state().failures.get(&id).cloned())
    }

    fn outbox_draft(&self, id: MessageId) -> Option<DraftId> {
        let state = self.state();
        state
            .queued
            .iter()
            .find(|(_, queued)| queued.message == id)
            .map(|(draft, _)| *draft)
    }

    fn take_notice(&self, _: AccountId) -> Option<String> {
        None
    }

    fn suggest_addresses(&self, prefix: &str, limit: usize) -> Result<Vec<Address>> {
        Ok(self.people_in_mail(prefix, limit))
    }

    fn search_directory(&self, account: AccountId, text: &str) -> Result<Vec<Address>> {
        self.people_on_server(account, text)
    }
}

impl DemoService {
    pub fn new(options: Options) -> Self {
        let mut state = State::default();
        if !options.empty {
            data::fill(&mut state, &options);
        }
        Self {
            state: Arc::new(Mutex::new(state)),
            options,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn network(&self) {
        std::thread::sleep(self.options.latency);
    }

    #[cfg(test)]
    pub fn set_available(&self, id: MessageId, available: bool) {
        let mut state = self.state();
        if available {
            state.unavailable.remove(&id);
        } else {
            state.unavailable.insert(id);
        }
    }

    /// Delivers a new message, as a check of the server might.
    pub fn deliver(&self) {
        let mut state = self.state();
        let Some(account) = state.accounts.first().map(|a| a.id) else {
            return;
        };
        let id = data::arrival(&mut state, account);
        state.emit(Event::MailChanged {
            account,
            new: vec![id],
        });
        state.emit(Event::AccountsChanged);
    }

    fn finish_send(&self, id: DraftId) {
        let mut state = self.state();
        let Some(queued) = state.queued.remove(&id) else {
            return;
        };
        let (account, subject) = (queued.draft.account, queued.draft.subject.clone());
        let bounced = queued
            .draft
            .to
            .iter()
            .any(|a| a.email.starts_with("bounce@"));
        if bounced {
            state.messages.remove(&queued.message);
            state.drafts.insert(id, queued.draft);
            let error = Error::Server("the recipient was refused".into());
            state.failures.insert(id, error.to_string());
            state.emit(Event::SendFailed {
                account,
                subject,
                error,
            });
        } else {
            let sent = state.folder_for(account, FolderRole::Sent);
            if let Some(stored) = state.messages.get_mut(&queued.message) {
                stored.message.folder = sent;
            }
            state.emit(Event::Sent { account, subject });
        }
        state.emit(Event::DraftsChanged);
        state.emit(Event::MailChanged {
            account,
            new: Vec::new(),
        });
    }

    fn check_settings(settings: &AccountSettings, secret: Option<&Secret>) -> Result<()> {
        match settings.kind {
            AccountKind::Gmail => return Err(Error::Unsupported("Gmail sign-in")),
            AccountKind::Outlook => return Err(Error::Unsupported("Outlook sign-in")),
            AccountKind::Imap | AccountKind::Pop3 => {}
        }
        if !crate::mail::valid_email(&settings.email) {
            return Err(Error::Invalid {
                field: "the email address",
                reason: "it needs a name and a domain".into(),
            });
        }
        for server in [&settings.incoming, &settings.outgoing] {
            if server.host.trim().is_empty() {
                return Err(Error::Invalid {
                    field: "the server name",
                    reason: "it is empty".into(),
                });
            }
            if server.host.contains("unreachable") {
                return Err(Error::Connect {
                    host: server.host.clone(),
                    reason: "no answer".into(),
                });
            }
        }
        match secret.map(Secret::expose) {
            Some("") => Err(Error::Invalid {
                field: "the password",
                reason: "it is empty".into(),
            }),
            Some("wrong") => Err(Error::Refused {
                host: settings.incoming.host.clone(),
                reason: "authentication failed".into(),
            }),
            _ => Ok(()),
        }
    }
}

impl MailService for DemoService {
    fn events(&self) -> async_channel::Receiver<Event> {
        let (sender, receiver) = async_channel::unbounded();
        self.state().listeners.push(sender);
        receiver
    }

    fn accounts(&self) -> Result<Vec<Account>> {
        let state = self.state();
        let mut accounts = state.accounts.clone();
        for account in &mut accounts {
            account.unread = state
                .messages
                .values()
                .filter(|m| {
                    m.message.row.account == account.id
                        && m.message.row.unread
                        && state.role_of(m.message.folder) == Some(FolderRole::Inbox)
                })
                .count() as u32;
        }
        Ok(accounts)
    }

    fn folders(&self) -> Result<Vec<Folder>> {
        let state = self.state();
        let mut counts: HashMap<FolderId, (u32, u32)> = HashMap::new();
        for stored in state.messages.values() {
            let entry = counts.entry(stored.message.folder).or_default();
            entry.0 += u32::from(stored.message.row.unread);
            entry.1 += 1;
        }
        Ok(state
            .folders
            .iter()
            .map(|folder| {
                let (unread, total) = counts.get(&folder.id).copied().unwrap_or_default();
                Folder {
                    unread,
                    total,
                    ..folder.clone()
                }
            })
            .collect())
    }

    fn counts(&self) -> Result<Counts> {
        let state = self.state();
        let count = |scope, unread_only| {
            let query = Query {
                scope,
                unread_only,
                ..Query::default()
            };
            state
                .messages
                .values()
                .filter(|m| state.matches(m, &query))
                .count() as u32
        };
        Ok(Counts {
            all_inboxes_unread: count(Scope::AllInboxes, true),
            starred: count(Scope::Starred, false),
            drafts: state.drafts.len() as u32,
            outbox: state.queued.len() as u32,
        })
    }

    fn discover(&self, email: &str) -> Result<Option<AccountSettings>> {
        self.network();
        let Some((_, domain)) = email.rsplit_once('@') else {
            return Ok(None);
        };
        let domain = domain.to_ascii_lowercase();
        if !domain.contains("example") {
            return Ok(None);
        }
        let server = |host: &str, port| Server {
            host: format!("{host}.{domain}"),
            port,
            security: Security::Tls,
        };
        Ok(Some(AccountSettings {
            name: domain.clone(),
            display_name: String::new(),
            email: email.into(),
            username: email.into(),
            kind: AccountKind::Imap,
            incoming: server("imap", 993),
            outgoing: server("smtp", 465),
            pop3: None,
            check_every_minutes: 10,
            in_all_inboxes: true,
        }))
    }

    fn test_account(&self, settings: &AccountSettings, secret: &Secret) -> Result<()> {
        self.network();
        Self::check_settings(settings, Some(secret))
    }

    fn add_account(&self, settings: AccountSettings, secret: Secret) -> Result<AccountId> {
        self.test_account(&settings, &secret)?;
        let mut state = self.state();
        let id = state.id();
        state.accounts.push(Account {
            id,
            settings,
            state: SyncState::UpToDate {
                at: crate::format::now(),
            },
            unread: 0,
        });
        for role in [
            FolderRole::Inbox,
            FolderRole::Sent,
            FolderRole::Archive,
            FolderRole::Spam,
            FolderRole::Trash,
        ] {
            state.folder_for(id, role);
        }
        let welcome = data::welcome(&mut state, id);
        state.emit(Event::AccountsChanged);
        state.emit(Event::MailChanged {
            account: id,
            new: vec![welcome],
        });
        Ok(id)
    }

    fn update_account(
        &self,
        id: AccountId,
        settings: AccountSettings,
        secret: Option<Secret>,
    ) -> Result<()> {
        let old = self.state().account(id)?.settings.clone();
        if old.incoming != settings.incoming
            || old.outgoing != settings.outgoing
            || old.username != settings.username
            || secret.is_some()
        {
            self.network();
            Self::check_settings(&settings, secret.as_ref())?;
        }
        let mut state = self.state();
        let account = state
            .accounts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or(Error::NotFound)?;
        account.settings = settings;
        state.emit(Event::AccountsChanged);
        Ok(())
    }

    fn remove_account(&self, id: AccountId) -> Result<()> {
        let mut state = self.state();
        state.account(id)?;
        state.accounts.retain(|a| a.id != id);
        state.folders.retain(|f| f.account != id);
        state.messages.retain(|_, m| m.message.row.account != id);
        state.drafts.retain(|_, d| d.account != id);
        state.queued.retain(|_, q| q.draft.account != id);
        state.calendar.remove_account(id);
        state.emit(Event::AccountsChanged);
        state.emit(Event::CalendarChanged);
        state.emit(Event::MailChanged {
            account: id,
            new: Vec::new(),
        });
        state.emit(Event::DraftsChanged);
        Ok(())
    }

    fn sync(&self, account: Option<AccountId>) -> Result<()> {
        let this = self.clone();
        std::thread::spawn(move || {
            let set = |to: SyncState| {
                let mut state = this.state();
                for a in &mut state.accounts {
                    if account.is_none_or(|id| id == a.id) {
                        a.state = to.clone();
                    }
                }
                state.emit(Event::AccountsChanged);
            };
            if this.options.offline {
                set(SyncState::Offline {
                    since: crate::format::now(),
                });
                return;
            }
            set(SyncState::Syncing { done: 0, total: 1 });
            std::thread::sleep(Duration::from_millis(600));
            set(SyncState::UpToDate {
                at: crate::format::now(),
            });
            let first = !std::mem::replace(&mut this.state().checked, true);
            if first {
                this.deliver();
            }
        });
        Ok(())
    }

    fn list(&self, query: &Query) -> Result<Vec<MessageId>> {
        let state = self.state();
        let mut found: Vec<(Timestamp, MessageId)> = state
            .messages
            .values()
            .filter(|m| state.matches(m, query))
            .map(|m| (m.message.row.date, m.message.row.id))
            .collect();
        found.sort_unstable();
        if !query.oldest_first {
            found.reverse();
        }
        Ok(found.into_iter().map(|(_, id)| id).collect())
    }

    fn rows(&self, ids: &[MessageId]) -> Result<Vec<MessageRow>> {
        let state = self.state();
        Ok(ids
            .iter()
            .filter_map(|id| state.messages.get(id))
            .map(|m| m.message.row.clone())
            .collect())
    }

    fn message(&self, id: MessageId) -> Result<Message> {
        #[cfg(test)]
        if self.state().unavailable.contains(&id) {
            return Err(Error::Connect {
                host: "imap.example.com".into(),
                reason: "no answer".into(),
            });
        }
        self.state()
            .messages
            .get(&id)
            .map(|m| m.message.clone())
            .ok_or(Error::NotFound)
    }

    fn conversation(&self, id: MessageId) -> Result<Vec<MessageRow>> {
        let state = self.state();
        let thread = state.messages.get(&id).ok_or(Error::NotFound)?.thread;
        let mut rows: Vec<MessageRow> = state
            .messages
            .values()
            .filter(|m| m.thread == thread && m.message.row.id != id)
            .map(|m| m.message.row.clone())
            .collect();
        rows.sort_by_key(|r| std::cmp::Reverse((r.date, r.id)));
        Ok(rows)
    }

    fn save_attachment(&self, id: AttachmentId, to: PathBuf) -> Result<()> {
        let bytes = self
            .state()
            .files
            .get(&id)
            .cloned()
            .ok_or(Error::NotFound)?;
        std::fs::write(&to, bytes).map_err(|e| Error::Storage(e.to_string()))
    }

    fn set_read(&self, ids: &[MessageId], read: bool) -> Result<()> {
        self.change(ids, |m| m.row.unread = !read)
    }

    fn set_starred(&self, ids: &[MessageId], starred: bool) -> Result<()> {
        self.change(ids, |m| m.row.starred = starred)
    }

    fn move_to(&self, ids: &[MessageId], folder: FolderId) -> Result<()> {
        let account = {
            let state = self.state();
            let account = state.folder(folder).ok_or(Error::NotFound)?.account;
            let foreign = ids.iter().any(|id| {
                state
                    .messages
                    .get(id)
                    .is_some_and(|m| m.message.row.account != account)
            });
            if foreign {
                return Err(Error::Unsupported("Moving mail between accounts"));
            }
            account
        };
        let _ = account;
        self.change(ids, |m| m.folder = folder)
    }

    fn move_to_role(&self, ids: &[MessageId], role: FolderRole) -> Result<()> {
        let targets: Vec<(MessageId, FolderId)> = {
            let mut state = self.state();
            let accounts: Vec<(MessageId, AccountId)> = ids
                .iter()
                .filter_map(|id| Some((*id, state.messages.get(id)?.message.row.account)))
                .collect();
            accounts
                .into_iter()
                .map(|(id, account)| (id, state.folder_for(account, role)))
                .collect()
        };
        for (id, folder) in targets {
            self.change(&[id], |m| m.folder = folder)?;
        }
        Ok(())
    }

    fn delete_forever(&self, ids: &[MessageId]) -> Result<()> {
        let mut state = self.state();
        let mut accounts = Vec::new();
        for id in ids {
            if let Some(gone) = state.messages.remove(id) {
                accounts.push(gone.message.row.account);
            }
        }
        accounts.dedup();
        for account in accounts {
            state.emit(Event::MailChanged {
                account,
                new: Vec::new(),
            });
        }
        state.emit(Event::AccountsChanged);
        Ok(())
    }

    fn drafts(&self) -> Result<Vec<Draft>> {
        Ok(self.state().drafts.values().rev().cloned().collect())
    }

    fn save_draft(&self, mut draft: Draft) -> Result<DraftId> {
        let mut state = self.state();
        state.account(draft.account)?;
        let id = match draft.id {
            Some(id) => id,
            None => state.id(),
        };
        draft.id = Some(id);
        state.failures.remove(&id);
        state.drafts.insert(id, draft);
        state.emit(Event::DraftsChanged);
        Ok(id)
    }

    fn delete_draft(&self, id: DraftId) -> Result<()> {
        let mut state = self.state();
        state.drafts.remove(&id).ok_or(Error::NotFound)?;
        state.emit(Event::DraftsChanged);
        Ok(())
    }

    fn send(&self, mut draft: Draft, delay_seconds: u32) -> Result<DraftId> {
        if draft.to.is_empty() && draft.cc.is_empty() && draft.bcc.is_empty() {
            return Err(Error::Invalid {
                field: "the recipients",
                reason: "there is no one to send to".into(),
            });
        }
        let id = {
            let mut state = self.state();
            let settings = state.account(draft.account)?.settings.clone();
            let id = match draft.id {
                Some(id) => id,
                None => state.id(),
            };
            draft.id = Some(id);
            state.drafts.remove(&id);
            state.failures.remove(&id);
            let message = data::outgoing(&mut state, &settings, &draft);
            let account = draft.account;
            state.queued.insert(id, Queued { draft, message });
            state.emit(Event::DraftsChanged);
            state.emit(Event::MailChanged {
                account,
                new: Vec::new(),
            });
            id
        };
        let this = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(u64::from(delay_seconds)));
            this.finish_send(id);
        });
        Ok(id)
    }

    fn cancel_send(&self, id: DraftId) -> Result<bool> {
        let mut state = self.state();
        let Some(queued) = state.queued.remove(&id) else {
            return Ok(false);
        };
        state.messages.remove(&queued.message);
        let account = queued.draft.account;
        state.drafts.insert(id, queued.draft);
        state.emit(Event::DraftsChanged);
        state.emit(Event::MailChanged {
            account,
            new: Vec::new(),
        });
        Ok(true)
    }
}

impl DemoService {
    fn change(&self, ids: &[MessageId], change: impl Fn(&mut Message)) -> Result<()> {
        let mut state = self.state();
        let mut accounts = Vec::new();
        for id in ids {
            if let Some(stored) = state.messages.get_mut(id) {
                change(&mut stored.message);
                accounts.push(stored.message.row.account);
            }
        }
        accounts.sort_unstable();
        accounts.dedup();
        for account in accounts {
            state.emit(Event::MailChanged {
                account,
                new: Vec::new(),
            });
        }
        Ok(())
    }
}
