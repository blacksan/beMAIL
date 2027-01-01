//! The engine: the [`MailService`] over the store, and one thread per account plus one
//! for the outbox.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::api::*;
use crate::auth::Credentials;
use crate::calendar::directory::Directory;
use crate::calendar::{self, Calendar};
use crate::imap::{Client, sync as imap_sync};
use crate::net::{self, Network};
use crate::store::{OpKind, Outgoing, Store, io_error, now};
use crate::{compose, discover, mime, pop3, sender, smtp};

/// Settings that apps normally leave alone.
#[derive(Clone)]
pub struct EngineOptions {
    /// Extra certificate authorities to trust, DER encoded. For tests and private servers.
    pub extra_roots: Vec<Vec<u8>>,
    /// `host:port` pairs to connect to another address instead. For tests.
    pub resolve: Vec<(String, SocketAddr)>,
    /// How long a server may be silent in the middle of something.
    pub network_timeout: Duration,
    /// The first wait before sending again; it doubles each time.
    pub retry_delay: Duration,
    /// How often to renew IDLE. Servers drop it after 29 minutes.
    pub idle_refresh: Duration,
    /// Overrides every account's check interval.
    pub check_interval: Option<Duration>,
    /// Whether to stay connected and check on a timer. See [`Engine::set_watching`].
    pub watch: bool,
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self {
            extra_roots: Vec::new(),
            resolve: Vec::new(),
            network_timeout: Duration::from_secs(60),
            retry_delay: Duration::from_secs(30),
            idle_refresh: Duration::from_secs(28 * 60),
            check_interval: None,
            watch: true,
        }
    }
}

/// Long enough to mean "until woken".
pub(crate) const IDLE_FOREVER: Duration = Duration::from_secs(365 * 24 * 3600);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Wakes a worker thread.
#[derive(Default)]
pub(crate) struct Signal {
    /// Something to do.
    pub wake: AtomicBool,
    /// The user asked for a check of everything.
    full: AtomicBool,
    mutex: Mutex<()>,
    condvar: Condvar,
    /// Checks asked for, and how far they have got.
    asked: AtomicU64,
    served: Mutex<Served>,
    done: Condvar,
    /// Set while the user watches a refresh: a silent connection is given up sooner.
    hurry: Arc<AtomicBool>,
}

/// The last request whose message lists are up to date, and the last one carried out in
/// full, bodies included.
#[derive(Default)]
struct Served {
    listed: u64,
    all: u64,
}

impl Signal {
    /// Asks for a check of everything and returns its number.
    pub(crate) fn ask(&self) -> u64 {
        let number = self.asked.fetch_add(1, Ordering::SeqCst) + 1;
        self.full.store(true, Ordering::SeqCst);
        self.notify();
        number
    }

    /// The number asked for, and whether a check of everything was.
    pub(crate) fn begin(&self) -> (u64, bool) {
        let number = self.asked.load(Ordering::SeqCst);
        (number, self.full.swap(false, Ordering::SeqCst))
    }

    /// The message lists are as they were after request `number`, or could not be read.
    fn serve_lists(&self, number: u64) {
        let mut served = lock(&self.served);
        served.listed = served.listed.max(number);
        if number >= self.asked.load(Ordering::SeqCst) {
            self.hurry.store(false, Ordering::SeqCst);
        }
        self.done.notify_all();
    }

    /// A full check that began after request `number` has ended, well or not.
    pub(crate) fn serve(&self, number: u64) {
        self.serve_lists(number);
        let mut served = lock(&self.served);
        served.all = served.all.max(number);
        self.done.notify_all();
    }

    pub(crate) fn wait_served(&self, number: u64, limit: Duration) -> bool {
        self.wait_for(number, limit, |s| s.all)
    }

    fn wait_listed(&self, number: u64, limit: Duration) -> bool {
        self.wait_for(number, limit, |s| s.listed)
    }

    fn wait_for(&self, number: u64, limit: Duration, reached: fn(&Served) -> u64) -> bool {
        let guard = lock(&self.served);
        let (guard, _) = self
            .done
            .wait_timeout_while(guard, limit, |s| reached(s) < number)
            .unwrap_or_else(|e| e.into_inner());
        reached(&guard) >= number
    }

    pub(crate) fn notify(&self) {
        self.wake.store(true, Ordering::SeqCst);
        let _guard = lock(&self.mutex);
        self.condvar.notify_all();
    }

    pub fn wait(&self, limit: Duration) {
        let guard = lock(&self.mutex);
        let _ = self
            .condvar
            .wait_timeout_while(guard, limit, |()| !self.wake.load(Ordering::SeqCst));
    }
}

struct Worker {
    signal: Arc<Signal>,
    cancel: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Worker {
    fn stop(self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.signal.notify();
        let _ = self.thread.join();
    }
}

#[derive(Default)]
struct Listeners {
    senders: Vec<async_channel::Sender<Event>>,
    /// What happened before anyone listened, for the first listener.
    missed: Vec<Event>,
    heard: bool,
}

/// How far [`Engine::add_account_reporting`] has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddStep {
    Incoming,
    Outgoing,
    Saving,
}

