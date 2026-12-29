//! The reader column: action bar, message card and quick reply.

use std::ops::Range;

use bemail_engine::{Attachment, DraftId, FolderRole, Message};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, InteractiveText, Role, SharedString, Stateful, StyledText,
    UnderlineStyle, Window, div, img, point, px, rgb,
};

use super::widgets::{
    Kind, MEDIUM, SEMIBOLD, avatar, bar, button, card, disc, icon_button, pill, round, tag,
};
use super::{Content, Mail, View};
use crate::icons::icon;

/// Where the web links in plain text are.
pub fn links(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("http").map(|at| at + from) {
        let rest = &text[at..];
        if rest.starts_with("http://") || rest.starts_with("https://") {
            let end = rest
                .find(|c: char| c.is_whitespace() || "<>\"'`".contains(c))
                .unwrap_or(rest.len());
            let link = rest[..end].trim_end_matches(['.', ',', ';', ':', ')', ']', '!', '?']);
            found.push(at..at + link.len());
            from = at + end;
        } else {
            from = at + 4;
        }
    }
    found
}

/// Longer texts are cut: laying out megabytes would stall the window.
const TEXT_LIMIT: usize = 200_000;

impl Mail {
    /// Reply and Forward need the message's text, which may not be here yet.
    fn action_bar(&self, has_text: bool, narrow: bool, cx: &mut Context<Self>) -> Div {
        let size = if narrow { 40. } else { 52. };
        let t = self.theme;
        let reply = button(&t, "reply", "Reply")
            .h(px(size))
            .px(px(if narrow { 12. } else { 20. }))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded_full()
            .bg(t.pri)
            .text_color(t.onpri)
            .font_weight(SEMIBOLD)
            .text_size(px(15.))
            .child(icon("reply", 22., t.onpri))
            .child("Reply")
            .when(!narrow, |d| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .opacity(0.85)
                        .child(self.layout.key("R")),
                )
            })
            .on_click(cx.listener(|this, _, _, cx| this.reply(false, cx)));
        let action = |id: &'static str, label: &'static str, name: &str, color| {
            icon_button(&t, id, label, name, size, t.bg, color)
        };
        bar(&t)
            .h(px(68.))
            .p(px(8.))
            .when(narrow, |d| d.gap(px(4.)))
            .when(has_text, |d| {
                d.child(reply).child(
                    action("forward", "Forward", "forward", t.ink)
                        .on_click(cx.listener(|this, _, _, cx| this.forward(cx))),
                )
            })
            .child(div().flex_1())
            .child(
                action("archive", "Archive", "archive", t.ink).on_click(cx.listener(
                    |this, _, window, cx| this.move_selected(FolderRole::Archive, window, cx),
                )),
            )
            .child(
                action("move", "Move to folder", "folder", t.ink).on_click(cx.listener(
                    |this, event: &gpui_kit::ClickEvent, window, cx| {
                        let at = event.position();
                        this.open_move_menu(point(at.x - px(190.), at.y + px(30.)), window, cx)
                    },
                )),
            )
            .child(action("spam", "Mark as spam", "spam", t.ink).on_click(
                cx.listener(|this, _, window, cx| this.move_selected(FolderRole::Spam, window, cx)),
            ))
            .child(
                action("trash", "Delete", "trash", t.err)
                    .on_click(cx.listener(|this, _, window, cx| this.delete_selected(window, cx))),
            )
            .when(has_text, |d| {
                d.child(
                    action("more", "More actions", "line-more", t.ink).on_click(cx.listener(
                        |this, event: &gpui_kit::ClickEvent, window, cx| {
                            let at = event.position();
                            this.open_more_menu(point(at.x, at.y + px(30.)), window, cx)
                        },
                    )),
                )
            })
    }

    fn heading(&self, m: &Message, narrow: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let zone = jiff::tz::TimeZone::system();
        let when = crate::format::long_time(m.row.date, crate::format::now(), &zone);
        let to = crate::format::recipients(&m.to, &m.cc, &self.own_addresses());
        let account = self.account(m.row.account).map(|a| a.settings.name.clone());
        let starred = m.row.starred;
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(
                div()
                    .id("subject")
                    .role(Role::Heading)
                    .aria_label(m.row.subject.clone())
                    .text_size(px(26.))
                    .line_height(px(31.))
                    .font_weight(SEMIBOLD)
                    .line_clamp(2)
                    .child(if m.row.subject.is_empty() {
                        "No subject".to_string()
                    } else {
                        m.row.subject.clone()
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(avatar(&m.row.from, 52.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .items_baseline()
                                    .child(
                                        div()
                                            .flex_none()
                                            .max_w_full()
                                            .truncate()
                                            .text_size(px(16.))
                                            .font_weight(SEMIBOLD)
                                            .child(crate::format::name(&m.row.from).to_string()),
                                    )
                                    // The real address, so a borrowed name does not pass.
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(12.))
                                            .text_color(t.mut_)
                                            .child(m.row.from.email.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(t.mut_)
                                    .truncate()
                                    .child(to),
                            ),
                    )
                    .when_some(account.filter(|_| !narrow), |d, name| {
                        d.child(tag(name, t.pri))
                    })
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(13.))
                            .text_color(t.mut_)
                            .child(when),
                    )
                    .child(
                        round(
                            &t,
                            "star",
                            if starred { "Remove star" } else { "Star" },
                            36.,
                            t.s1,
                        )
                        .child(icon(
                            if starred { "star-solid" } else { "star" },
                            20.,
                            if starred { t.acc } else { t.mut_ },
                        ))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_star(cx))),
                    ),
            )
            .child(div().h(px(1.)).bg(t.out))
    }

    /// Plain text, drawn natively, with its web links clickable.
    fn text_block(&self, text: &str, cx: &mut Context<Self>) -> Div {
        let mut cut = text.len().min(TEXT_LIMIT);
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        let link_colour = self.theme.pri;
        let main = cx.entity().downgrade();
        let paragraphs = text[..cut]
            .split("\n\n")
            .enumerate()
            .map(|(ix, paragraph)| {
                let ranges = links(paragraph);
                if ranges.is_empty() {
                    return div().child(paragraph.to_string()).into_any_element();
                }
                let urls: Vec<String> = ranges
                    .iter()
                    .map(|r| paragraph[r.clone()].to_string())
                    .collect();
                let style = gpui_kit::HighlightStyle {
                    color: Some(link_colour),
                    underline: Some(UnderlineStyle {
                        thickness: px(1.),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                let styled = StyledText::new(SharedString::from(paragraph.to_string()))
                    .with_highlights(
                        ranges
                            .iter()
                            .map(|r| (r.clone(), style))
                            .collect::<Vec<_>>(),
                    );
                let main = main.clone();
                div()
                    .child(InteractiveText::new(("links", ix), styled).on_click(
                        ranges,
                        move |clicked, _, cx| {
                            if let Some(url) = urls.get(clicked) {
                                main.update(cx, |this, cx| this.open_link(url, cx)).ok();
                            }
                        },
                    ))
                    .into_any_element()
            });
        div()
            .flex_none()
            .max_w(px(620.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .text_size(px(16.))
            .line_height(px(24.))
            .children(paragraphs)
            .when(cut < text.len(), |d| d.child("[The rest is not shown]"))
    }

    fn attachment_row(&self, a: &Attachment, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let (id, name) = (a.id, a.name.clone());
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(disc("options", t.pri, 46.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .font_weight(SEMIBOLD)
                            .child(a.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(t.mut_)
                            .child(crate::format::size(a.size)),
                    ),
            )
            .child(
                button(&t, ("save", id as u64), format!("Save {}", a.name))
                    .size(px(44.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(t.pri.opacity(0.14))
                    .child(icon("downloads", 20., t.pri))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.save_attachment(id, &name, window, cx)
                    })),
            )
    }

    /// Image previews, then the other files.
    fn attachments(&self, m: &Message, cx: &mut Context<Self>) -> Div {
        let pictures: Vec<&Attachment> = m
            .attachments
            .iter()
            .filter(|a| self.previews.contains_key(&a.id))
            .collect();
        let others = m
            .attachments
            .iter()
            .filter(|a| !self.previews.contains_key(&a.id));
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(14.))
            .when(!pictures.is_empty(), |d| {
                d.child(div().flex().gap(px(12.)).children(pictures.iter().map(|a| {
                    let (id, name) = (a.id, a.name.clone());
                    button(
                        &self.theme,
                        ("picture", id as u64),
                        format!("Save {}", a.name),
                    )
                    .flex_1()
                    .min_w_0()
                    .h(px(128.))
                    .rounded(px(16.))
                    .overflow_hidden()
                    .children(self.previews.get(&id).map(|path| {
                        img(path.clone())
                            .size_full()
                            .rounded(px(16.))
                            .object_fit(gpui_kit::ObjectFit::Cover)
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.save_attachment(id, &name, window, cx)
                    }))
                })))
            })
            .children(others.map(|a| self.attachment_row(a, cx)))
    }

    fn conversation_view(&self, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        if self.conversation.is_empty() {
            return None;
        }
        let zone = jiff::tz::TimeZone::system();
        let rows =
            self.conversation.iter().take(50).map(|row| {
                let id = row.id;
                let from = crate::format::name(&row.from).to_string();
                button(&t, ("older", id as u64), format!("{from}, {}", row.subject))
                    .h(px(44.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(8.))
                    .rounded(px(16.))
                    .hover(|s| s.bg(t.tonal))
                    .child(avatar(&row.from, 28.))
                    .child(
                        div()
                            .flex_none()
                            .w(px(130.))
                            .truncate()
                            .font_weight(SEMIBOLD)
                            .child(from),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(t.mut_)
                            .child(row.preview.clone()),
                    )
                    .child(div().text_size(px(12.)).text_color(t.mut_).child(
                        crate::format::list_time(row.date, crate::format::now(), &zone),
                    ))
                    .on_click(cx.listener(move |this, _, window, cx| this.open(id, window, cx)))
            });
        Some(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .text_size(px(13.))
                .child(
                    div()
                        .px(px(8.))
                        .pb(px(4.))
                        .text_size(px(11.))
                        .font_weight(SEMIBOLD)
                        .text_color(t.mut_)
                        .child("IN THIS CONVERSATION"),
                )
                .children(rows),
        )
    }

    fn notice(&self, text: String) -> Div {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(16.))
            .min_h(px(40.))
            .rounded(px(20.))
            .bg(self.theme.tonal)
            .text_size(px(13.))
            .child(div().flex_1().min_w_0().child(text))
    }

    fn html_body(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let column = div().flex_1().min_h_0().flex().flex_col().gap(px(10.));
        // In the colour of the page, which is white for a mail in its original colours.
        let sheet = div()
            .flex_1()
            .min_h_0()
            .bg(rgb(self.sheet_colour()))
            .overflow_hidden();
        match &self.content {
            Content::Web { blocked_remote } => column
                .when(*blocked_remote, |d| {
                    d.child(
                        self.notice("Remote images blocked".into()).child(
                            button(&t, "show-images", "Show remote images")
                                .px(px(8.))
                                .rounded_full()
                                .font_weight(SEMIBOLD)
                                .text_color(t.pri)
                                .child("Show")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.show_remote_images(window, cx)
                                })),
                        ),
                    )
                })
                .child(if self.web_shown() {
                    sheet.children(self.webview.clone())
                } else {
                    // Something is open above, or the page is not there yet. A blank sheet
                    // stands in for it; redrawn text would jump.
                    sheet
                }),
            _ => column,
        }
    }

    /// The header of a message whose text could not be fetched.
    fn missing_view(&self, shell: Div, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let Some((row, error)) = &self.missing else {
            return shell;
        };
        let id = row.id;
        let zone = jiff::tz::TimeZone::system();
        let when = crate::format::long_time(row.date, crate::format::now(), &zone);
        shell
            .child(
                div()
                    .flex_none()
                    .text_size(px(26.))
                    .line_height(px(31.))
                    .font_weight(SEMIBOLD)
                    .line_clamp(2)
                    .child(row.subject.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(avatar(&row.from, 52.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(SEMIBOLD)
                                    .child(crate::format::name(&row.from).to_string()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(t.mut_)
                                    .child(row.from.email.clone()),
                            ),
                    )
                    .child(div().text_size(px(13.)).text_color(t.mut_).child(when)),
            )
            .child(div().flex_none().h(px(1.)).bg(t.out))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(10.))
                    .text_center()
                    .child(disc("downloads", t.pri, 56.))
                    .child(div().font_weight(SEMIBOLD).child("Not downloaded yet"))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(t.mut_)
                            .child(error.clone()),
                    )
                    .child(pill(&t, "retry", "Retry", None, Kind::Primary).on_click(
                        cx.listener(move |this, _, window, cx| this.open(id, window, cx)),
                    )),
            )
    }

    /// Above a message that has not left: why, and the way to stop it.
    fn waiting_bar(&self, draft: DraftId, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let text = match &self.waiting_error {
            Some(error) => format!("Waiting to be sent. {error}"),
            None => "Waiting to be sent".to_string(),
        };
        bar(&t)
            .h_auto()
            .min_h(px(68.))
            .p(px(8.))
            .pl(px(22.))
            .child(div().flex_1().min_w_0().font_weight(MEDIUM).child(text))
            .child(
                pill(&t, "cancel-send", "Cancel sending", None, Kind::Outline)
                    .on_click(cx.listener(move |this, _, _, cx| this.cancel_waiting(draft, cx))),
            )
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
                div().flex_1().child(
                    Input::new(&self.quick)
                        .appearance(false)
                        .aria_label("Quick reply"),
                ),
            )
            .child(
                icon_button(
                    &t,
                    "quick-attach",
                    "Reply with attachments",
                    "clip",
                    52.,
                    t.bar,
                    t.ink,
                )
                .on_click(cx.listener(|this, _, _, cx| this.reply_with_files(cx))),
            )
            .child(
                icon_button(&t, "send", "Send quick reply", "send", 52., t.pri, t.onpri)
                    .on_click(cx.listener(|this, _, window, cx| this.send_quick(window, cx))),
            )
    }

    pub(super) fn reader(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let waiting = self.waiting();
        let column = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(match waiting {
                Some(draft) => self.waiting_bar(draft, cx),
                None => self.action_bar(
                    self.missing.is_none(),
                    super::narrow(self.layout, window),
                    cx,
                ),
            });
        let shell = card(&t)
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(18.))
            .px(px(28.))
            .py(px(26.))
            .overflow_hidden();
        let centred = |shell: Div, name: &str, text: String| {
            shell
                .items_center()
                .justify_center()
                .text_color(t.mut_)
                .child(disc(name, t.pri, 64.))
                .child(div().font_weight(MEDIUM).child(text))
        };
        if self.selection.len() > 1 {
            let text = format!("{} messages selected", self.selection.len());
            return column.child(centred(shell, "inbox", text));
        }
        if self.missing.is_some() {
            return column.child(self.missing_view(shell, cx));
        }
        let Some(m) = self.message.clone() else {
            let text = match &self.content {
                Content::Failed(error) => error.clone(),
                Content::Loading => "Opening\u{2026}".into(),
                _ if self.view == View::Drafts => "Choose a draft to go on writing".into(),
                _ => "Select a message".into(),
            };
            return column.child(centred(shell, "mail", text));
        };
        let has_attachments = !m.attachments.is_empty();
        let heading = self.heading(&m, super::narrow(self.layout, window), cx);
        let body: AnyElement = match &self.content {
            Content::Web { .. } => {
                let footer = (has_attachments || !self.conversation.is_empty()).then(|| {
                    div()
                        .id("after-html")
                        .flex_none()
                        .max_h(px(190.))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .when(has_attachments, |d| d.child(self.attachments(&m, cx)))
                        .children(self.conversation_view(cx))
                });
                shell
                    .child(heading)
                    .child(self.html_body(cx))
                    .children(footer)
                    .into_any_element()
            }
            content => {
                let reason = match content {
                    Content::Fallback { reason } => Some(format!("Shown as plain text: {reason}")),
                    _ => None,
                };
                let scrolled: Stateful<Div> = div()
                    .id(("body", m.row.id as u64))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_h_full()
                            .gap(px(18.))
                            .children(reason.map(|r| self.notice(r)))
                            .child(self.text_block(&m.text, cx))
                            // Attachments sit at the foot of the card.
                            .child(div().flex_1())
                            .when(has_attachments, |d| d.child(self.attachments(&m, cx)))
                            .children(self.conversation_view(cx)),
                    );
                shell.child(heading).child(scrolled).into_any_element()
            }
        };
        column
            .child(body)
            .when(waiting.is_none(), |d| d.child(self.quick_reply(cx)))
    }
}

#[cfg(test)]
mod link_tests {
    use super::links;

    #[test]
    fn finds_web_links_only() {
        let text = "See https://example.com/a?b=1, (http://example.org) and httpd or javascript:x";
        let found: Vec<&str> = links(text).into_iter().map(|r| &text[r]).collect();
        assert_eq!(found, ["https://example.com/a?b=1", "http://example.org"]);
    }
}
