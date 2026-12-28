//! New message, folders and accounts.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Stateful, div, px};

use super::Mail;
use super::widgets::{MEDIUM, SEMIBOLD, card, tag};
use crate::icons::icon;
use crate::store::{ACCOUNTS, Scope};

impl Mail {
    fn side_item(
        &self,
        icon_name: &'static str,
        label: &'static str,
        count: i64,
        scope: Scope,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let on = self.query.scope == scope;
        let color = if on { t.onsel } else { t.mut_ };
        div()
            .id(format!("scope-{scope:?}"))
            .h(px(40.))
            .flex_shrink(1.)
            .min_h(px(26.))
            .flex()
            .items_center()
            .gap(px(11.))
            .pl(px(12.))
            .pr(px(14.))
            .rounded_full()
            .cursor_pointer()
            .text_size(px(14.))
            .font_weight(if on { SEMIBOLD } else { MEDIUM })
            .map(|d| {
                if on {
                    d.bg(t.sel).text_color(t.onsel)
                } else {
                    d.hover(|s| s.bg(t.tonal))
                }
            })
            .child(icon(icon_name, 21., color))
            .child(div().flex_1().child(label))
            .when(count > 0, |d| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .font_weight(SEMIBOLD)
                        .text_color(color)
                        .child(count.to_string()),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.set_scope(scope, cx)))
    }

    fn account_head(&self, account: usize) -> Div {
        let t = self.theme;
        let (name, kind, _) = ACCOUNTS[account];
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .pt(px(12.))
            .pb(px(4.))
            .text_size(px(13.))
            .font_weight(SEMIBOLD)
            .text_color(t.mut_)
            .child(div().flex_1().child(name))
            .child(tag(kind, if kind == "POP3" { t.acc } else { t.pri }))
    }

    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let c = self.counts;
        let new_message = div()
            .id("new-message")
            .h(px(48.))
            .flex_none()
            .mb(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .rounded_full()
            .bg(t.pri)
            .text_color(t.onpri)
            .text_size(px(15.))
            .font_weight(SEMIBOLD)
            .cursor_pointer()
            .child(icon("compose", 22., t.onpri))
            .child("New message")
            .on_click(cx.listener(|this, _, _, cx| this.new_message(cx)));

        card(&t)
            .w(px(248.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.))
            .p(px(14.))
            .overflow_hidden()
            .child(new_message)
            .child(self.side_item(
                "inbox",
                "All inboxes",
                c.unread_inboxes,
                Scope::AllInboxes,
                cx,
            ))
            .child(self.side_item("star", "Starred", c.starred, Scope::Starred, cx))
            .child(self.side_item("draft", "Drafts", c.drafts, Scope::Drafts, cx))
            .child(self.side_item("outbox", "Outbox", c.outbox, Scope::Outbox, cx))
            .child(self.account_head(0))
            .child(self.side_item("mail", "Inbox", c.unread_by_account[0], Scope::Inbox(0), cx))
            .child(self.side_item("archive", "All mail", 0, Scope::AllMail(0), cx))
            .child(self.account_head(1))
            .child(self.side_item("mail", "Inbox", c.unread_by_account[1], Scope::Inbox(1), cx))
            .child(self.side_item("folder", "Contracts", 0, Scope::Contracts(1), cx))
            .child(self.account_head(2))
            .child(self.side_item("mail", "Inbox", c.unread_by_account[2], Scope::Inbox(2), cx))
            .child(self.account_head(3))
            .child(self.side_item(
                "device",
                "On this computer",
                c.unread_by_account[3],
                Scope::Inbox(3),
                cx,
            ))
    }
}
