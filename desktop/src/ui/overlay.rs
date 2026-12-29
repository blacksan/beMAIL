//! What is drawn on top: menus, the confirmation dialog and the toast. While a menu or
//! dialog is open the web view is hidden, so nothing is covered by the mail.

use std::time::Duration;

use bemail_engine::{AccountId, DraftId, EventId, FolderId, FolderRole, MessageId};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, Context, Div, MouseButton, Pixels, Point, Role, SharedString, Size, Window,
    anchored, deferred, div, point, px, size,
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
    /// Between the app's dark colours and those the mail was written with.
    SwitchColours,
    Folder(FolderId),
    Role(FolderRole),
    Delete,
    DeleteDraft(DraftId),
    CancelSend(DraftId),
    /// An account that did not fit in the filter row.
    Chip(AccountId),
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
    ShowDrafts,
}

pub enum Overlay {
    Menu {
        at: Point<Pixels>,
        items: Vec<MenuItem>,
        highlighted: usize,
        /// The menu lies over the web view, which therefore has to go.
        covers_page: bool,
    },
    Confirm {
        title: SharedString,
        body: SharedString,
        action_label: SharedString,
        action: Option<Confirmed>,
    },
    Phone(Box<super::phone::Phone>),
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
    /// The event a reminder is about.
    pub event: Option<(EventId, i64)>,
    pub lasts: Duration,
}

