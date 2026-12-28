//! What is drawn on top: menus, the confirmation dialog and the toast. While a menu or
//! dialog is open the web view is hidden, so nothing is covered by the mail.

use std::time::Duration;

use bemail_engine::{AccountId, DraftId, FolderId, FolderRole, MessageId};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, MouseButton, Pixels, Point, Role, SharedString, Window, anchored,
    deferred, div, px,
};

use super::ops::Target;
use super::widgets::{Kind, MEDIUM, SEMIBOLD, button, card, pill};
use super::{Mail, compose};
use crate::icons::icon;

#[derive(Clone, Debug)]
pub enum MenuAction {
    Open(MessageId),
    Reply,
    ReplyAll,
    Forward,
    Read(bool),
    Star,
    MoveMenu,
    Folder(FolderId),
    Role(FolderRole),
    Delete,
    DeleteDraft(DraftId),
}

pub struct MenuItem {
    pub label: SharedString,
    pub icon: &'static str,
    pub action: MenuAction,
}

/// What the dialog's button does.
pub enum Confirmed {
    DeleteForever(Vec<MessageId>),
    RemoveAccount(AccountId),
    DeleteDraft(DraftId),
}

pub enum Overlay {
    Menu {
        at: Point<Pixels>,
        items: Vec<MenuItem>,
        highlighted: usize,
    },
    Confirm {
        title: SharedString,
        body: SharedString,
        action_label: SharedString,
        action: Option<Confirmed>,
    },
}

pub enum Undo {
    Move(Vec<(MessageId, FolderId)>),
    Send {
        id: DraftId,
        restore: Box<compose::Restore>,
    },
}

pub struct Toast {
    pub text: SharedString,
    pub error: bool,
    pub undo: Option<Undo>,
    pub lasts: Duration,
}

impl Toast {
    pub fn info(text: String) -> Self {
        Self {
            text: text.into(),
            error: false,
            undo: None,
            lasts: Duration::from_secs(6),
        }
    }

    pub fn error(text: String) -> Self {
        Self {
            error: true,
            lasts: Duration::from_secs(12),
            ..Self::info(text)
        }
    }

    pub fn with_undo(mut self, undo: Undo) -> Self {
        self.undo = Some(undo);
        self
    }
}

impl Mail {
    pub fn open_menu(
        &mut self,
        at: Point<Pixels>,
        items: Vec<MenuItem>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if items.is_empty() {
            return;
        }
        self.overlay = Some(Overlay::Menu {
            at,
            items,
            highlighted: 0,
        });
        window.focus(&self.overlay_focus, cx);
        cx.notify();
    }

    /// The right-click menu of a message row.
    pub fn open_context_menu(
        &mut self,
        id: MessageId,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.selection.contains(id) {
            self.selection
                .click(&self.ids, id, crate::selection::Click::One);
            self.open(id, window, cx);
        }
        let many = self.selection.len() > 1;
        let unread = self
            .pages
            .rows()
            .any(|r| self.selection.contains(r.id) && r.unread);
        let item = |label: &str, icon, action| MenuItem {
            label: label.to_string().into(),
            icon,
            action,
        };
        let mut items = Vec::new();
        if !many {
            items.extend([
                item("Open", "mail", MenuAction::Open(id)),
                item("Reply", "reply", MenuAction::Reply),
                item("Reply to all", "reply", MenuAction::ReplyAll),
                item("Forward", "forward", MenuAction::Forward),
            ]);
        }
        items.extend([
            item(
                if unread {
                    "Mark as read"
                } else {
                    "Mark as unread"
                },
                "check",
                MenuAction::Read(unread),
            ),
            item("Star", "star", MenuAction::Star),
            item("Archive", "archive", MenuAction::Role(FolderRole::Archive)),
            item("Move to\u{2026}", "folder", MenuAction::MoveMenu),
            item("Spam", "spam", MenuAction::Role(FolderRole::Spam)),
            item("Delete", "trash", MenuAction::Delete),
        ]);
        self.open_menu(at, items, window, cx);
    }

