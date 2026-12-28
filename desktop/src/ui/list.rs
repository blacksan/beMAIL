//! The message list: header pill, filter chips and the virtualised rows. Drafts use the
//! same rows.

use std::ops::Range;

use bemail_engine::{Draft, MessageRow, SyncState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, MouseButton, MouseDownEvent, Role, SharedString, Stateful, Window,
    div, px, uniform_list,
};

use super::chrome::{DragLabel, Dragged};
use super::overlay::{MenuAction, MenuItem};
use super::widgets::{MEDIUM, SEMIBOLD, avatar, bar, button, card, chip, disc, icon_button};
use super::{Chip, Layout, Mail, View};
use crate::icons::icon;

pub const ROW_HEIGHT: f32 = 80.;

impl Mail {
    pub fn view_title(&self) -> SharedString {
        match self.view {
            View::AllInboxes => "All inboxes".into(),
            View::Starred => "Starred".into(),
            View::Drafts => "Drafts".into(),
            View::Outbox => "Outbox".into(),
            View::Folder(id) => self
                .folders
                .iter()
                .find(|f| f.id == id)
                .map(|f| match self.account(f.account) {
                    Some(a) => format!("{}: {}", a.settings.name, f.name).into(),
                    None => f.name.clone().into(),
                })
                .unwrap_or_else(|| "Folder".into()),
        }
    }

    fn subtitle(&self, cx: &Context<Self>) -> String {
        let n = |count: usize, one: &str, many: &str| {
            format!("{count} {}", if count == 1 { one } else { many })
        };
        if self.view == View::Drafts {
            return n(self.drafts.len(), "draft", "drafts");
        }
        if !self.search.read(cx).value().trim().is_empty() {
            return n(self.ids.len(), "match", "matches");
        }
        if self.selection.len() > 1 {
            return format!("{} selected", self.selection.len());
        }
        match self.view {
            View::AllInboxes => format!(
                "{} \u{b7} {} unread",
                n(self.accounts.len(), "account", "accounts"),
                self.counts.all_inboxes_unread
            ),
            View::Outbox => n(self.ids.len(), "waiting to send", "waiting to send"),
            _ => n(self.ids.len(), "message", "messages"),
        }
    }