impl Toast {
    pub fn info(text: String) -> Self {
        Self {
            text: text.into(),
            error: false,
            undo: None,
            event: None,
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

    pub fn with_event(mut self, event: EventId, occurrence: i64) -> Self {
        self.event = Some((event, occurrence));
        self
    }
}

const MENU_WIDTH: f32 = 232.;
/// Around the edges of the window.
const MENU_MARGIN: f32 = 12.;

fn menu_place(
    at: Point<Pixels>,
    items: usize,
    viewport: Size<Pixels>,
    page: Bounds<Pixels>,
) -> (Point<Pixels>, bool) {
    let width = px(MENU_WIDTH);
    let height = px(items as f32 * 40. + 14.).min(viewport.height - px(32.));
    let margin = px(MENU_MARGIN);
    let y = at.y.min(viewport.height - margin - height).max(margin);
    let fit = |x: Pixels| x.min(viewport.width - margin - width).max(margin);
    // Until the page has been laid out its place is unknown, so assume the worst.
    let covers = |x: Pixels| {
        page.size.width <= px(0.) || Bounds::new(point(x, y), size(width, height)).intersects(&page)
    };
    let right = fit(at.x);
    let left = fit(at.x - width);
    let x = if covers(right) && !covers(left) {
        left
    } else {
        right
    };
    (point(x, y), covers(x))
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
        let (at, covers_page) = self.place_menu(at, items.len(), window, cx);
        self.overlay = Some(Overlay::Menu {
            at,
            items,
            highlighted: 0,
            covers_page,
        });
        window.focus(&self.overlay_focus, cx);
        cx.notify();
    }

    /// Where the menu goes, kept off the web view if either side of the pointer allows,
    /// and whether it still lies over it.
    fn place_menu(
        &self,
        at: Point<Pixels>,
        items: usize,
        window: &Window,
        cx: &gpui_kit::App,
    ) -> (Point<Pixels>, bool) {
        let Some(page) = self.webview.as_ref().map(|view| view.read(cx).bounds()) else {
            return (at, false);
        };
        menu_place(at, items, window.viewport_size(), page)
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
        // Mail that has not left yet can only be stopped.
        if let Some(draft) = self.service.outbox_draft(id) {
            let items = vec![MenuItem {
                label: "Cancel sending".into(),
                icon: "line-x",
                action: MenuAction::CancelSend(draft),
            }];
            self.open_menu(at, items, window, cx);
            return;
        }
        let unread = self.any_unread();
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
        if !many && self.message.as_ref().is_some_and(|m| m.row.id == id) {
            items.extend(self.colours_item());
        }
        self.open_menu(at, items, window, cx);
    }

    fn any_unread(&self) -> bool {
        self.pages
            .rows()
            .any(|r| self.selection.contains(r.id) && r.unread)
    }

    /// For an HTML mail in the dark theme.
    fn colours_item(&self) -> Option<MenuItem> {
        let open = self.message.as_ref()?.row.id;
        self.can_switch_colours().then(|| MenuItem {
            label: if self.original_colours.contains(&open) {
                "Dark colours".into()
            } else {
                "Original colours".into()
            },
            icon: "options",
            action: MenuAction::SwitchColours,
        })
    }

    /// What the reader's bar has no button for.
    pub fn open_more_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let unread = self.any_unread();
        let mut items = vec![
            MenuItem {
                label: "Reply to all".into(),
                icon: "reply",
                action: MenuAction::ReplyAll,
            },
            MenuItem {
                label: if unread {
                    "Mark as read".into()
                } else {
                    "Mark as unread".into()
                },
                icon: "check",
                action: MenuAction::Read(unread),
            },
        ];
        items.extend(self.colours_item());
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
        } else if self.screen == super::Screen::Mail && !self.search.read(cx).value().is_empty() {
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
            MenuAction::SwitchColours => self.toggle_original_colours(window, cx),
            MenuAction::Chip(id) => self.set_chip(super::Chip::Account(id), cx),
            MenuAction::Folder(folder) => {
                let ids = self.selected_ids();
                self.move_messages(ids, Target::Folder(folder), window, cx);
            }
            MenuAction::Role(role) => self.move_selected(role, window, cx),
            MenuAction::Delete => self.delete_selected(window, cx),
            MenuAction::CancelSend(draft) => self.cancel_waiting(draft, cx),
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
                self.change_slowly(cx, move |s| s.remove_account(id));
                self.close_message(cx);
                self.selection.clear();
                self.accounts_view
                    .update(cx, |view, cx| view.show_choices(window, cx));
            }
            Some(Confirmed::DeleteDraft(id)) => self.change(cx, move |s| s.delete_draft(id)),
            Some(Confirmed::ShowDrafts) => self.set_view(super::View::Drafts, cx),
            None => {}
        }
    }

    pub fn toast_view(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let toast = self.toast.as_ref()?;
        let action = |id: &'static str, label: &'static str| {
            button(&t, id, label)
                .h(px(40.))
                .px(px(16.))
                .flex()
                .items_center()
                .rounded_full()
                .bg(t.pri)
                .text_color(t.onpri)
                .font_weight(SEMIBOLD)
                .child(label)
        };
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
                    action("undo", "Undo")
                        .on_click(cx.listener(|this, _, window, cx| this.undo(window, cx))),
                )
            })
            .when_some(toast.event, |d, (event, occurrence)| {
                d.child(action("open-event", "Open").on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.toast = None;
                        this.open_event(event, occurrence, window, cx);
                    },
                )))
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
        if (self.screen != super::Screen::Mail || self.accounts.is_empty())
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
            Some(Overlay::Phone(phone)) => layers.push(self.phone_layer(phone, window, cx)),
            Some(Overlay::Menu {
                at,
                items,
                highlighted,
                ..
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
                    .w(px(MENU_WIDTH))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_keep_off_the_page_when_they_can() {
        let viewport = size(px(1440.), px(900.));
        let page = Bounds::new(point(px(720.), px(312.)), size(px(680.), px(470.)));
        // Over the list: untouched.
        let at = point(px(100.), px(400.));
        assert_eq!(menu_place(at, 5, viewport, page), (at, false));
        // Near the page: opens to the left of the pointer instead.
        let at = point(px(620.), px(245.));
        let (placed, covers) = menu_place(at, 10, viewport, page);
        assert_eq!((placed.x, covers), (px(388.), false));
        // In the middle of the page there is no way round it.
        assert!(menu_place(point(px(1100.), px(400.)), 5, viewport, page).1);
    }
}
