//! Keeping the local store and an IMAP mailbox the same, without losing anything either
//! side did.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use zeroize::Zeroizing;

use super::{Answer, Client, Fetched, Part, Selected, Status, Value, string, text, uid_set};
use crate::api::{Error, FolderId, FolderRole, MessageId, Result, Timestamp};
use crate::mime;
use crate::mutf7;
use crate::store::{FolderInfo, FolderState, NewMessage, Op, OpKind, Placement, Store, io_error};

/// Larger messages are only downloaded when opened.
const BACKGROUND_LIMIT: u64 = 10 * 1024 * 1024;
const BATCH: usize = 100;

pub(crate) fn list_folders(client: &mut Client) -> Result<Vec<FolderInfo>> {
    let mut listed = Vec::new();
    client.run(vec![text("LIST \"\" \"*\"")], |values| {
        if values.len() >= 4 && values[0].is("LIST") {
            let flags: Vec<String> = values[1]
                .list()
                .map(|l| {
                    l.iter()
                        .filter_map(|v| v.atom())
                        .map(str::to_ascii_lowercase)
                        .collect()
                })
                .unwrap_or_default();
            let delimiter = values[2].string().unwrap_or_default();
            let remote = match &values[3] {
                Value::Atom(a) => a.clone(),
                Value::Text(t) => String::from_utf8_lossy(t).into_owned(),
                _ => return Ok(()),
            };
            listed.push((flags, delimiter, remote));
        }
        Ok(())
    })?;
    let special = |flags: &[String]| {
        flags.iter().find_map(|f| match f.as_str() {
            "\\sent" => Some(FolderRole::Sent),
            "\\drafts" => Some(FolderRole::Drafts),
            "\\archive" => Some(FolderRole::Archive),
            "\\junk" => Some(FolderRole::Spam),
            "\\trash" => Some(FolderRole::Trash),
            _ => None,
        })
    };
    let mut taken: HashSet<i64> = listed
        .iter()
        .filter_map(|(f, _, _)| special(f))
        .map(crate::store::role_code)
        .collect();
    let mut out = Vec::new();
    for (flags, delimiter, remote) in listed {
        let decoded = mutf7::decode(&remote);
        let is_inbox = remote.eq_ignore_ascii_case("INBOX");
        let leaf = match delimiter.chars().next() {
            Some(d) => decoded.rsplit(d).next().unwrap_or(&decoded),
            None => &decoded,
        }
        .to_lowercase();
        let by_name = match leaf.as_str() {
            "sent" | "sent items" | "sent messages" | "sent mail" => Some(FolderRole::Sent),
            "drafts" => Some(FolderRole::Drafts),
            "trash" | "deleted items" | "deleted messages" | "bin" => Some(FolderRole::Trash),
            "junk" | "spam" | "junk e-mail" | "junk email" => Some(FolderRole::Spam),
            "archive" | "archives" => Some(FolderRole::Archive),
            _ => None,
        };
        let role = if is_inbox {
            FolderRole::Inbox
        } else if let Some(role) = special(&flags) {
            role
        } else if let Some(role) = by_name
            && taken.insert(crate::store::role_code(role))
        {
            role
        } else if flags.iter().any(|f| f == "\\all")
            && taken.insert(crate::store::role_code(FolderRole::Archive))
        {
            FolderRole::Archive
        } else {
            FolderRole::Custom
        };
        let name = if is_inbox {
            "Inbox".to_owned()
        } else {
            let shown = decoded
                .strip_prefix("INBOX")
                .and_then(|r| r.strip_prefix(delimiter.as_str()))
                .filter(|_| !delimiter.is_empty())
                .unwrap_or(&decoded);
            if delimiter.is_empty() {
                shown.to_owned()
            } else {
                shown.replace(delimiter.as_str(), "/")
            }
        };
        out.push(FolderInfo {
            remote: if is_inbox { "INBOX".into() } else { remote },
            name: mime::one_line(&name),
            role,
            delimiter,
            selectable: !flags
                .iter()
                .any(|f| f == "\\noselect" || f == "\\nonexistent"),
        });
    }
    Ok(out)
}

