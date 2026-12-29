//! What the user does to messages, and taking it back.

use std::collections::HashMap;
use std::time::Duration;

use bemail_engine::{Draft, DraftId, Error, FolderId, FolderRole, MessageId, Query, Result, Scope};
use gpui_kit::{ClickEvent, Context, Window};

use super::overlay::{Confirmed, Toast, Undo};
use super::{Mail, Screen, View, compose};
use crate::mail;
use crate::selection::{Click, neighbour};
use crate::service::{self, AppService};

/// Where each message is now, so a move can be undone. The list rows do not say.
fn folders_of(service: &dyn AppService, ids: &[MessageId]) -> Result<Vec<(MessageId, FolderId)>> {
    let rows = service.rows(ids)?;
    let mut missing: HashMap<MessageId, i64> = rows.iter().map(|r| (r.id, r.account)).collect();
    let mut found = Vec::new();
    for folder in service.folders()? {
        if missing.values().all(|account| *account != folder.account) {
            continue;
        }
        let query = Query {
            scope: Scope::Folder(folder.id),
            ..Query::default()
        };
        for id in service.list(&query)? {
            if missing.remove(&id).is_some() {
                found.push((id, folder.id));
            }
        }
    }
    Ok(found)
}

fn counted(n: usize) -> String {
    if n == 1 {
        "1 message".into()
    } else {
        format!("{n} messages")
    }
}

/// The date as a quote header writes it, never "today".
fn quoted_when(date: i64) -> String {
    // A far-off "now" makes the format include the year.
    crate::format::long_time(date, i64::from(i32::MAX), &jiff::tz::TimeZone::system())
}

#[derive(Clone, Copy)]
pub enum Target {
    Role(FolderRole),
    Folder(FolderId),
}

impl Mail {
    /// What an action applies to: the selection, in list order, else the open message.
    pub fn selected_ids(&self) -> Vec<MessageId> {
        // Nothing happens to mail that is out of sight.
        if self.view == View::Drafts || self.screen != Screen::Mail {
            return Vec::new();
        }
        let mut ids = self.selection.ordered(&self.ids);
        if ids.is_empty() {
            ids = self.message.iter().map(|m| m.row.id).collect();
            ids.extend(self.missing.iter().map(|(row, _)| row.id));
        }
        // Mail waiting to be sent is not filed, starred or deleted, only cancelled.
        ids.retain(|id| self.service.outbox_draft(*id).is_none());
        ids
    }

    pub fn click_row(
        &mut self,
        id: MessageId,
        event: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        let modifiers = event.modifiers();
        let click = if modifiers.shift {
            Click::Range
        } else if modifiers.secondary(cx) {
            Click::Toggle
        } else {
            Click::One
        };
        self.selection.click(&self.ids, id, click);
        self.open_lead(window, cx);
    }

    fn open_lead(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.selection.lead {
            Some(lead) if self.selection.len() <= 1 => self.open(lead, window, cx),
            Some(_) => cx.notify(),
            None => self.close_message(cx),
        }
    }

    pub fn step(&mut self, by: isize, extend: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.screen != Screen::Mail || self.view == View::Drafts {
            return;
        }
        if let Some(ix) = self.selection.step(&self.ids, by, extend) {
            self.scroll
                .scroll_to_item(ix, gpui_kit::ScrollStrategy::Nearest);
            self.open_lead(window, cx);
        }
    }