pub(crate) struct Inner {
    pub store: Store,
    pub network: Network,
    pub options: EngineOptions,
    pub stop: Arc<AtomicBool>,
    pub sender: Signal,
    pub calendar: Calendar,
    directory: Directory,
    secrets: Arc<dyn SecretStore>,
    install: String,
    events: Mutex<Listeners>,
    watching: AtomicBool,
    states: Mutex<HashMap<AccountId, SyncState>>,
    notices: Mutex<HashMap<AccountId, String>>,
    workers: Mutex<HashMap<AccountId, Worker>>,
}

impl Inner {
    pub fn emit(&self, event: Event) {
        let mut listeners = lock(&self.events);
        if listeners.heard {
            listeners
                .senders
                .retain(|s| s.try_send(event.clone()).is_ok());
        } else if listeners.missed.len() < 1000 {
            listeners.missed.push(event);
        }
    }

    pub fn wake(&self, account: AccountId) {
        if let Some(w) = lock(&self.workers).get(&account) {
            w.signal.notify();
        }
    }

    fn secret_key(&self, account: AccountId) -> String {
        format!("{}/{account}", self.install)
    }

    pub(crate) fn secret(&self, account: AccountId) -> Result<Option<Secret>> {
        self.secrets.get(&self.secret_key(account))
    }

    pub(crate) fn watching(&self) -> bool {
        self.watching.load(Ordering::SeqCst)
    }

    pub fn credentials(&self, account: AccountId, s: &AccountSettings) -> Result<Credentials> {
        let secret = self
            .secrets
            .get(&self.secret_key(account))?
            .ok_or(Error::Auth)?;
        Credentials::password(&s.username, &secret)
    }

    fn set_state(&self, account: AccountId, state: SyncState) {
        let changed = {
            let mut states = lock(&self.states);
            let old = states.insert(account, state.clone());
            old != Some(state)
        };
        if changed {
            self.emit(Event::AccountsChanged);
        }
    }

    fn mail_changed(&self, account: AccountId, new: Vec<MessageId>) {
        self.emit(Event::MailChanged { account, new });
    }

    fn note(&self, account: AccountId, notice: Option<String>) {
        if let Some(n) = notice {
            lock(&self.notices).insert(account, n);
            self.emit(Event::AccountsChanged);
        }
    }

    pub(crate) fn interval(&self, s: &AccountSettings) -> Duration {
        self.options.check_interval.unwrap_or_else(|| {
            Duration::from_secs(u64::from(s.check_every_minutes.clamp(1, 24 * 60)) * 60)
        })
    }

    fn imap_connect(
        &self,
        id: AccountId,
        s: &AccountSettings,
        cancel: Arc<AtomicBool>,
    ) -> Result<Client> {
        let creds = self.credentials(id, s)?;
        Client::connect(
            &self.network,
            &s.incoming,
            cancel,
            &creds,
            self.store.dir.join("tmp"),
        )
    }

    fn sync_one(&self, client: &mut Client, account: AccountId, folder: FolderId) -> Result<()> {
        let result = imap_sync::sync_folder(
            client,
            &self.store,
            folder,
            imap_sync::Progress {
                changed: &mut |new| self.mail_changed(account, new),
                at: &mut |done, total| {
                    if total > 100 {
                        self.set_state(account, SyncState::Syncing { done, total });
                    }
                },
            },
        );
        match result {
            // One folder the server will not open must not stop the others.
            Err(Error::Server(_) | Error::NotFound) => {
                log::warn!("a folder could not be checked");
                Ok(())
            }
            other => other,
        }
    }