    /// Offline or failed accounts, above the list.
    fn banners(&self, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let t = self.theme;
        let banner = |id: SharedString, text: String| {
            div()
                .id(id)
                .role(Role::Status)
                .aria_label(text.clone())
                .flex_none()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(16.))
                .py(px(8.))
                .rounded(px(19.))
                .bg(t.tonal)
                .text_size(px(13.))
                .child(div().flex_1().min_w_0().child(text))
        };
        let mut banners = Vec::new();
        if self
            .accounts
            .iter()
            .any(|a| matches!(a.state, SyncState::Offline { .. }))
        {
            banners.push(banner(
                "offline".into(),
                "Offline. Showing saved mail; changes go out later.".into(),
            ));
        }
        for account in &self.accounts {
            if let SyncState::Failed(error) = &account.state {
                let id = account.id;
                banners.push(
                    banner(
                        format!("failed-{id}").into(),
                        format!("{}: {error}", account.settings.name),
                    )
                    .child(
                        button(&t, ("fix", id as u64), "Fix account")
                            .font_weight(SEMIBOLD)
                            .text_color(t.pri)
                            .child("Fix")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.show_accounts(window, cx);
                                this.accounts_view
                                    .update(cx, |view, cx| view.edit(id, window, cx));
                            })),
                    ),
                );
            }
        }
        banners
    }

    fn chips(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let mut chips = vec![
            (Chip::All, SharedString::from("All")),
            (Chip::Unread, "Unread".into()),
        ];
        chips.extend(
            self.accounts
                .iter()
                .map(|a| (Chip::Account(a.id), a.settings.name.clone().into())),
        );
        div()
            .id("chips")
            .flex_none()
            .flex()
            .gap(px(8.))
            // Room for the focus ring, which scrolling would otherwise clip.
            .p(px(2.))
            .m(px(-2.))
            .overflow_x_scroll()
            .children(chips.into_iter().enumerate().map(|(ix, (value, label))| {
                chip(&t, ("chip", ix), label, self.chip == value)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_chip(value, cx)))
            }))
    }

    pub(super) fn list_column(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let header = bar(&t)
            .h(px(68.))
            .p(px(8.))
            .child(disc("mail", t.pri, 52.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .max_w_full()
                            .truncate()
                            .text_size(px(18.))
                            .line_height(px(23.))
                            .font_weight(SEMIBOLD)
                            .child(self.view_title()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(t.mut_)
                            .child(self.subtitle(cx)),
                    ),
            )
            .child(
                icon_button(
                    &t,
                    "sort",
                    "Sort order: newest or oldest first",
                    "line-filter",
                    52.,
                    t.bg,
                    if self.oldest_first { t.pri } else { t.ink },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.oldest_first = !this.oldest_first;
                    this.refresh_view(true, cx);
                })),
            );

        let count = if self.view == View::Drafts {
            self.drafts.len()
        } else {
            self.ids.len()
        };
        let list = if count == 0 {
            self.empty_list(cx).into_any_element()
        } else {
            uniform_list("messages", count, cx.processor(Self::list_rows))
                .track_scroll(&self.scroll)
                .size_full()
                .into_any_element()
        };

        let width = if self.layout == Layout::Windows {
            if self.folder_pane { 360. } else { 430. }
        } else {
            392.
        };
        div()
            .w(px(width))
            .flex_none()
            .min_h_0()
            .relative()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(header)
            // macOS has no title bar, so the search sits here.
            .when(self.layout == Layout::Mac, |d| d.child(self.search_field()))
            .children(self.banners(cx))
            .when(self.view != View::Drafts, |d| d.child(self.chips(cx)))
            .child(
                card(&t)
                    .flex_1()
                    .min_h_0()
                    .p(px(4.))
                    .overflow_hidden()
                    .child(list),
            )
            .children(self.toast_view(cx).map(|toast| {
                toast
                    .absolute()
                    .bottom(px(14.))
                    .left(px(10.))
                    .right(px(10.))
            }))
    }

    fn empty_list(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let searching = !self.search.read(cx).value().trim().is_empty();
        let (title, hint) = if let Some(error) = &self.list_error {
            ("Could not read your mail", error.clone())
        } else if self.view != View::Drafts && self.view_pending() {
            ("Loading\u{2026}", String::new())
        } else if searching {
            (
                "No matches",
                "Search looks at the start of words in sender, subject and text.".into(),
            )
        } else {
            match self.view {
                View::Drafts => ("No drafts", "Unfinished messages are kept here.".into()),
                View::Outbox => (
                    "Nothing waiting",
                    "Messages sit here until they leave.".into(),
                ),
                View::Starred => ("No starred mail", "Star a message to find it here.".into()),
                _ if self.chip == Chip::Unread => ("All read", String::new()),
                _ => ("No messages", String::new()),
            }
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .px(px(24.))
            .text_center()
            .child(disc("inbox", t.pri, 56.))
            .child(div().text_size(px(16.)).font_weight(SEMIBOLD).child(title))
            .child(div().text_size(px(13.)).text_color(t.mut_).child(hint))
    }

    fn list_rows(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if self.view == View::Drafts {
            return range
                .filter_map(|ix| {
                    let draft = self.drafts.get(ix)?.clone();
                    Some(self.draft_row(ix, draft, cx).into_any_element())
                })
                .collect();
        }
        self.visible_rows = range.clone();
        range
            .map(|ix| match self.row(ix, cx) {
                Some(row) => self.message_row(ix, row, cx).into_any_element(),
                None => {
                    self.placeholders_drawn += 1;
                    div().h(px(ROW_HEIGHT)).into_any_element()
                }
            })
            .collect()
    }

    fn row_frame(&self, ix: usize, on: bool, label: String) -> Stateful<Div> {
        let t = self.theme;
        button(&t, ("row", ix), label)
            .role(Role::ListItem)
            // The list is one stop for Tab; the arrows move within it.
            .tab_stop(ix == 0)
            .aria_selected(on)
            .h(px(ROW_HEIGHT))
            .w_full()
            .min_w_0()
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .map(|d| {
                if on {
                    d.rounded(px(18.))
                        .bg(t.pri.opacity(if t.dark { 0.15 } else { 0.1 }))
                } else {
                    d.hover(|s| s.bg(t.tonal.opacity(0.5)))
                }
            })
            .when(ix > 0 && !on, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .left(px(12.))
                        .right(px(12.))
                        .h(px(1.))
                        .bg(t.out),
                )
            })
    }

    fn message_row(&self, ix: usize, row: MessageRow, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let id = row.id;
        let on = self.selection.contains(id)
            || (self.selection.len() == 0 && self.message.as_ref().is_some_and(|m| m.row.id == id));
        let zone = jiff::tz::TimeZone::system();
        let time = crate::format::list_time(row.date, crate::format::now(), &zone);
        let strong = if row.unread { SEMIBOLD } else { MEDIUM };
        let normal = if row.unread {
            SEMIBOLD
        } else {
            gpui_kit::FontWeight::NORMAL
        };
        let from = crate::format::name(&row.from).to_string();
        let label = format!(
            "{}{from}, {}, {time}",
            if row.unread { "Unread. " } else { "" },
            row.subject
        );
        let line = || div().flex().items_center().gap(px(7.));
        let one_line = || div().flex_1().min_w_0().truncate();

        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                line()
                    .when(row.unread, |d| {
                        d.child(div().size(px(8.)).flex_none().rounded_full().bg(t.pri))
                    })
                    .child(
                        one_line()
                            .text_size(px(15.))
                            .font_weight(strong)
                            .child(from),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(normal)
                            .text_color(if row.unread { t.pri } else { t.mut_ })
                            .child(time),
                    ),
            )
            .child(
                line().child(
                    one_line()
                        .text_size(px(14.))
                        .font_weight(normal)
                        .child(row.subject.clone()),
                ),
            )
            .child(
                line()
                    .child(
                        one_line()
                            .text_size(px(13.))
                            .text_color(t.mut_)
                            .child(row.preview.clone()),
                    )
                    .when(row.has_attachments, |d| d.child(icon("clip", 16., t.mut_)))
                    .when(row.starred, |d| d.child(icon("star-solid", 16., t.acc))),
            );

        let dragged = if self.selection.contains(id) {
            self.selection.ordered(&self.ids)
        } else {
            vec![id]
        };
        let label_text: SharedString = if dragged.len() == 1 {
            row.subject.clone().into()
        } else {
            format!("{} messages", dragged.len()).into()
        };
        self.row_frame(ix, on, label)
            .child(avatar(&row.from, 46.))
            .child(text)
            .on_click(
                cx.listener(move |this, event, window, cx| this.click_row(id, event, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.open_context_menu(id, event.position, window, cx)
                }),
            )
            .on_drag(Dragged(dragged), move |_, _, _, cx| {
                cx.new(|_| DragLabel {
                    text: label_text.clone(),
                    theme: t,
                })
            })
    }

    fn draft_row(&self, ix: usize, draft: Draft, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let to = draft
            .to
            .iter()
            .map(crate::format::name)
            .collect::<Vec<_>>()
            .join(", ");
        let to = if to.is_empty() {
            "No recipient yet".to_string()
        } else {
            format!("To {to}")
        };
        let subject = if draft.subject.is_empty() {
            "No subject".to_string()
        } else {
            draft.subject.clone()
        };
        let preview = draft.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let id = draft.id;
        let one_line = || div().w_full().truncate();
        self.row_frame(ix, false, format!("Draft. {to}, {subject}"))
            .child(disc("draft", t.pri, 46.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(one_line().text_size(px(15.)).font_weight(MEDIUM).child(to))
                    .child(one_line().text_size(px(14.)).child(subject))
                    .child(
                        one_line()
                            .text_size(px(13.))
                            .text_color(t.mut_)
                            .child(preview),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.open_draft(draft.clone(), cx)))
            .when_some(id, |d, id| {
                d.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        let items = vec![MenuItem {
                            label: "Delete draft".into(),
                            icon: "trash",
                            action: MenuAction::DeleteDraft(id),
                        }];
                        this.open_menu(event.position, items, window, cx);
                    }),
                )
            })
    }
}