    pub fn delete_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return;
        }
        // Deleting from Trash removes for good, so that is asked first.
        let in_trash = matches!(self.view, View::Folder(f) if self.folder_role(f) == Some(FolderRole::Trash))
            || self.message.as_ref().is_some_and(|m| {
                ids == [m.row.id] && self.folder_role(m.folder) == Some(FolderRole::Trash)
            });
        if in_trash {
            self.confirm(
                "Delete for good?",
                format!(
                    "{} will be removed here and on the server. This cannot be undone.",
                    counted(ids.len())
                ),
                "Delete",
                Confirmed::DeleteForever(ids),
                window,
                cx,
            );
        } else {
            self.move_messages(ids, Target::Role(FolderRole::Trash), window, cx);
        }
    }

    pub fn delete_forever(
        &mut self,
        ids: Vec<MessageId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.leave(&ids, window, cx);
        let task = service::disk(&self.service, cx, move |s| s.delete_forever(&ids));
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

    pub fn move_selected(&mut self, role: FolderRole, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.selected_ids();
        self.move_messages(ids, Target::Role(role), window, cx);
    }

    /// Opens the neighbour of the messages that are about to leave the list.
    fn leave(&mut self, ids: &[MessageId], window: &mut Window, cx: &mut Context<Self>) {
        let open = self.message.as_ref().map(|m| m.row.id);
        if open.is_some_and(|open| ids.contains(&open)) || self.selection.len() > 1 {
            match neighbour(&self.ids, ids) {
                Some(next) => {
                    self.selection.click(&self.ids, next, Click::One);
                    self.open(next, window, cx);
                }
                None => {
                    self.selection.clear();
                    self.close_message(cx);
                }
            }
        }
    }

    pub fn move_messages(
        &mut self,
        ids: Vec<MessageId>,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ids.is_empty() {
            return;
        }
        self.leave(&ids, window, cx);
        let done = match target {
            Target::Role(FolderRole::Archive) => "Archived".to_string(),
            Target::Role(FolderRole::Spam) => "Marked as spam".to_string(),
            Target::Role(FolderRole::Trash) => "Deleted".to_string(),
            Target::Role(_) => "Moved".to_string(),
            Target::Folder(id) => self
                .folders
                .iter()
                .find(|f| f.id == id)
                .map_or("Moved".into(), |f| format!("Moved to {}", f.name)),
        };
        let done = format!("{done}: {}", counted(ids.len()));
        let task = service::disk(&self.service, cx, move |s| {
            // Without the old places the move still happens, only without Undo.
            let before = folders_of(s, &ids).unwrap_or_default();
            match target {
                Target::Role(role) => s.move_to_role(&ids, role)?,
                Target::Folder(folder) => s.move_to(&ids, folder)?,
            }
            Ok::<_, Error>(before)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let toast = match result {
                    Ok(before) if before.is_empty() => Toast::info(done),
                    Ok(before) => Toast::info(done).with_undo(Undo::Move(before)),
                    Err(error) => Toast::error(error.to_string()),
                };
                this.show_toast(toast, cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn toggle_read(&mut self, cx: &mut Context<Self>) {
        let ids = self.selected_ids();
        // Unread if any is unread: then this marks them all read.
        let read = self
            .pages
            .rows()
            .filter(|r| ids.contains(&r.id))
            .any(|r| r.unread);
        self.set_read(ids, read, cx);
    }

    pub fn set_read(&mut self, ids: Vec<MessageId>, read: bool, cx: &mut Context<Self>) {
        self.change(cx, move |s| s.set_read(&ids, read));
    }

    pub fn toggle_star(&mut self, cx: &mut Context<Self>) {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return;
        }
        let starred = self
            .message
            .as_ref()
            .is_some_and(|m| ids.contains(&m.row.id) && m.row.starred)
            || self.pages.rows().any(|r| ids.contains(&r.id) && r.starred);
        self.change(cx, move |s| s.set_starred(&ids, !starred));
    }

    /// Stops a message that has not left yet.
    pub fn cancel_waiting(&mut self, draft: DraftId, cx: &mut Context<Self>) {
        let task = service::disk(&self.service, cx, move |s| s.cancel_send(draft));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                let toast = match result {
                    Ok(true) => Toast::info("Not sent. It is in Drafts.".into()),
                    Ok(false) => Toast::info("It is already being sent.".into()),
                    Err(error) => Toast::error(error.to_string()),
                };
                this.show_toast(toast, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Like [`Mail::change`], for calls that may wait for a connection to close.
    pub fn change_slowly(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&dyn AppService) -> Result<()> + Send + 'static,
    ) {
        let service = self.service.clone();
        cx.spawn(async move |this, cx| {
            let result = service::network(service, cx, work).await.and_then(|r| r);
            if let Err(error) = result {
                this.update(cx, |this, cx| {
                    this.show_toast(Toast::error(error.to_string()), cx)
                })
                .ok();
            }
        })
        .detach();
    }

    /// A change the next event will show.
    pub fn change(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&dyn AppService) -> Result<()> + Send + 'static,
    ) {
        let task = service::disk(&self.service, cx, work);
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

    pub fn show_toast(&mut self, toast: Toast, cx: &mut Context<Self>) {
        self.toast_generation += 1;
        let generation = self.toast_generation;
        let lasts = toast.lasts;
        self.toast = Some(toast);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(lasts).await;
            this.update(cx, |this, cx| {
                if generation == this.toast_generation {
                    this.toast = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(undo) = self.toast.as_mut().and_then(|t| t.undo.take()) else {
            return;
        };
        self.toast = None;
        cx.notify();
        match undo {
            Undo::Move(before) => {
                self.change(cx, move |s| {
                    for (id, folder) in before {
                        s.move_to(&[id], folder)?;
                    }
                    Ok(())
                });
            }
            Undo::Send { id, restore } => self.undo_send(id, *restore, window, cx),
        }
    }

    fn undo_send(
        &mut self,
        id: DraftId,
        restore: compose::Restore,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let quick = matches!(restore, compose::Restore::Quick { .. });
        let task = service::disk(&self.service, cx, move |s| {
            let cancelled = s.cancel_send(id)?;
            // The quick reply's text goes back into the bar, not into Drafts.
            if cancelled && quick {
                s.delete_draft(id)?;
            }
            Ok::<_, Error>(cancelled)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| match result {
                Ok(true) => match restore {
                    compose::Restore::Quick { message, text } => {
                        if this.message.as_ref().is_some_and(|m| m.row.id == message) {
                            this.quick_restore = Some(text);
                            cx.notify();
                        } else {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
                            this.show_toast(
                                Toast::info("Not sent. Your text is on the clipboard.".into()),
                                cx,
                            );
                        }
                    }
                    compose::Restore::Editor(draft) => {
                        let mut draft = *draft;
                        draft.id = Some(id);
                        this.open_composer(draft, cx);
                    }
                },
                Ok(false) => this.show_toast(Toast::info("It has already been sent.".into()), cx),
                Err(error) => this.show_toast(Toast::error(error.to_string()), cx),
            })
            .ok();
        })
        .detach();
    }

    /// A message was handed to the engine; offer to take it back.
    pub fn queued(&mut self, id: DraftId, restore: compose::Restore, cx: &mut Context<Self>) {
        let delay = self.settings.undo_send_seconds;
        if delay > 0 {
            let mut toast = Toast::info("Sending\u{2026}".into()).with_undo(Undo::Send {
                id,
                restore: Box::new(restore),
            });
            toast.lasts = Duration::from_secs(u64::from(delay));
            self.show_toast(toast, cx);
        }
    }

    pub fn send_quick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.waiting().is_some() {
            return;
        }
        let text = self.quick.read(cx).value().trim().to_string();
        let Some(message) = self.message.clone() else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let Some(own) = self
            .account(message.row.account)
            .map(|a| a.settings.email.clone())
        else {
            return;
        };
        let draft = mail::quick_reply(&message, &own, &text, &quoted_when(message.row.date));
        self.quick
            .update(cx, |quick, cx| quick.set_value("", window, cx));
        let delay = self.settings.undo_send_seconds;
        let task = service::disk(&self.service, cx, move |s| s.send(draft, delay));
        let id = message.row.id;
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| match result {
                Ok(draft) => this.queued(draft, compose::Restore::Quick { message: id, text }, cx),
                Err(error) => {
                    this.quick_restore = Some(text);
                    this.show_toast(Toast::error(error.to_string()), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The account new mail is written from: the filtered one, else the open message's.
    fn compose_account(&self) -> Option<i64> {
        match self.chip {
            super::Chip::Account(id) => Some(id),
            _ => None,
        }
        .or_else(|| self.message.as_ref().map(|m| m.row.account))
        .or_else(|| self.accounts.first().map(|a| a.id))
    }

    pub fn new_message(&mut self, cx: &mut Context<Self>) {
        match self.compose_account() {
            Some(account) => self.open_composer(mail::blank_draft(account), cx),
            None => self.show_toast(Toast::info("Add an account first.".into()), cx),
        }
    }

    pub fn compose_mailto(&mut self, url: &str, cx: &mut Context<Self>) {
        // At launch the accounts are still being read; the link waits for them.
        if !self.accounts_loaded {
            self.waiting_mailto = Some(url.to_string());
            return;
        }
        match self.compose_account() {
            Some(account) => {
                if let Some(draft) = mail::mailto(url, account) {
                    self.open_composer(draft, cx);
                }
            }
            None => self.show_toast(Toast::info("Add an account first.".into()), cx),
        }
    }

    pub fn reply(&mut self, all: bool, cx: &mut Context<Self>) {
        if self.waiting().is_some() || self.screen != Screen::Mail {
            return;
        }
        let Some(message) = self.message.clone() else {
            return;
        };
        let own = self
            .account(message.row.account)
            .map(|a| a.settings.email.clone())
            .unwrap_or_default();
        // What is already in the quick reply bar goes into the editor.
        let typed = self.quick.read(cx).value().to_string();
        let draft = mail::with_quote(
            mail::reply_draft(&message, &own, all, &typed),
            &mail::Quote::reply(&message, &quoted_when(message.row.date)),
        );
        self.quick_restore = Some(String::new());
        self.open_composer(draft, cx);
    }

    /// Reply, then pick files: the quick reply bar's paper clip.
    pub fn reply_with_files(&mut self, cx: &mut Context<Self>) {
        self.reply(false, cx);
        self.attach_on_open = true;
    }

    pub fn forward(&mut self, cx: &mut Context<Self>) {
        if self.waiting().is_some() || self.screen != Screen::Mail {
            return;
        }
        let Some(message) = self.message.clone() else {
            return;
        };
        let draft = mail::with_quote(
            mail::forward_draft(&message),
            &mail::Quote::forward(&message, &quoted_when(message.row.date)),
        );
        let folder = self
            .data_dir
            .join("forward")
            .join(message.row.id.to_string());
        let files: Vec<(i64, std::path::PathBuf)> = message
            .attachments
            .iter()
            .enumerate()
            .map(|(ix, a)| {
                (
                    a.id,
                    folder
                        .join(ix.to_string())
                        .join(mail::safe_file_name(&a.name)),
                )
            })
            .collect();
        if files.is_empty() {
            self.open_composer(draft, cx);
            return;
        }
        // The original's attachments go along, so they are copied first.
        let service = self.service.clone();
        cx.spawn(async move |this, cx| {
            let result = service::network(service, cx, move |s| {
                let mut paths = Vec::new();
                for (id, path) in files {
                    if let Some(folder) = path.parent() {
                        std::fs::create_dir_all(folder)
                            .map_err(|e| Error::Storage(e.to_string()))?;
                    }
                    s.save_attachment(id, path.clone())?;
                    paths.push(path);
                }
                Ok::<_, Error>(paths)
            })
            .await
            .and_then(|r| r);
            this.update(cx, |this, cx| {
                let mut draft = draft;
                match result {
                    Ok(paths) => draft.attachments = paths,
                    Err(error) => this.show_toast(
                        Toast::error(format!("The attachments are not included: {error}")),
                        cx,
                    ),
                }
                this.open_composer(draft, cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn open_draft(&mut self, draft: Draft, cx: &mut Context<Self>) {
        self.open_composer(draft, cx);
    }

    pub fn open_composer(&mut self, draft: Draft, cx: &mut Context<Self>) {
        let main = cx.entity();
        // The window is opened after this update, so the flag is read then.
        cx.defer(move |cx| compose::open(draft, main, cx));
    }
}