    /// One connection's life: runs until cancelled or something fails.
    fn imap_session(
        &self,
        id: AccountId,
        s: &AccountSettings,
        signal: &Signal,
        cancel: &Arc<AtomicBool>,
        connected: &mut bool,
    ) -> Result<()> {
        let mut client = self.imap_connect(id, s, cancel.clone())?;
        client.hurry_with(signal.hurry.clone());
        let interval = self.interval(s);
        let mut next_full = Instant::now();
        let mut bodies: Vec<FolderId> = Vec::new();
        while !cancel.load(Ordering::SeqCst) {
            signal.wake.store(false, Ordering::SeqCst);
            let asked = signal.asked.load(Ordering::SeqCst);
            let full = signal.full.swap(false, Ordering::SeqCst) || Instant::now() >= next_full;
            let mut notice = None;
            let touched = imap_sync::replay(&mut client, &self.store, id, &mut notice)?;
            self.note(id, notice);
            if full {
                let list = imap_sync::list_folders(&mut client)?;
                if self.store.apply_folder_list(id, &list)? {
                    self.emit(Event::AccountsChanged);
                }
                let folders = self.store.folder_states(id)?;
                for f in &folders {
                    self.sync_one(&mut client, id, f.id)?;
                    // The inbox comes first; queued changes should not wait for the rest.
                    if signal.wake.load(Ordering::SeqCst) {
                        let mut notice = None;
                        signal.wake.store(false, Ordering::SeqCst);
                        for done in imap_sync::replay(&mut client, &self.store, id, &mut notice)? {
                            self.sync_one(&mut client, id, done)?;
                        }
                        self.note(id, notice);
                    }
                }
                bodies = folders.iter().map(|f| f.id).collect();
                next_full = Instant::now() + interval;
                // Asked for again while this ran: do that before any bodies.
                if signal.full.load(Ordering::SeqCst) {
                    signal.wake.store(true, Ordering::SeqCst);
                }
            } else {
                let inbox = self.store.role_folder(id, FolderRole::Inbox)?;
                let mut changed: Vec<FolderId> = inbox.into_iter().collect();
                changed.extend(touched.into_iter().filter(|f| Some(*f) != inbox));
                for folder in changed {
                    self.sync_one(&mut client, id, folder)?;
                    if !bodies.contains(&folder) {
                        bodies.insert(0, folder);
                    }
                }
            }
            // The lists are current: a refresh need not wait for the bodies.
            if matches!(
                lock(&self.states).get(&id),
                Some(SyncState::Offline { .. } | SyncState::Failed(_))
            ) {
                self.set_state(id, SyncState::UpToDate { at: now() });
            }
            signal.serve_lists(asked);
            while let Some(&folder) = bodies.first() {
                let Ok(state) = self.store.folder_state(folder) else {
                    bodies.remove(0);
                    continue;
                };
                let newest = if state.role == FolderRole::Inbox {
                    200
                } else {
                    30
                };
                let finished = imap_sync::fetch_bodies(
                    &mut client,
                    &self.store,
                    folder,
                    newest,
                    &signal.wake,
                    &mut |new| self.mail_changed(id, new),
                );
                match finished {
                    Ok(true) => {
                        bodies.remove(0);
                    }
                    Ok(false) => break,
                    Err(Error::Server(_) | Error::NotFound) => {
                        bodies.remove(0);
                    }
                    Err(e) => return Err(e),
                }
            }
            self.set_state(id, SyncState::UpToDate { at: now() });
            // Only a session that got this far resets the back-off.
            *connected = true;
            if bodies.is_empty() {
                signal.serve(asked);
            }
            if signal.wake.load(Ordering::SeqCst) {
                continue;
            }
            if !self.watching.load(Ordering::SeqCst) {
                break;
            }
            let until_full = next_full.saturating_duration_since(Instant::now());
            let inbox = self
                .store
                .role_folder(id, FolderRole::Inbox)?
                .map(|f| self.store.folder_state(f))
                .transpose()?;
            match inbox {
                Some(inbox) if client.has("IDLE") => {
                    let now_there = client.select(&inbox.remote)?;
                    // Something may have arrived since it was checked.
                    if i64::from(now_there.exists) != inbox.server_total
                        || (now_there.uidnext != 0 && now_there.uidnext != inbox.uidnext)
                    {
                        continue;
                    }
                    client.idle(until_full.min(self.options.idle_refresh), &signal.wake)?;
                }
                _ => signal.wait(until_full),
            }
        }
        client.logout();
        Ok(())
    }

    fn pop_check(
        &self,
        id: AccountId,
        s: &AccountSettings,
        cancel: &Arc<AtomicBool>,
    ) -> Result<()> {
        let creds = self.credentials(id, s)?;
        let inbox = self
            .store
            .role_folder(id, FolderRole::Inbox)?
            .ok_or(Error::NotFound)?;
        let first = self.store.pop_seen(id)?.is_empty();
        pop3::sync(
            &self.network,
            &s.incoming,
            cancel.clone(),
            &creds,
            pop3::Check {
                store: &self.store,
                account: id,
                inbox,
                options: s.pop3.clone().unwrap_or(Pop3Options {
                    leave_on_server: true,
                    delete_after_days: None,
                }),
                progress: &mut |done, total, fresh| {
                    if total > 20 {
                        self.set_state(id, SyncState::Syncing { done, total });
                    }
                    if !fresh.is_empty() {
                        let new = if first { Vec::new() } else { fresh.to_vec() };
                        self.mail_changed(id, new);
                    }
                },
            },
        )
    }

