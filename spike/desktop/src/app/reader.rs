//! The reader column: action bar, message card and quick reply.

use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Stateful, div, img, px, white};

use super::widgets::{SEMIBOLD, avatar, bar, card, icon_button, round, tag};
use super::{Content, Mail};
use crate::icons::{icon, scene};
use crate::store::{ACCOUNTS, Message};

impl Mail {
    fn action_bar(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let reply = div()
            .id("reply")
            .h(px(52.))
            .px(px(20.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded_full()
            .bg(t.pri)
            .text_color(t.onpri)
            .font_weight(SEMIBOLD)
            .text_size(px(15.))
            .cursor_pointer()
            .child(icon("reply", 22., t.onpri))
            .child("Reply")
            .child(
                div()
                    .text_size(px(12.))
                    .opacity(0.85)
                    .child(if cfg!(target_os = "macos") {
                        "⌘R"
                    } else {
                        "Ctrl+R"
                    }),
            )
            .on_click(cx.listener(|this, _, window, cx| this.reply(window, cx)));
        let action = |name: &'static str, color| icon_button(name, name, 52., t.bg, color);
        bar(&t)
            .h(px(68.))
            .p(px(8.))
            .child(reply)
            .child(
                action("forward", t.ink).on_click(cx.listener(|this, _, _, cx| this.forward(cx))),
            )
            .child(div().flex_1())
            .child(
                action("archive", t.ink)
                    .on_click(cx.listener(|this, _, w, cx| this.move_open("archive", w, cx))),
            )
            .child(
                action("spam", t.ink)
                    .on_click(cx.listener(|this, _, w, cx| this.move_open("spam", w, cx))),
            )
            .child(
                action("trash", t.err)
                    .on_click(cx.listener(|this, _, w, cx| this.move_open("trash", w, cx))),
            )
    }

    fn heading(&self, m: &Message) -> Div {
        let t = self.theme;
        let when = if m.row.time.contains(':') {
            format!("Today, {}", m.row.time)
        } else {
            m.row.time.clone()
        };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .text_size(px(26.))
                    .line_height(px(31.))
                    .font_weight(SEMIBOLD)
                    .child(m.row.subject.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(avatar(&m.row.sender, m.row.colour, 52.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(SEMIBOLD)
                                    .child(m.row.sender.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(t.mut_)
                                    .truncate()
                                    .child(format!("{} <{}>", m.to_line, m.email)),
                            ),
                    )
                    .child(tag(ACCOUNTS[m.account as usize].0, t.pri))
                    .child(div().text_size(px(13.)).text_color(t.mut_).child(when)),
            )
            .child(div().h(px(1.)).bg(t.out))
    }

    fn text_body(&self, text: &str) -> Stateful<Div> {
        div()
            .id("body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .max_w(px(620.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .children(
                        text.split("\n\n")
                            .map(|paragraph| div().child(paragraph.to_string())),
                    ),
            )
    }

    fn attachments(&self, m: &Message) -> Div {
        let t = self.theme;
        let venue = m.row.subject == "Venue photos for Saturday";
        let (name, size) = if venue {
            ("Floor plan.pdf", "1.2 MB")
        } else {
            ("Attachment.pdf", "240 KB")
        };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(18.))
            .when(venue, |d| {
                d.child(div().flex().gap(px(12.)).children((0..3).map(|k| {
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(128.))
                        .child(img(scene(k)).size_full())
                })))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        round("file", 46., t.pri.opacity(0.14))
                            .cursor_default()
                            .child(icon("options", 24., t.pri)),
                    )
                    .child(
                        div()
                            .child(div().text_size(px(15.)).font_weight(SEMIBOLD).child(name))
                            .child(div().text_size(px(12.)).text_color(t.mut_).child(size)),
                    ),
            )
    }

    fn html_body(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let notice = |text: String| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(16.))
                .h(px(40.))
                .rounded_full()
                .bg(t.tonal)
                .text_size(px(13.))
                .child(div().flex_1().truncate().child(text))
        };
        let column = div().flex_1().min_h_0().flex().flex_col().gap(px(10.));
        match &self.content {
            Content::Web { blocked_remote } => column
                .when(*blocked_remote, |d| {
                    d.child(
                        notice("Remote images blocked".into()).child(
                            div()
                                .id("show-images")
                                .cursor_pointer()
                                .font_weight(SEMIBOLD)
                                .text_color(t.pri)
                                .child("Show")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.show_remote_images(window, cx)
                                })),
                        ),
                    )
                })
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .bg(white())
                        .children(self.webview.clone()),
                ),
            Content::Fallback { reason, text } => column
                .child(notice(format!("Shown as plain text: {reason}")))
                .child(self.text_body(text)),
            Content::Loading => column,
            Content::Text => column,
        }
    }

    fn quick_reply(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        div()
            .h(px(64.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(10.))
            .pr(px(6.))
            .rounded_full()
            .bg(t.bar)
            .border_1()
            .border_color(t.out)
            .text_size(px(15.))
            .child(
                div()
                    .flex_1()
                    .child(Input::new(&self.quick).appearance(false)),
            )
            .child(
                icon_button("send", "send", 52., t.pri, t.onpri)
                    .on_click(cx.listener(|this, _, window, cx| this.send_quick(window, cx))),
            )
    }

    pub(super) fn reader(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let column = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(self.action_bar(cx));
        let shell = card(&t)
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(18.))
            .px(px(28.))
            .py(px(26.))
            .overflow_hidden();
        let Some(m) = &self.message else {
            return column.child(
                shell
                    .items_center()
                    .justify_center()
                    .text_color(t.mut_)
                    .child("Select a message"),
            );
        };
        let body = if m.html.is_some() {
            shell.child(self.heading(m)).child(self.html_body(cx))
        } else {
            shell
                .child(self.heading(m))
                .child(self.text_body(&m.body))
                .when(m.row.attachment, |d| d.child(self.attachments(m)))
        };
        let sent = self.sent.iter().rev().find(|s| s.message == Some(m.row.id));
        column
            .child(body)
            .when_some(sent, |d, sent| {
                d.child(
                    div()
                        .flex_none()
                        .px(px(22.))
                        .text_size(px(13.))
                        .text_color(t.good)
                        .truncate()
                        .child(format!(
                            "Sent (kept in memory only): {}",
                            sent.body.split_whitespace().collect::<Vec<_>>().join(" ")
                        )),
                )
            })
            .child(self.quick_reply(cx))
    }
}