fn create(client: &mut Client, remote: &str) -> Result<()> {
    let answer = client.execute(vec![text("CREATE"), string(remote)], |_| Ok(()))?;
    if answer.code.first().is_some_and(|c| c.is("ALREADYEXISTS")) {
        return Ok(());
    }
    client.expect_ok(answer).map(drop)
}

/// The newest message in the selected folder with this Message-ID and size.
fn find(client: &mut Client, message_id: &str, size: u64) -> Result<Option<u32>> {
    if message_id.is_empty() {
        return Ok(None);
    }
    // The search matches parts of a header: the brackets keep `a@x` from matching `aa@x`.
    let mut criteria = vec![
        text("HEADER Message-ID"),
        string(&format!("<{message_id}>")),
    ];
    if size > 0 {
        criteria.push(text(format!("LARGER {} SMALLER {}", size - 1, size + 1)));
    }
    Ok(client.search(criteria)?.into_iter().max())
}

/// The uid named in `[COPYUID validity from to]` or `[APPENDUID validity uid]`.
fn new_uid(code: &[Value]) -> Option<(u32, u32)> {
    let at = if code.first()?.is("COPYUID") {
        3
    } else if code.first()?.is("APPENDUID") {
        2
    } else {
        return None;
    };
    Some((code.get(1)?.number()?, code.get(at)?.number()?))
}

/// The answer of a command that may need the destination created first.
fn into_folder(
    client: &mut Client,
    remote: &str,
    mut command: impl FnMut() -> Vec<Part>,
) -> Result<(Answer, Option<(u32, u32)>)> {
    let mut tried = false;
    loop {
        let mut placed = None;
        let answer = client.execute(command(), |values| {
            if values.first().is_some_and(|v| v.is("OK")) {
                placed = placed.or_else(|| new_uid(&values[1..]));
            }
            Ok(())
        })?;
        if !tried
            && answer.status == Status::No
            && answer.code.first().is_some_and(|c| c.is("TRYCREATE"))
        {
            tried = true;
            create(client, remote)?;
            continue;
        }
        let placed = placed.or_else(|| new_uid(&answer.code));
        let answer = client.expect_ok(answer)?;
        return Ok((answer, placed));
    }
}

/// Marks `\Deleted` and removes exactly this message. Without UIDPLUS it can only be
/// marked: a plain EXPUNGE would also remove what others have marked.
fn expunge(client: &mut Client, uid: u32) -> Result<bool> {
    client.run(
        vec![text(format!("UID STORE {uid} +FLAGS.SILENT (\\Deleted)"))],
        |_| Ok(()),
    )?;
    if !client.has("UIDPLUS") {
        return Ok(false);
    }
    client.run(vec![text(format!("UID EXPUNGE {uid}"))], |_| Ok(()))?;
    Ok(true)
}

const NOT_EXPUNGED: &str = "This server cannot delete single messages, so deleted and moved mail stays in the old folder, marked as deleted";

struct Replay<'a> {
    client: &'a mut Client,
    store: &'a Store,
    touched: &'a mut HashSet<FolderId>,
    notice: &'a mut Option<String>,
    /// The folder selected for the last change, so that a thousand changes do not mean a
    /// thousand selects.
    selected: &'a mut Option<(FolderId, Selected)>,
}