    fn run_account(&self, id: AccountId, signal: &Signal, cancel: &Arc<AtomicBool>) {
        let mut failures = 0u32;
        let mut offline_since = None;
        while !cancel.load(Ordering::SeqCst) {
            let Ok(settings) = self.store.account_settings(id) else {
                return;
            };
            let mut connected = false;
            let asked = signal.asked.load(Ordering::SeqCst);
            let began = Instant::now();
            let result = if settings.kind == AccountKind::Pop3 {
                signal.wake.store(false, Ordering::SeqCst);
                signal.full.store(false, Ordering::SeqCst);
                self.pop_check(id, &settings, cancel).map(|()| {
                    connected = true;
                    self.set_state(id, SyncState::UpToDate { at: now() });
                    signal.serve(asked);
                })
            } else {
                self.imap_session(id, &settings, signal, cancel, &mut connected)
            };
            if cancel.load(Ordering::SeqCst) {
                return;
            }
            if connected {
                failures = 0;
                offline_since = None;
            }
            match result {
                Ok(()) if self.watching.load(Ordering::SeqCst) => {
                    signal.wait(self.interval(&settings));
                }
                Ok(()) => signal.wait(IDLE_FOREVER),
                Err(
                    e @ (Error::Auth
                    | Error::Tls { .. }
                    | Error::Secrets(_)
                    | Error::Invalid { .. }),
                ) => {
                    self.set_state(id, SyncState::Failed(e));
                    signal.serve(signal.asked.load(Ordering::SeqCst));
                    // Trying again by itself could lock the account: wait to be asked.
                    loop {
                        signal.wake.store(false, Ordering::SeqCst);
                        if signal.full.load(Ordering::SeqCst) || cancel.load(Ordering::SeqCst) {
                            break;
                        }
                        signal.wait(Duration::from_secs(3600));
                    }
                }
                // The user is waiting and the connection turned out to be dead, as after a
                // change of network: connect afresh, once, before calling it offline.
                Err(Error::Connect { .. }) if signal.hurry.swap(false, Ordering::SeqCst) => {}
                // A working session the device cut off, as when it changes network: connect
                // again without calling the account offline. Not for one that ends at once,
                // which would go round in circles.
                Err(e)
                    if connected
                        && net::interrupted(&e)
                        && began.elapsed() > Duration::from_secs(30)
                        && self.watching.load(Ordering::SeqCst) =>
                {
                    signal.wait(Duration::from_secs(1));
                }
                Err(_) => {
                    let since = *offline_since.get_or_insert_with(now);
                    self.set_state(id, SyncState::Offline { since });
                    let answered = signal.asked.load(Ordering::SeqCst);
                    signal.serve(answered);
                    let delay = if self.watching.load(Ordering::SeqCst) {
                        Duration::from_secs((5u64 << failures.min(6)).min(300))
                    } else {
                        IDLE_FOREVER
                    };
                    failures += 1;
                    signal.wake.store(false, Ordering::SeqCst);
                    // Not if asked again in the meantime.
                    if signal.asked.load(Ordering::SeqCst) == answered {
                        signal.wait(delay);
                    }
                }
            }
        }
    }
}

pub struct Engine {
    pub(crate) inner: Arc<Inner>,
    sender: Option<JoinHandle<()>>,
    /// Reads older mail for address suggestions, once.
    indexer: Option<JoinHandle<()>>,
    calendar_thread: Option<JoinHandle<()>>,
}

/// Small enough that nothing else waits noticeably for the database.
const INDEX_BATCH: u32 = 500;

fn index_people(inner: &Inner) {
    while !inner.stop.load(Ordering::SeqCst) {
        match inner.store.index_people(INDEX_BATCH) {
            Ok(true) => thread::sleep(Duration::from_millis(20)),
            Ok(false) => break,
            Err(_) => {
                log::error!("older mail could not be read for suggestions");
                break;
            }
        }
    }
}

impl Engine {
    /// Opens the mail kept in `data_dir` and starts checking for new mail.
    pub fn open(data_dir: PathBuf, secrets: Arc<dyn SecretStore>) -> Result<Engine> {
        Self::open_with(data_dir, secrets, EngineOptions::default())
    }

    pub fn open_with(
        data_dir: PathBuf,
        secrets: Arc<dyn SecretStore>,
        options: EngineOptions,
    ) -> Result<Engine> {
        let store = Store::open(data_dir)?;
        let network = Network::new(
            &options.extra_roots,
            options.resolve.clone(),
            options.network_timeout,
        )?;
        let missed: Vec<Event> = store
            .recover_sending(sender::INTERRUPTED)?
            .into_iter()
            .map(|(account, subject)| Event::SendFailed {
                account,
                subject,
                error: Error::Server(sender::INTERRUPTED.into()),
            })
            .collect();
        store.clean_outbox_files()?;
        let install = store.install_id()?;
        let watching = AtomicBool::new(options.watch);
        let accounts: Vec<AccountId> = store.all_settings()?.into_iter().map(|a| a.0).collect();
        let calendar = Calendar::open(&store.dir, &accounts)?;
        let inner = Arc::new(Inner {
            store,
            network,
            options,
            stop: Arc::default(),
            sender: Signal::default(),
            calendar,
            directory: Directory::default(),
            secrets,
            install,
            events: Mutex::new(Listeners {
                missed,
                ..Listeners::default()
            }),
            watching,
            states: Mutex::default(),
            notices: Mutex::default(),
            workers: Mutex::default(),
        });
        let mut engine = Engine {
            inner,
            sender: None,
            indexer: None,
            calendar_thread: None,
        };
        let inner = engine.inner.clone();
        engine.indexer = Some(
            thread::Builder::new()
                .name("bemail-people".into())
                .spawn(move || index_people(&inner))
                .map_err(io_error)?,
        );
        let inner = engine.inner.clone();
        engine.sender = Some(
            thread::Builder::new()
                .name("bemail-outbox".into())
                .spawn(move || sender::run(&inner))
                .map_err(io_error)?,
        );
        let inner = engine.inner.clone();
        engine.calendar_thread = Some(
            thread::Builder::new()
                .name("bemail-calendar".into())
                .spawn(move || calendar::run(&inner))
                .map_err(io_error)?,
        );
        for (id, _) in engine.inner.store.all_settings()? {
            engine.start(id)?;
        }
        Ok(engine)
    }

