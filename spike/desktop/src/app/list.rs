//! The message list: header pill, filter chips and the virtualised rows.

use std::ops::Range;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Div, Stateful, Window, div, px, uniform_list};

use super::Mail;
use super::widgets::{MEDIUM, SEMIBOLD, avatar, bar, card, icon_button, round};
use crate::icons::icon;
use crate::store::{ACCOUNTS, Chip, Row, Scope};

pub const ROW_HEIGHT: f32 = 80.;
const WIDTH: f32 = 392.;

impl Mail {
    fn scope_title(&self) -> String {
        match self.query.scope {
            Scope::AllInboxes => "All inboxes".into(),
            Scope::Starred => "Starred".into(),
            Scope::Drafts => "Drafts".into(),
            Scope::Outbox => "Outbox".into(),
            Scope::Inbox(a) => format!("{} inbox", ACCOUNTS[a as usize].0),
            Scope::AllMail(a) => format!("{}: all mail", ACCOUNTS[a as usize].0),
            Scope::Contracts(_) => "Contracts".into(),
        }
    }

    fn subtitle(&self) -> String {
        if !self.query.search.trim().is_empty() {
            let n = self.ids.len();
            return format!("{n} {}", if n == 1 { "match" } else { "matches" });
        }
        match self.query.scope {
            Scope::AllInboxes => format!("4 accounts · {} unread", self.counts.unread_inboxes),
            _ => format!("{} messages", self.ids.len()),
        }
    }

    pub(super) fn list_column(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let header = bar(&t)
            .h(px(68.))
            .p(px(8.))
            .child(round("list-mark", 52., t.bg).child(icon("mail", 28., t.pri)))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .text_size(px(18.))
                            .line_height(px(23.))
                            .font_weight(SEMIBOLD)
                            .child(self.scope_title()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(t.mut_)
                            .child(self.subtitle()),
                    ),
            )
            .child(
                icon_button(
                    "sort",
                    "line-filter",
                    52.,
                    t.bg,
                    if self.query.oldest_first {
                        t.pri
                    } else {
                        t.ink
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_order(cx))),
            );

        let chips = [
            (Chip::All, "All"),
            (Chip::Unread, "Unread"),
            (Chip::Work, "Work"),
            (Chip::Personal, "Personal"),
        ];
        let chips = div()
            .flex_none()
            .flex()
            .gap(px(8.))
            .children(chips.map(|(chip, label)| {
                let on = self.query.chip == chip;
                div()
                    .id(label)
                    .h(px(38.))
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .cursor_pointer()
                    .text_size(px(14.))
                    .font_weight(SEMIBOLD)
                    .border_1()
                    .map(|d| {
                        if on {
                            d.bg(t.sel).text_color(t.onsel).border_color(t.sel)
                        } else {
                            d.bg(t.tonal).border_color(t.line)
                        }
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_chip(chip, cx)))
            }));

        let list = if self.ids.is_empty() {
            div()
                .p(px(24.))
                .text_color(t.mut_)
                .text_size(px(14.))
                .child(if self.view_pending() {
                    "Loading…"
                } else {
                    "No messages"
                })
                .into_any_element()
        } else {
            uniform_list("messages", self.ids.len(), cx.processor(Self::list_rows))
                .track_scroll(&self.scroll)
                .size_full()
                .into_any_element()
        };

        div()
            .w(px(WIDTH))
            .flex_none()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(header)
            .child(chips)
            .child(
                card(&t)
                    .flex_1()
                    .min_h_0()
                    .py(px(4.))
                    .overflow_hidden()
                    .child(list),
            )
    }

    fn list_rows(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        range
            .map(|ix| match self.row(ix, cx) {
                Some(row) => self.list_row(ix, &row, cx).into_any_element(),
                None => {
                    self.placeholders_drawn += 1;
                    div().h(px(ROW_HEIGHT)).into_any_element()
                }
            })
            .collect()
    }

    fn list_row(&self, ix: usize, row: &Row, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let on = self.selected == Some(row.id);
        let id = row.id;
        let strong = if row.unread { SEMIBOLD } else { MEDIUM };
        let normal = if row.unread {
            SEMIBOLD
        } else {
            gpui_kit::FontWeight::NORMAL
        };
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
                            .child(row.sender.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(normal)
                            .text_color(if row.unread { t.pri } else { t.mut_ })
                            .child(row.time.clone()),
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
                    .when(row.attachment, |d| d.child(icon("clip", 16., t.mut_)))
                    .when(row.starred, |d| d.child(icon("star-solid", 16., t.acc))),
            );

        div()
            .id(("row", ix))
            .h(px(ROW_HEIGHT))
            .w_full()
            .relative()
            .px(px(4.))
            .cursor_pointer()
            .child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .rounded(px(18.))
                    .when(on, |d| d.bg(t.pri.opacity(if t.dark { 0.15 } else { 0.1 })))
                    .child(avatar(&row.sender, row.colour, 46.))
                    .child(text),
            )
            .child(
                div()
                    .absolute()
                    .left(px(16.))
                    .right(px(16.))
                    .bottom_0()
                    .h(px(1.))
                    .bg(t.out),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                window.focus(&this.focus, cx);
                this.open(id, window, cx);
            }))
    }
}