impl Replay<'_> {
    /// Selects the folder a change applies to and finds the message. `None` means there
    /// is nothing left to change.
    fn locate(&mut self, op: &Op, folder: &FolderState) -> Result<Option<u32>> {
        let selected = match *self.selected {
            Some((id, selected)) if id == folder.id => selected,
            _ => {
                *self.selected = None;
                let selected = self.client.select(&folder.remote)?;
                *self.selected = Some((folder.id, selected));
                selected
            }
        };
        match op.uid {
            // The uid belonged to a folder that no longer exists in that form.
            Some(_) if op.uidvalidity != selected.uidvalidity => Ok(None),
            Some(uid) => Ok(Some(uid)),
            None => find(self.client, &op.message_id, op.size),
        }
    }

    fn apply(&mut self, op: &Op) -> Result<()> {
        let folder = self.store.folder_state(op.folder)?;
        match op.kind {
            OpKind::Read | OpKind::Star => {
                if let Some(uid) = self.locate(op, &folder)? {
                    let flag = if op.kind == OpKind::Read {
                        "\\Seen"
                    } else {
                        "\\Flagged"
                    };
                    let sign = if op.value { '+' } else { '-' };
                    self.client.run(
                        vec![text(format!("UID STORE {uid} {sign}FLAGS.SILENT ({flag})"))],
                        |_| Ok(()),
                    )?;
                }
                self.store.finish_op(op.id)
            }
            OpKind::Delete => {
                if let Some(uid) = self.locate(op, &folder)?
                    && !expunge(self.client, uid)?
                {
                    *self.notice = Some(NOT_EXPUNGED.into());
                }
                self.touched.insert(folder.id);
                self.store.finish_op(op.id)
            }
            OpKind::Move => self.move_message(op, &folder),
            OpKind::Append => self.append(op, &folder),
        }
    }

    fn move_message(&mut self, op: &Op, source: &FolderState) -> Result<()> {
        // This selects other folders along the way.
        *self.selected = None;
        let dest = self.store.folder_state(op.dest)?;
        self.touched.insert(dest.id);
        self.touched.insert(source.id);
        // A copy may have gone through before the connection was lost.
        let mut copied = None;
        if op.attempted {
            self.client.select(&dest.remote)?;
            *self.selected = None;
            copied = find(self.client, &op.message_id, op.size)?;
        }
        let Some(uid) = self.locate(op, source)? else {
            return self.store.finish_op(op.id);
        };
        let remote = dest.remote.clone();
        let placed = if self.client.can_move() {
            into_folder(self.client, &remote, || {
                vec![text(format!("UID MOVE {uid}")), string(&remote)]
            })?
            .1
        } else {
            let placed = if copied.is_some() {
                None
            } else {
                self.store.op_attempted(op.id)?;
                into_folder(self.client, &remote, || {
                    vec![text(format!("UID COPY {uid}")), string(&remote)]
                })?
                .1
            };
            if !expunge(self.client, uid)? {
                *self.notice = Some(NOT_EXPUNGED.into());
            }
            placed
        };
        *self.selected = None;
        match placed {
            Some((validity, uid)) => self.store.op_placed(op, validity, uid),
            None => self.store.finish_op(op.id),
        }
    }

    fn append(&mut self, op: &Op, folder: &FolderState) -> Result<()> {
        let Some(raw) = self.store.location(op.message).ok().and_then(|l| l.raw) else {
            return self.store.finish_op(op.id);
        };
        self.touched.insert(folder.id);
        *self.selected = None;
        if op.attempted {
            let answer = self.client.select(&folder.remote);
            if let Ok(selected) = answer
                && let Some(uid) = find(self.client, &op.message_id, op.size)?
            {
                return self.store.op_placed(op, selected.uidvalidity, uid);
            }
        }
        let bytes = std::fs::read(self.store.mail_path(&raw)).map_err(io_error)?;
        self.store.op_attempted(op.id)?;
        let remote = folder.remote.clone();
        let placed = into_folder(self.client, &remote, || {
            vec![
                text("APPEND"),
                string(&remote),
                text("(\\Seen)"),
                Part::Literal(Zeroizing::new(bytes.clone())),
            ]
        })?
        .1;
        match placed {
            Some((validity, uid)) => self.store.op_placed(op, validity, uid),
            None => self.store.finish_op(op.id),
        }
    }
}