    fn start(&self, id: AccountId) -> Result<()> {
        let inner = self.inner.clone();
        let signal = Arc::new(Signal::default());
        let cancel = Arc::new(AtomicBool::new(false));
        let (s, c) = (signal.clone(), cancel.clone());
        let thread = thread::Builder::new()
            .name(format!("bemail-account-{id}"))
            .spawn(move || inner.run_account(id, &s, &c))
            .map_err(io_error)?;
        lock(&self.inner.workers).insert(
            id,
            Worker {
                signal,
                cancel,
                thread,
            },
        );
        Ok(())
    }

    fn halt(&self, id: AccountId) {
        let worker = lock(&self.inner.workers).remove(&id);
        if let Some(w) = worker {
            w.stop();
        }
    }

    /// The folder a message is in, from the store alone: nothing is downloaded.
    pub fn folder_of(&self, id: MessageId) -> Result<FolderId> {
        Ok(self.inner.store.location(id)?.folder)
    }

    /// Why a draft came back from the outbox, or why it is still waiting there.
    pub fn draft_error(&self, id: DraftId) -> Result<Option<String>> {
        self.inner.store.draft_error(id)
    }

    /// The draft behind a row of [`Scope::Outbox`], for [`MailService::cancel_send`].
    pub fn outbox_draft(&self, id: MessageId) -> Option<DraftId> {
        (id < 0).then_some(-id)
    }

    /// Addresses from the user's mail for what has been typed so far.
    pub fn suggest_addresses(&self, prefix: &str, limit: usize) -> Result<Vec<Address>> {
        self.inner.store.suggest_addresses(prefix, limit)
    }

    /// People the account's own server knows (contacts there, and the organisation's
    /// directory) for what has been typed so far. Asks the server and waits, up to some
    /// seconds; empty if it has no directory, if the text is a single letter, or if a
    /// later question has overtaken this one.
    pub fn search_directory(&self, account: AccountId, text: &str) -> Result<Vec<Address>> {
        let settings = self.inner.store.account_settings(account)?;
        self.inner.directory.search(
            &self.inner.network,
            account,
            &settings,
            || self.inner.secret(account),
            text,
        )
    }

    /// Something the user should know about an account, such as a change the server
    /// refused. Cleared by reading it.
    pub fn take_notice(&self, account: AccountId) -> Option<String> {
        lock(&self.inner.notices).remove(&account)
    }

    /// Stays connected (IDLE) and checks on a timer while `true`. While `false`, for an
    /// app in the background, connections are closed once there is nothing left to do;
    /// queued changes and mail still go out, and `sync` and `check` still work.
    /// Turning it on checks everything at once.
    pub fn set_watching(&self, watching: bool) {
        if self.inner.watching.swap(watching, Ordering::SeqCst) == watching {
            return;
        }
        for w in lock(&self.inner.workers).values() {
            if watching {
                w.signal.ask();
            } else {
                w.signal.notify();
            }
        }
        if watching {
            self.inner.calendar.signal.ask();
        } else {
            self.inner.calendar.signal.notify();
        }
    }

    /// Checks every account and waits, up to `limit`, until each has finished (or failed)
    /// and nothing due is left in the outbox. `false` if time ran out.
    pub fn check(&self, limit: Duration) -> Result<bool> {
        let until = Instant::now() + limit;
        let asked: Vec<(Arc<Signal>, u64)> = lock(&self.inner.workers)
            .values()
            .map(|w| (w.signal.clone(), w.signal.ask()))
            .collect();
        let calendar = self.inner.calendar.signal.ask();
        self.inner.store.hurry_retries()?;
        self.inner.sender.notify();
        let mut finished = true;
        for (signal, number) in asked {
            let left = until.saturating_duration_since(Instant::now());
            finished &= signal.wait_served(number, left);
        }
        // Waited for, so that reminders are current; being slow is not a failed check.
        let left = until.saturating_duration_since(Instant::now());
        self.inner.calendar.signal.wait_served(calendar, left);
        while self.inner.store.outbox_busy()? {
            if Instant::now() >= until {
                return Ok(false);
            }
            thread::sleep(Duration::from_millis(100));
        }
        Ok(finished)
    }

