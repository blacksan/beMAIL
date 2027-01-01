//! The contract between the engine and the apps.
//!
//! Every [`MailService`] method may block on disk, and those marked *network* on the
//! network: call them off the UI thread. Changes made by the user are applied to the local
//! store at once and sent to the server in the background, so the apps work offline.
//! After any change the engine sends an [`Event`]; apps re-read what they show.

use std::fmt;
use std::path::PathBuf;

pub type AccountId = i64;
pub type FolderId = i64;
pub type MessageId = i64;
pub type DraftId = i64;
pub type AttachmentId = i64;
/// Seconds since the Unix epoch, UTC.
pub type Timestamp = i64;

pub type Result<T> = std::result::Result<T, Error>;

/// Messages are safe to show to the user and never contain a password or token.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("The server did not accept this address and password")]
    Auth,
    /// The same from a mail server, with its own words, which may be empty.
    #[error("{host} did not accept this address and password")]
    Refused { host: String, reason: String },
    #[error("Could not reach {host}: {reason}")]
    Connect { host: String, reason: String },
    #[error("The secure connection to {host} failed: {reason}")]
    Tls { host: String, reason: String },
    #[error("The server answered with an error: {0}")]
    Server(String),
    #[error("{0} is not available yet")]
    Unsupported(&'static str),
    #[error("Please check {field}: {reason}")]
    Invalid { field: &'static str, reason: String },
    #[error("That item no longer exists")]
    NotFound,
    #[error("The system password store is not available: {0}")]
    Secrets(String),
    #[error("Local storage failed: {0}")]
    Storage(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AccountKind {
    Gmail,
    Outlook,
    Imap,
    Pop3,
}

impl AccountKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Gmail => "Gmail",
            Self::Outlook => "Outlook",
            Self::Imap => "IMAP",
            Self::Pop3 => "POP3",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    /// TLS from the first byte (993, 995, 465).
    Tls,
    /// Upgrade before signing in (143, 110, 587). The engine refuses to go on without TLS.
    StartTls,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub security: Security,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pop3Options {
    pub leave_on_server: bool,
    /// Only with `leave_on_server`. `None` keeps them for good.
    pub delete_after_days: Option<u32>,
}

/// Everything about an account except its secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountSettings {
    /// Shown in the sidebar, such as "Work".
    pub name: String,
    /// The sender's name on outgoing mail.
    pub display_name: String,
    pub email: String,
    pub username: String,
    pub kind: AccountKind,
    pub incoming: Server,
    pub outgoing: Server,
    /// Only for POP3 accounts.
    pub pop3: Option<Pop3Options>,
    pub check_every_minutes: u32,
    pub in_all_inboxes: bool,
}

/// A password. `Debug` hides it, and it is wiped from memory when dropped.
pub struct Secret(String);

impl Secret {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.0);
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// Where secrets live: the system keychain in the apps, memory in tests.
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<Secret>>;
    fn set(&self, key: &str, secret: &Secret) -> Result<()>;
    fn delete(&self, key: &str) -> Result<()>;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncState {
    /// Never checked yet.
    New,
    Syncing {
        done: u32,
        total: u32,
    },
    UpToDate {
        at: Timestamp,
    },
    Offline {
        since: Timestamp,
    },
    /// Needs the user, such as after a password change.
    Failed(Error),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub id: AccountId,
    pub settings: AccountSettings,
    pub state: SyncState,
    pub unread: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FolderRole {
    Inbox,
    Sent,
    Drafts,
    Archive,
    Spam,
    Trash,
    Custom,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub id: FolderId,
    pub account: AccountId,
    pub name: String,
    pub role: FolderRole,
    pub unread: u32,
    pub total: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Address {
    pub name: String,
    pub email: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Scope {
    #[default]
    AllInboxes,
    Starred,
    Outbox,
    Folder(FolderId),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub scope: Scope,
    pub account: Option<AccountId>,
    pub unread_only: bool,
    /// Matches sender, recipients, subject and body, by word start. Empty means no search.
    pub search: String,
    pub oldest_first: bool,
}

/// What one list row needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageRow {
    pub id: MessageId,
    pub account: AccountId,
    pub from: Address,
    pub subject: String,
    pub preview: String,
    pub date: Timestamp,
    pub unread: bool,
    pub starred: bool,
    pub has_attachments: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub id: AttachmentId,
    pub name: String,
    pub mime_type: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub row: MessageRow,
    pub folder: FolderId,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub reply_to: Vec<Address>,
    /// Plain text: the mail's own, or made from its HTML.
    pub text: String,
    /// The HTML as received. UNTRUSTED: apps must sanitise it before showing it.
    pub html: Option<String>,
    /// Attachments the reader lists; images used inside the HTML are not included.
    pub attachments: Vec<Attachment>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComposeKind {
    New,
    Reply,
    ReplyAll,
    Forward,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    /// `None` until first saved.
    pub id: Option<DraftId>,
    pub account: AccountId,
    pub kind: ComposeKind,
    /// The message replied to or forwarded. The engine sets the threading headers from it.
    pub source: Option<MessageId>,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub bcc: Vec<Address>,
    pub subject: String,
    pub text: String,
    /// The formatted version, if any formatting was used.
    pub html: Option<String>,
    pub attachments: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub all_inboxes_unread: u32,
    pub starred: u32,
    pub drafts: u32,
    pub outbox: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Accounts, folders or their states changed.
    AccountsChanged,
    /// Messages were added, removed or changed. `new` are unread arrivals to notify about.
    MailChanged {
        account: AccountId,
        new: Vec<MessageId>,
    },
    DraftsChanged,
    /// Calendars, events, their states or conflicts changed.
    CalendarChanged,
    Sent {
        account: AccountId,
        subject: String,
    },
    /// Sending failed for good; the message is back in drafts.
    SendFailed {
        account: AccountId,
        subject: String,
        error: Error,
    },
}

pub trait MailService: Send + Sync {
    /// A new receiver of all events from now on.
    fn events(&self) -> async_channel::Receiver<Event>;

    fn accounts(&self) -> Result<Vec<Account>>;
    fn folders(&self) -> Result<Vec<Folder>>;
    fn counts(&self) -> Result<Counts>;

    /// *Network.* Likely settings for an address, from the domain's own autoconfig or common
    /// names. `None` if nothing answered.
    fn discover(&self, email: &str) -> Result<Option<AccountSettings>>;
    /// *Network.* Signs in to both servers and changes nothing.
    fn test_account(&self, settings: &AccountSettings, secret: &Secret) -> Result<()>;
    /// *Network.* Tests, then saves the account and starts its first sync.
    fn add_account(&self, settings: AccountSettings, secret: Secret) -> Result<AccountId>;
    /// *Network* if the servers or the secret change.
    fn update_account(
        &self,
        id: AccountId,
        settings: AccountSettings,
        secret: Option<Secret>,
    ) -> Result<()>;
    /// Removes the account, its secret and its local mail. Nothing changes on the server.
    fn remove_account(&self, id: AccountId) -> Result<()>;

    /// Asks for a check now and returns at once; progress arrives as events.
    fn sync(&self, account: Option<AccountId>) -> Result<()>;

    /// Ids of all matches in order. Read rows for the visible part only.
    fn list(&self, query: &Query) -> Result<Vec<MessageId>>;
    /// In the order of `ids`. Messages that are gone are left out.
    fn rows(&self, ids: &[MessageId]) -> Result<Vec<MessageRow>>;
    /// *Network* the first time, if the body has not been downloaded.
    fn message(&self, id: MessageId) -> Result<Message>;
    /// The other messages of the same conversation, newest first.
    fn conversation(&self, id: MessageId) -> Result<Vec<MessageRow>>;
    /// *Network* the first time. Writes the attachment to `to`.
    fn save_attachment(&self, id: AttachmentId, to: PathBuf) -> Result<()>;

    fn set_read(&self, ids: &[MessageId], read: bool) -> Result<()>;
    fn set_starred(&self, ids: &[MessageId], starred: bool) -> Result<()>;
    fn move_to(&self, ids: &[MessageId], folder: FolderId) -> Result<()>;
    /// Moves to the account's archive, spam or trash folder, creating it if missing.
    fn move_to_role(&self, ids: &[MessageId], role: FolderRole) -> Result<()>;
    /// Deletes for good, on the server too.
    fn delete_forever(&self, ids: &[MessageId]) -> Result<()>;

    fn drafts(&self) -> Result<Vec<Draft>>;
    fn save_draft(&self, draft: Draft) -> Result<DraftId>;
    fn delete_draft(&self, id: DraftId) -> Result<()>;
    /// Queues the draft. It leaves after `delay_seconds`, so the app can offer Undo.
    fn send(&self, draft: Draft, delay_seconds: u32) -> Result<DraftId>;
    /// Takes a queued message back to drafts. `false` if it has already left.
    fn cancel_send(&self, id: DraftId) -> Result<bool>;
}