/// Sends the queued changes, in order. Returns the folders whose contents changed.
pub(crate) fn replay(
    client: &mut Client,
    store: &Store,
    account: i64,
    notice: &mut Option<String>,
) -> Result<HashSet<FolderId>> {
    let mut touched = HashSet::new();
    for (id, remote) in store.pending_folders(account)? {
        match create(client, &remote) {
            Ok(()) => store.folder_created(id)?,
            Err(e @ Error::Server(_)) => *notice = Some(format!("Could not create a folder. {e}")),
            Err(e) => return Err(e),
        }
    }
    let mut selected = None;
    while let Some(op) = store.next_op(account)? {
        let mut replay = Replay {
            selected: &mut selected,
            client,
            store,
            touched: &mut touched,
            notice,
        };
        match replay.apply(&op) {
            Ok(()) => {}
            Err(Error::NotFound) => store.finish_op(op.id)?,
            Err(e @ Error::Server(_)) => {
                selected = None;
                log::warn!("the server refused a queued change");
                *notice = Some(format!("A change could not be made on the server. {e}"));
                touched.insert(op.folder);
                if op.kind == OpKind::Append {
                    store.keep_local(&op)?;
                } else {
                    store.revert_op(&op)?;
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(touched)
}

fn structure_has_attachment(v: &Value, depth: usize) -> bool {
    let Some(items) = v.list() else { return false };
    if depth > 30 || items.is_empty() {
        return false;
    }
    if items[0].list().is_some() {
        return items
            .iter()
            .take_while(|i| i.list().is_some())
            .any(|i| structure_has_attachment(i, depth + 1));
    }
    let word = |i: usize| {
        items
            .get(i)
            .and_then(Value::string)
            .unwrap_or_default()
            .to_ascii_lowercase()
    };
    let disposed = items.iter().skip(7).any(|i| {
        i.list()
            .and_then(|l| l.first())
            .and_then(Value::string)
            .is_some_and(|s| s.eq_ignore_ascii_case("attachment"))
    });
    disposed
        || (matches!(word(0).as_str(), "application" | "audio" | "video")
            && !word(1).ends_with("signature"))
}

fn flags_of(f: &Fetched) -> (bool, bool, bool) {
    (
        !f.has_flag("\\Seen"),
        f.has_flag("\\Flagged"),
        f.has_flag("\\Deleted"),
    )
}

fn bytes_of(value: &Value) -> Result<Vec<u8>> {
    match value {
        Value::Text(t) => Ok(t.clone()),
        Value::File(f) => std::fs::read(&f.0).map_err(io_error),
        _ => Ok(Vec::new()),
    }
}

fn new_message(folder: &FolderState, f: &Fetched) -> Result<Option<NewMessage>> {
    let Some(uid) = f.uid else { return Ok(None) };
    let Some(header) = &f.body else {
        return Ok(None);
    };
    let mut parsed = mime::parse(&bytes_of(header)?);
    // Headers alone have no body to show.
    parsed.text = String::new();
    parsed.html = None;
    parsed.attachments = Vec::new();
    // A date from the far future would sit on top of the list for good.
    let received: Option<Timestamp> = f.internal_date;
    parsed.date = match (parsed.date, received) {
        (Some(d), Some(r)) if d <= r + 86_400 && d > 0 => Some(d),
        (d, r) => r.or(d),
    };
    let (unread, starred, gone) = flags_of(f);
    Ok(Some(NewMessage {
        place: Placement {
            account: folder.account,
            folder: folder.id,
            uid: Some(uid),
            unread,
            starred,
            gone,
            size: f.size,
        },
        parsed,
        has_attachments: f
            .structure
            .as_ref()
            .is_some_and(|s| structure_has_attachment(s, 0)),
        raw: None,
    }))
}

pub(crate) struct Progress<'a> {
    /// Mail arrived or changed; `new` are unread arrivals.
    pub changed: &'a mut dyn FnMut(Vec<MessageId>),
    pub at: &'a mut dyn FnMut(u32, u32),
}

struct Difference {
    server: HashSet<u32>,
    flags: Vec<(u32, bool, bool, bool)>,
}

/// What QRESYNC says changed since last time.
fn quick_difference(
    client: &mut Client,
    state: &FolderState,
    local: &HashSet<u32>,
) -> Result<Difference> {
    let mut flags = Vec::new();
    let mut gone = Vec::new();
    client.fetch(
        format!(
            "UID FETCH 1:* (FLAGS) (CHANGEDSINCE {} VANISHED)",
            state.modseq
        ),
        |f| {
            if let (Some(uid), Some(_)) = (f.uid, &f.flags) {
                let (unread, starred, deleted) = flags_of(&f);
                flags.push((uid, unread, starred, deleted));
            }
            Ok(())
        },
        |a, b| gone.push((a, b)),
    )?;
    let from = state.uidnext.max(1);
    let mut server: HashSet<u32> = local
        .iter()
        .copied()
        .filter(|u| !gone.iter().any(|(a, b)| (a..=b).contains(&u)))
        .collect();
    server.extend(
        client
            .search(vec![text(format!("UID {from}:*"))])?
            .into_iter()
            .filter(|&u| u >= from),
    );
    Ok(Difference { server, flags })
}

fn full_difference(
    client: &mut Client,
    state: &FolderState,
    local: &HashSet<u32>,
    exists: u32,
) -> Result<Difference> {
    let server: HashSet<u32> = if exists == 0 {
        HashSet::new()
    } else {
        client.search(vec![text("ALL")])?.into_iter().collect()
    };
    if exists > 0 && server.is_empty() {
        return Err(Error::Server(
            "the server's list of messages is empty".into(),
        ));
    }
    let mut flags = Vec::new();
    if !local.is_empty() && exists > 0 {
        let since = if client.condstore() && state.modseq > 0 {
            format!(" (CHANGEDSINCE {})", state.modseq)
        } else {
            String::new()
        };
        client.fetch(
            format!("UID FETCH 1:* (FLAGS){since}"),
            |f| {
                if let (Some(uid), Some(_)) = (f.uid, &f.flags) {
                    let (unread, starred, deleted) = flags_of(&f);
                    flags.push((uid, unread, starred, deleted));
                }
                Ok(())
            },
            |_, _| {},
        )?;
    }
    Ok(Difference { server, flags })
}

/// Brings one folder's list up to date, newest mail first.
pub(crate) fn sync_folder(
    client: &mut Client,
    store: &Store,
    folder: FolderId,
    progress: Progress<'_>,
) -> Result<()> {
    let mut state = store.folder_state(folder)?;
    let selected = client.select(&state.remote)?;
    if state.uidvalidity != 0 && state.uidvalidity != selected.uidvalidity {
        store.reset_folder(folder)?;
        (progress.changed)(Vec::new());
        state = store.folder_state(folder)?;
    }
    if state.uidvalidity != selected.uidvalidity {
        state.uidvalidity = selected.uidvalidity;
        store.save_folder_state(&state)?;
    }
    let local = store.local_uids(folder)?;
    let unchanged = client.condstore()
        && selected.modseq > 0
        && state.synced
        && selected.modseq == state.modseq
        && selected.uidnext == state.uidnext
        && i64::from(selected.exists) == state.server_total
        && !store.drop_placeholders_needed(folder)?;
    if unchanged {
        return Ok(());
    }
    let mut difference = None;
    if client.has("QRESYNC") && state.synced && state.modseq > 0 && selected.modseq > 0 {
        let quick = quick_difference(client, &state, &local)?;
        if quick.server.len() == selected.exists as usize {
            difference = Some(quick);
        }
    }
    let difference = match difference {
        Some(d) => d,
        None => full_difference(client, &state, &local, selected.exists)?,
    };

    let expunged: Vec<u32> = local.difference(&difference.server).copied().collect();
    let mut changed = !expunged.is_empty();
    store.remove_uids(folder, &expunged)?;
    changed |= store.apply_flags(folder, &difference.flags)?;
    if changed {
        (progress.changed)(Vec::new());
    }

    let leaving = store.leaving_uids(folder)?;
    let mut new: Vec<u32> = difference
        .server
        .iter()
        .copied()
        .filter(|u| !local.contains(u) && !leaving.contains(u))
        .collect();
    new.sort_unstable_by(|a, b| b.cmp(a));
    let total = new.len() as u32;
    let mut done = 0;
    for batch in new.chunks(BATCH) {
        (progress.at)(done, total);
        let mut messages = Vec::with_capacity(batch.len());
        client.fetch(
            format!(
                "UID FETCH {} (UID FLAGS INTERNALDATE RFC822.SIZE BODYSTRUCTURE BODY.PEEK[HEADER])",
                uid_set(batch)
            ),
            |f| {
                messages.extend(new_message(&state, &f)?);
                Ok(())
            },
            |_, _| {},
        )?;
        let unread: HashMap<u32, bool> = messages
            .iter()
            .filter_map(|m| Some((m.place.uid?, m.place.unread && !m.place.gone)))
            .collect();
        let added = store.add_from_server(&messages)?;
        let notify = state.synced && state.role == FolderRole::Inbox;
        let arrivals = added
            .iter()
            .filter(|(_, uid)| {
                notify && *uid >= state.uidnext && unread.get(uid).copied().unwrap_or(false)
            })
            .map(|(id, _)| *id)
            .collect();
        done += batch.len() as u32;
        (progress.changed)(arrivals);
    }
    if store.drop_placeholders(folder)? {
        (progress.changed)(Vec::new());
    }
    state.uidnext = match selected.uidnext {
        0 => difference.server.iter().max().map_or(1, |u| u + 1),
        n => n,
    };
    state.modseq = selected.modseq;
    state.server_total = i64::from(selected.exists);
    state.synced = true;
    store.save_folder_state(&state)
}

/// Downloads one whole message and records it. The folder must be selected.
pub(crate) fn fetch_body(
    client: &mut Client,
    store: &Store,
    id: MessageId,
    uid: u32,
) -> Result<bool> {
    let mut body = None;
    client.fetch(
        format!("UID FETCH {uid} (UID BODY.PEEK[])"),
        |f| {
            if f.uid == Some(uid) && f.body.is_some() {
                body = f.body;
            }
            Ok(())
        },
        |_, _| {},
    )?;
    let name = match body {
        Some(Value::Text(bytes)) => store.save_bytes(&bytes)?,
        Some(Value::File(file)) => store.keep_file(&file.0)?,
        _ => return Ok(false),
    };
    let parsed = mime::parse(&std::fs::read(store.mail_path(&name)).map_err(io_error)?);
    store.save_body(id, &parsed, &name)
}

/// Finds a message's uid in its folder, which must be selected, when it is not known.
pub(crate) fn find_uid(client: &mut Client, message_id: &str, size: u64) -> Result<Option<u32>> {
    find(client, message_id, size)
}

/// Downloads bodies of recent mail. Stops early if there is something more urgent.
pub(crate) fn fetch_bodies(
    client: &mut Client,
    store: &Store,
    folder: FolderId,
    newest: u32,
    wake: &AtomicBool,
    changed: &mut dyn FnMut(Vec<MessageId>),
) -> Result<bool> {
    let wanted = store.without_body(folder, newest, BACKGROUND_LIMIT)?;
    if wanted.is_empty() {
        return Ok(true);
    }
    let state = store.folder_state(folder)?;
    if client.select(&state.remote)?.uidvalidity != state.uidvalidity {
        return Ok(true);
    }
    for (i, (id, uid)) in wanted.iter().enumerate() {
        if wake.load(Ordering::SeqCst) {
            changed(Vec::new());
            return Ok(false);
        }
        fetch_body(client, store, *id, *uid)?;
        if i % 20 == 19 {
            changed(Vec::new());
        }
    }
    changed(Vec::new());
    Ok(true)
}