    /// The check a user watches: asks every account to check, and waits, up to `limit`,
    /// only until its message lists are up to date (or it has failed). Message bodies and
    /// the outbox carry on afterwards. `false` if time ran out.
    pub fn refresh(&self, limit: Duration) -> Result<bool> {
        let until = Instant::now() + limit;
        let asked: Vec<(Arc<Signal>, u64)> = lock(&self.inner.workers)
            .values()
            .map(|w| {
                w.signal.hurry.store(true, Ordering::SeqCst);
                (w.signal.clone(), w.signal.ask())
            })
            .collect();
        self.inner.calendar.signal.ask();
        self.inner.store.hurry_retries()?;
        self.inner.sender.notify();
        let mut finished = true;
        for (signal, number) in asked {
            let left = until.saturating_duration_since(Instant::now());
            finished &= signal.wait_listed(number, left);
        }
        Ok(finished)
    }

    /// [`MailService::add_account`], saying what it is doing.
    pub fn add_account_reporting(
        &self,
        settings: AccountSettings,
        secret: Secret,
        step: &mut dyn FnMut(AddStep),
    ) -> Result<AccountId> {
        self.sign_in(&settings, &secret, step)?;
        step(AddStep::Saving);
        let id = self.inner.store.insert_account(&settings)?;
        if let Err(e) = self.inner.secrets.set(&self.inner.secret_key(id), &secret) {
            self.inner.store.delete_account(id)?;
            return Err(e);
        }
        self.start(id)?;
        self.inner.calendar.signal.ask();
        self.inner.emit(Event::AccountsChanged);
        Ok(id)
    }

    fn sign_in(
        &self,
        settings: &AccountSettings,
        secret: &Secret,
        step: &mut dyn FnMut(AddStep),
    ) -> Result<()> {
        Self::validate(settings)?;
        let inner = &self.inner;
        let creds = Credentials::password(&settings.username, secret)?;
        let cancel = inner.stop.clone();
        let refused = |server: &Server| {
            let host = server.host.clone();
            move |e| match e {
                Error::Auth => Error::Refused { host },
                e => e,
            }
        };
        step(AddStep::Incoming);
        net::persist(&inner.stop, || {
            if settings.kind == AccountKind::Pop3 {
                return pop3::check(&inner.network, &settings.incoming, cancel.clone(), &creds);
            }
            Client::connect(
                &inner.network,
                &settings.incoming,
                cancel.clone(),
                &creds,
                inner.store.dir.join("tmp"),
            )
            .map(|mut client| client.logout())
        })
        .map_err(refused(&settings.incoming))?;
        step(AddStep::Outgoing);
        net::persist(&inner.stop, || {
            smtp::check(&inner.network, &settings.outgoing, cancel.clone(), &creds)
        })
        .map_err(refused(&settings.outgoing))
    }

    fn changed(&self, accounts: Vec<AccountId>) {
        for account in accounts {
            self.inner.mail_changed(account, Vec::new());
            self.inner.wake(account);
        }
    }

    fn validate(settings: &AccountSettings) -> Result<()> {
        match settings.kind {
            AccountKind::Gmail => return Err(Error::Unsupported("Signing in with Google")),
            AccountKind::Outlook => return Err(Error::Unsupported("Signing in with Microsoft")),
            AccountKind::Imap | AccountKind::Pop3 => {}
        }
        compose::check_address("email", &settings.email)?;
        for (field, server) in [
            ("incoming", &settings.incoming),
            ("outgoing", &settings.outgoing),
        ] {
            let host = &server.host;
            if host.is_empty()
                || host.chars().any(|c| c.is_whitespace() || c.is_control())
                || server.port == 0
            {
                return Err(Error::Invalid {
                    field,
                    reason: "enter the server's name and port".into(),
                });
            }
        }
        Ok(())
    }

    /// Downloads the body of a message that so far only has headers.
    fn fetch_now(&self, id: MessageId) -> Result<()> {
        net::persist(&self.inner.stop, || self.fetch_once(id))
    }

    fn fetch_once(&self, id: MessageId) -> Result<()> {
        let inner = &self.inner;
        let location = inner.store.location(id)?;
        if location.raw.is_some() {
            return Ok(());
        }
        let settings = inner.store.account_settings(location.account)?;
        if settings.kind == AccountKind::Pop3 {
            return Ok(());
        }
        let (folder, uid, uidvalidity) = inner.store.server_place_of(id)?;
        let folder = inner.store.folder_state(folder)?;
        let mut client = inner.imap_connect(location.account, &settings, inner.stop.clone())?;
        let selected = client.select(&folder.remote)?;
        let uid = match uid {
            Some(uid) if uidvalidity == selected.uidvalidity => Some(uid),
            Some(_) => None,
            None => imap_sync::find_uid(&mut client, &location.message_id, location.size)?,
        };
        let found = match uid {
            Some(uid) => imap_sync::fetch_body(&mut client, &inner.store, id, uid)?,
            None => false,
        };
        client.logout();
        if !found {
            return Err(Error::NotFound);
        }
        self.inner.mail_changed(location.account, Vec::new());
        Ok(())
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.inner.stop.store(true, Ordering::SeqCst);
        self.inner.sender.notify();
        self.inner.calendar.cancel(None);
        self.inner.calendar.signal.notify();
        let workers: Vec<Worker> = lock(&self.inner.workers).drain().map(|(_, w)| w).collect();
        for w in &workers {
            w.cancel.store(true, Ordering::SeqCst);
            w.signal.notify();
        }
        for w in workers {
            w.stop();
        }
        for t in [
            self.sender.take(),
            self.indexer.take(),
            self.calendar_thread.take(),
        ]
        .into_iter()
        .flatten()
        {
            let _ = t.join();
        }
        lock(&self.inner.events).senders.clear();
    }
}