    /// The folders the selected messages can go to.
    pub fn open_move_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return;
        }
        let mut accounts: Vec<AccountId> = self
            .pages
            .rows()
            .chain(self.message.iter().map(|m| &m.row))
            .filter(|r| ids.contains(&r.id))
            .map(|r| r.account)
            .collect();
        accounts.sort_unstable();
        accounts.dedup();
        let items: Vec<MenuItem> = match accounts.as_slice() {
            [account] => self
                .folders
                .iter()
                .filter(|f| f.account == *account && f.role != FolderRole::Drafts)
                .map(|f| MenuItem {
                    label: f.name.clone().into(),
                    icon: super::chrome::folder_icon(f.role),
                    action: MenuAction::Folder(f.id),
                })
                .collect(),
            // Folders belong to one account; across several only the common ones make sense.
            _ => [
                ("Archive", FolderRole::Archive),
                ("Spam", FolderRole::Spam),
                ("Trash", FolderRole::Trash),
            ]
            .map(|(label, role)| MenuItem {
                label: label.into(),
                icon: super::chrome::folder_icon(role),
                action: MenuAction::Role(role),
            })
            .into(),
        };
        self.open_menu(at, items, window, cx);
    }

    pub fn confirm(
        &mut self,
        title: &str,
        body: String,
        action_label: &str,
        action: Confirmed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.overlay = Some(Overlay::Confirm {
            title: title.to_string().into(),
            body: body.into(),
            action_label: action_label.to_string().into(),
            action: Some(action),
        });
        window.focus(&self.overlay_focus, cx);
        cx.notify();
    }

    pub fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Escape: close what is on top, else leave the search, else the screen.
    pub fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overlay.is_some() {
            self.close_overlay(window, cx);
        } else if !self.search.read(cx).value().is_empty() {
            self.search
                .update(cx, |search, cx| search.set_value("", window, cx));
            window.focus(&self.focus, cx);
            self.refresh_view(true, cx);
        } else {
            self.screen = super::Screen::Mail;
            self.folder_pane = false;
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn highlight(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(Overlay::Menu {
            items, highlighted, ..
        }) = &mut self.overlay
        {
            *highlighted = highlighted
                .checked_add_signed(by)
                .unwrap_or(items.len() - 1)
                % items.len();
            cx.notify();
        }
    }

    pub fn run_menu(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Menu { mut items, at, .. }) = self.overlay.take() else {
            return;
        };
        window.focus(&self.focus, cx);
        cx.notify();
        if ix >= items.len() {
            return;
        }
        match items.swap_remove(ix).action {
            MenuAction::Open(id) => self.open(id, window, cx),
            MenuAction::Reply => self.reply_when_open(false, cx),
            MenuAction::ReplyAll => self.reply_when_open(true, cx),
            MenuAction::Forward => self.forward(cx),
            MenuAction::Read(read) => {
                let ids = self.selected_ids();
                self.set_read(ids, read, cx);
            }
            MenuAction::Star => self.toggle_star(cx),
            MenuAction::MoveMenu => self.open_move_menu(at, window, cx),
            MenuAction::Folder(folder) => {
                let ids = self.selected_ids();
                self.move_messages(ids, Target::Folder(folder), window, cx);
            }
            MenuAction::Role(role) => self.move_selected(role, window, cx),
            MenuAction::Delete => self.delete_selected(window, cx),
            MenuAction::DeleteDraft(id) => self.confirm(
                "Delete this draft?",
                "It cannot be brought back.".into(),
                "Delete",
                Confirmed::DeleteDraft(id),
                window,
                cx,
            ),
        }
    }

    fn reply_when_open(&mut self, all: bool, cx: &mut Context<Self>) {
        // The menu was opened on the message being shown; it is loaded by now.
        self.reply(all, cx);
    }

    fn run_confirmed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Overlay::Confirm { action, .. }) = self.overlay.take() else {
            return;
        };
        window.focus(&self.focus, cx);
        cx.notify();
        match action {
            Some(Confirmed::DeleteForever(ids)) => self.delete_forever(ids, window, cx),
            Some(Confirmed::RemoveAccount(id)) => {
                self.change(cx, move |s| s.remove_account(id));
                self.close_message(cx);
                self.selection.clear();
                self.accounts_view
                    .update(cx, |view, cx| view.show_choices(window, cx));
            }
            Some(Confirmed::DeleteDraft(id)) => self.change(cx, move |s| s.delete_draft(id)),
            None => {}
        }
    }

    pub fn toast_view(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let toast = self.toast.as_ref()?;
        let row = div()
            .id("toast")
            .role(Role::Status)
            .aria_label(toast.text.clone())
            .occlude()
            .min_h(px(52.))
            .max_w(px(520.))
            .pl(px(20.))
            .pr(px(8.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(12.))
            .rounded(px(26.))
            .bg(if toast.error { t.err } else { t.ink })
            .text_color(t.bg)
            .shadow(t.lift())
            .text_size(px(14.))
            .font_weight(MEDIUM)
            .child(div().flex_1().min_w_0().child(toast.text.clone()))
            .when(toast.undo.is_some(), |d| {
                d.child(
                    button(&t, "undo", "Undo")
                        .h(px(40.))
                        .px(px(16.))
                        .flex()
                        .items_center()
                        .rounded_full()
                        .bg(t.pri)
                        .text_color(t.onpri)
                        .font_weight(SEMIBOLD)
                        .child("Undo")
                        .on_click(cx.listener(|this, _, window, cx| this.undo(window, cx))),
                )
            });
        Some(div().flex().justify_center().child(row))
    }

    pub fn overlay_layer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let t = self.theme;
        let mut layers = Vec::new();
        // In the mail screen the toast sits in the list column, clear of the web view.
        if self.screen != super::Screen::Mail
            && let Some(toast) = self.toast_view(cx)
        {
            layers.push(
                toast
                    .absolute()
                    .bottom(px(24.))
                    .left_0()
                    .right_0()
                    .into_any_element(),
            );
        }
        match &self.overlay {
            None => {}
            Some(Overlay::Menu {
                at,
                items,
                highlighted,
            }) => {
                let rows = items.iter().enumerate().map(|(ix, item)| {
                    let on = ix == *highlighted;
                    button(&t, ("menu-item", ix), item.label.clone())
                        .role(Role::MenuItem)
                        .h(px(40.))
                        .px(px(12.))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(12.))
                        .rounded(px(14.))
                        .when(on, |d| d.bg(t.tonal))
                        .hover(|s| s.bg(t.tonal))
                        .child(icon(item.icon, 20., t.mut_))
                        .child(item.label.clone())
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.run_menu(ix, window, cx)),
                        )
                });
                let menu = card(&t)
                    .id("menu")
                    .role(Role::Menu)
                    .key_context("Menu")
                    .track_focus(&self.overlay_focus)
                    .on_action(
                        cx.listener(|this, _: &super::MenuPrevious, _, cx| this.highlight(-1, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &super::MenuNext, _, cx| this.highlight(1, cx)),
                    )
                    .on_action(cx.listener(|this, _: &super::MenuChoose, window, cx| {
                        if let Some(Overlay::Menu { highlighted, .. }) = &this.overlay {
                            let ix = *highlighted;
                            this.run_menu(ix, window, cx);
                        }
                    }))
                    .on_mouse_down_out(
                        cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                    )
                    .occlude()
                    .w(px(232.))
                    .max_h(window.viewport_size().height - px(32.))
                    .overflow_y_scroll()
                    .p(px(6.))
                    .flex()
                    .flex_col()
                    .rounded(px(20.))
                    .shadow(t.lift())
                    .text_color(t.ink)
                    .text_size(px(14.))
                    .font_weight(MEDIUM)
                    .font_family(crate::FONT)
                    .children(rows);
                layers.push(
                    deferred(
                        anchored()
                            .position(*at)
                            .snap_to_window_with_margin(px(12.))
                            .child(menu),
                    )
                    .with_priority(2)
                    .into_any_element(),
                );
            }
            Some(Overlay::Confirm {
                title,
                body,
                action_label,
                ..
            }) => {
                let dialog = card(&t)
                    .id("dialog")
                    .role(Role::AlertDialog)
                    .aria_label(title.clone())
                    .key_context("Menu")
                    .track_focus(&self.overlay_focus)
                    .tab_group()
                    .w(px(420.))
                    .p(px(24.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .shadow(t.lift())
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(SEMIBOLD)
                            .child(title.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(15.))
                            .text_color(t.mut_)
                            .child(body.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(10.))
                            .child(
                                pill(&t, "dialog-cancel", "Cancel", None, Kind::Tonal).on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.close_overlay(window, cx)
                                    }),
                                ),
                            )
                            .child(
                                pill(&t, "dialog-ok", action_label.clone(), None, Kind::Danger)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.run_confirmed(window, cx)
                                    })),
                            ),
                    );
                layers.push(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui_kit::black().opacity(0.45))
                        .child(dialog)
                        .into_any_element(),
                );
            }
        }
        layers
    }
}