impl MailService for Engine {
    fn events(&self) -> async_channel::Receiver<Event> {
        let (sender, receiver) = async_channel::unbounded();
        let mut listeners = lock(&self.inner.events);
        listeners.heard = true;
        for event in listeners.missed.drain(..) {
            let _ = sender.try_send(event);
        }
        listeners.senders.push(sender);
        receiver
    }

    fn accounts(&self) -> Result<Vec<Account>> {
        let states = lock(&self.inner.states).clone();
        self.inner
            .store
            .all_settings()?
            .into_iter()
            .map(|(id, settings)| {
                Ok(Account {
                    id,
                    settings,
                    state: states.get(&id).cloned().unwrap_or(SyncState::New),
                    unread: self.inner.store.account_unread(id)?,
                })
            })
            .collect()
    }

    fn folders(&self) -> Result<Vec<Folder>> {
        self.inner.store.folders()
    }

    fn counts(&self) -> Result<Counts> {
        self.inner.store.counts()
    }

    fn discover(&self, email: &str) -> Result<Option<AccountSettings>> {
        discover::discover(&self.inner.network, email, self.inner.stop.clone())
    }

    fn test_account(&self, settings: &AccountSettings, secret: &Secret) -> Result<()> {
        self.sign_in(settings, secret, &mut |_| {})
    }

    fn add_account(&self, settings: AccountSettings, secret: Secret) -> Result<AccountId> {
        self.add_account_reporting(settings, secret, &mut |_| {})
    }

    fn update_account(
        &self,
        id: AccountId,
        settings: AccountSettings,
        secret: Option<Secret>,
    ) -> Result<()> {
        let old = self.inner.store.account_settings(id)?;
        if old.kind != settings.kind {
            return Err(Error::Invalid {
                field: "kind",
                reason: "remove the account and add it again to change its type".into(),
            });
        }
        let sign_in_changed = secret.is_some()
            || old.incoming != settings.incoming
            || old.outgoing != settings.outgoing
            || old.username != settings.username;
        if sign_in_changed {
            let stored;
            let test_with = match &secret {
                Some(s) => s,
                None => {
                    stored = self
                        .inner
                        .secrets
                        .get(&self.inner.secret_key(id))?
                        .ok_or(Error::Auth)?;
                    &stored
                }
            };
            self.test_account(&settings, test_with)?;
        } else {
            Self::validate(&settings)?;
        }
        let other_mailbox =
            old.incoming.host != settings.incoming.host || old.username != settings.username;
        self.halt(id);
        let result = secret
            .map_or(Ok(()), |s| {
                self.inner.secrets.set(&self.inner.secret_key(id), &s)
            })
            .and_then(|()| {
                self.inner
                    .store
                    .update_account(id, &settings, other_mailbox)
            });
        self.start(id)?;
        self.inner.directory.forget(id);
        self.inner.calendar.account_changed(id)?;
        self.inner.emit(Event::AccountsChanged);
        result
    }

    fn remove_account(&self, id: AccountId) -> Result<()> {
        self.inner.store.account_settings(id)?;
        self.halt(id);
        self.inner.store.delete_account(id)?;
        self.inner.directory.forget(id);
        self.inner.calendar.remove_account(id)?;
        self.inner.store.clean_outbox_files()?;
        lock(&self.inner.states).remove(&id);
        let secret = self.inner.secrets.delete(&self.inner.secret_key(id));
        self.inner.emit(Event::AccountsChanged);
        self.inner.emit(Event::DraftsChanged);
        self.inner.emit(Event::CalendarChanged);
        secret
    }

    fn sync(&self, account: Option<AccountId>) -> Result<()> {
        for (id, w) in lock(&self.inner.workers).iter() {
            if account.is_none_or(|a| a == *id) {
                w.signal.ask();
            }
        }
        self.inner.calendar.signal.ask();
        self.inner.store.hurry_retries()?;
        self.inner.sender.notify();
        Ok(())
    }

    fn list(&self, query: &Query) -> Result<Vec<MessageId>> {
        self.inner.store.list(query)
    }

    fn rows(&self, ids: &[MessageId]) -> Result<Vec<MessageRow>> {
        self.inner.store.rows(ids)
    }

    fn message(&self, id: MessageId) -> Result<Message> {
        if id > 0 {
            self.fetch_now(id)?;
        }
        self.inner.store.message(id)
    }

    fn conversation(&self, id: MessageId) -> Result<Vec<MessageRow>> {
        if id < 0 {
            return Ok(Vec::new());
        }
        self.inner.store.conversation(id)
    }

    fn save_attachment(&self, id: AttachmentId, to: PathBuf) -> Result<()> {
        let (message, part) = self.inner.store.attachment(id)?;
        let raw = self
            .inner
            .store
            .location(message)?
            .raw
            .ok_or(Error::NotFound)?;
        let bytes = std::fs::read(self.inner.store.mail_path(&raw)).map_err(io_error)?;
        let data = mime::attachment_bytes(&bytes, part).ok_or(Error::NotFound)?;
        // Written beside the target first, so a full disk leaves no half file.
        let mut temp = to.clone().into_os_string();
        temp.push(format!(".{}.part", crate::store::random_hex()));
        let temp = PathBuf::from(temp);
        std::fs::write(&temp, data)
            .and_then(|()| std::fs::rename(&temp, &to))
            .map_err(|e| {
                let _ = std::fs::remove_file(&temp);
                io_error(e)
            })
    }

    fn set_read(&self, ids: &[MessageId], read: bool) -> Result<()> {
        let accounts = self.inner.store.set_flag(ids, OpKind::Read, read)?;
        self.changed(accounts);
        Ok(())
    }

    fn set_starred(&self, ids: &[MessageId], starred: bool) -> Result<()> {
        let accounts = self.inner.store.set_flag(ids, OpKind::Star, starred)?;
        self.changed(accounts);
        Ok(())
    }

    fn move_to(&self, ids: &[MessageId], folder: FolderId) -> Result<()> {
        let accounts = self.inner.store.move_to(ids, folder)?;
        self.changed(accounts);
        Ok(())
    }

    fn move_to_role(&self, ids: &[MessageId], role: FolderRole) -> Result<()> {
        let accounts = self.inner.store.move_to_role(ids, role)?;
        self.inner.emit(Event::AccountsChanged);
        self.changed(accounts);
        Ok(())
    }

    fn delete_forever(&self, ids: &[MessageId]) -> Result<()> {
        for &id in ids.iter().filter(|&&i| i < 0) {
            self.delete_draft(-id)?;
        }
        let accounts = self.inner.store.delete_forever(ids)?;
        self.changed(accounts);
        Ok(())
    }

    fn drafts(&self) -> Result<Vec<Draft>> {
        self.inner.store.drafts()
    }

    fn save_draft(&self, draft: Draft) -> Result<DraftId> {
        let id = self.inner.store.save_draft(&draft)?;
        self.inner.emit(Event::DraftsChanged);
        Ok(id)
    }

    fn delete_draft(&self, id: DraftId) -> Result<()> {
        self.inner.store.delete_draft(id)?;
        self.inner.emit(Event::DraftsChanged);
        Ok(())
    }

    fn send(&self, mut draft: Draft, delay_seconds: u32) -> Result<DraftId> {
        let store = &self.inner.store;
        let settings = store.account_settings(draft.account)?;
        compose::recipients(&draft)?;
        for path in &draft.attachments {
            if !path.is_file() {
                return Err(Error::Invalid {
                    field: "attachments",
                    reason: "a file is missing".into(),
                });
            }
        }
        let id = store.save_draft(&draft)?;
        draft.id = Some(id);
        let attachments = store.keep_attachments(id, &draft.attachments)?;
        let replying = matches!(draft.kind, ComposeKind::Reply | ComposeKind::ReplyAll);
        let thread = draft
            .source
            .filter(|_| replying)
            .and_then(|s| store.thread_headers(s).ok())
            .filter(|(message_id, _)| !message_id.is_empty());
        let (in_reply_to, references) = match thread {
            Some((message_id, mut references)) => {
                references.retain(|r| *r != message_id);
                references.push(message_id.clone());
                (Some(message_id), references)
            }
            None => (None, Vec::new()),
        };
        let sender = Address {
            name: settings.display_name,
            email: settings.email,
        };
        let built = compose::build(
            &sender,
            &draft,
            &attachments,
            in_reply_to.as_deref(),
            &references,
        )?;
        store.queue_draft(
            id,
            &Outgoing {
                bytes: built.bytes,
                message_id: built.message_id,
            },
            &attachments,
            now() + i64::from(delay_seconds),
        )?;
        self.inner.emit(Event::DraftsChanged);
        self.inner.sender.notify();
        Ok(id)
    }

    fn cancel_send(&self, id: DraftId) -> Result<bool> {
        let cancelled = self.inner.store.cancel_send(id)?;
        if cancelled {
            self.inner.emit(Event::DraftsChanged);
        }
        Ok(cancelled)
    }
}
