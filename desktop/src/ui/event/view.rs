//! The event's page, the bar above it and the questions it asks.

use bemail_engine::{Address, Answer, EditScope, Person};
use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, HighlightStyle, Hsla, InteractiveText, MouseButton, Role,
    SharedString, Stateful, StyledText, UnderlineStyle, Window, anchored, black, deferred, div,
    point, px,
};

use super::{Dialog, EventPane, Shown};
use crate::eventform::{delete_question, full_date, links, reminder_label, to_date, when_text};
use crate::theme::{Theme, hex};
use crate::ui::widgets::{
    Kind, MEDIUM, SEMIBOLD, avatar, bar, button, card, disc, icon_button, pill, rule, tag,
};

/// Longer notes are cut: laying out megabytes would stall the window.
const NOTES_LIMIT: usize = 50_000;

/// What a dialog's button does.
#[derive(Clone, Copy)]
enum Act {
    Dismiss,
    Edit(EditScope),
    Delete(EditScope),
    Save,
    Discard,
}

/// Text with its https addresses, and only those, to press.
fn linked(t: &Theme, id: &'static str, text: &str) -> Vec<AnyElement> {
    let mut cut = text.len().min(NOTES_LIMIT);
    while !text.is_char_boundary(cut) {
        cut -= 1;
    }
    let style = HighlightStyle {
        color: Some(t.pri),
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut lines: Vec<AnyElement> = text[..cut]
        .lines()
        .enumerate()
        .map(|(ix, line)| {
            let ranges = links(line);
            let urls: Vec<String> = ranges.iter().map(|r| line[r.clone()].into()).collect();
            if urls.is_empty() {
                return div()
                    .min_h(px(22.))
                    .child(line.to_string())
                    .into_any_element();
            }
            // An address alone on its line can be reached with Tab too.
            if urls.len() == 1 && urls[0] == line.trim() {
                let url = urls[0].clone();
                return div()
                    .flex()
                    .child(
                        button(t, (id, ix), format!("Open {url}"))
                            .role(Role::Link)
                            .min_w_0()
                            .rounded(px(6.))
                            .text_color(t.pri)
                            .underline()
                            .child(url.clone())
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    )
                    .into_any_element();
            }
            let styled = StyledText::new(SharedString::from(line.to_string())).with_highlights(
                ranges
                    .iter()
                    .map(|r| (r.clone(), style))
                    .collect::<Vec<_>>(),
            );
            InteractiveText::new((id, ix), styled)
                .on_click(ranges, move |clicked, _, cx| {
                    if let Some(url) = urls.get(clicked) {
                        cx.open_url(url);
                    }
                })
                .into_any_element()
        })
        .collect();
    if cut < text.len() {
        lines.push(div().child("[The rest is not shown]").into_any_element());
    }
    lines
}

fn fact(t: &Theme, icon: &str, title: impl IntoElement, hint: impl Into<SharedString>) -> Div {
    let hint = hint.into();
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .px(px(16.))
        .py(px(10.))
        .child(disc(icon, t.pri, 40.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(SEMIBOLD).child(title))
                .when(!hint.is_empty(), |d| {
                    d.child(div().text_size(px(13.)).text_color(t.mut_).child(hint))
                }),
        )
}

fn section(t: &Theme, title: &'static str) -> Div {
    div()
        .px(px(6.))
        .pt(px(4.))
        .text_size(px(13.))
        .font_weight(SEMIBOLD)
        .text_color(t.mut_)
        .child(title)
}

fn person(who: &Person, word: &'static str, colour: Hsla) -> Div {
    let who = Address {
        name: who.name.clone(),
        email: who.email.clone(),
    };
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(16.))
        .py(px(7.))
        .child(avatar(&who, 34.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .font_weight(MEDIUM)
                .child(crate::format::name(&who).to_string()),
        )
        .child(tag(word, colour))
}

impl EventPane {
    pub(super) fn header(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let editing = self.editor.is_some();
        let title = match (editing, self.event) {
            (true, Some(_)) => "Edit event",
            (false, Some(_)) => "Event",
            _ => "New event",
        };
        let allowed = |f: fn(&bemail_engine::EventDetail) -> bool| {
            !editing && self.shown.as_ref().is_some_and(|s| f(&s.detail))
        };
        let small = |label: &'static str, name: Option<&str>| {
            pill(&t, label, label, name, Kind::Primary)
                .h(px(40.))
                .px(px(16.))
                .when(self.busy, |d| d.opacity(0.6))
        };
        bar(&t)
            .p(px(7.))
            .child(
                icon_button(&t, "event-close", "Close", "line-x", 40., t.bg, t.ink)
                    .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px(px(4.))
                    .truncate()
                    .text_size(px(17.))
                    .font_weight(SEMIBOLD)
                    .child(title),
            )
            .when(allowed(|d| d.deletable), |d| {
                d.child(
                    icon_button(&t, "event-delete", "Delete", "trash", 40., t.bg, t.ink).on_click(
                        cx.listener(|this, _, window, cx| {
                            if !this.busy {
                                this.ask(Dialog::Delete, window, cx);
                            }
                        }),
                    ),
                )
            })
            .when(allowed(|d| d.editable), |d| {
                d.child(
                    small("Edit", Some("compose"))
                        .on_click(cx.listener(|this, _, window, cx| this.edit(window, cx))),
                )
            })
            .when(editing, |d| {
                d.child(
                    small("Save", Some("line-check"))
                        .on_click(cx.listener(|this, _, window, cx| this.save(false, window, cx))),
                )
            })
    }

    pub(super) fn error_line(&self) -> Option<Stateful<Div>> {
        let t = self.theme;
        let error = self.error.clone()?;
        Some(
            div()
                .id("event-error")
                .role(Role::Alert)
                .aria_label(error.clone())
                .flex_none()
                .px(px(16.))
                .py(px(10.))
                .rounded(px(18.))
                .bg(t.err.opacity(0.14))
                .text_size(px(14.))
                .child(error),
        )
    }

    pub(super) fn details_view(&self, _: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        div()
            .id("event-details")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(12.))
            .children(
                self.shown
                    .as_ref()
                    .map(|shown| {
                        let detail = &shown.detail;
                        [
                            Some(self.title_card(shown)),
                            Some(self.facts(shown)),
                            (!detail.draft.notes.trim().is_empty()).then(|| section(&t, "Notes")),
                            (!detail.draft.notes.trim().is_empty()).then(|| {
                                card(&t)
                                    .flex_none()
                                    .p(px(16.))
                                    .text_size(px(14.))
                                    .line_height(px(22.))
                                    .children(linked(&t, "note-link", detail.draft.notes.trim()))
                            }),
                            self.people(shown).map(|_| section(&t, "People")),
                            self.people(shown),
                            (!detail.editable && !detail.read_only_reason.is_empty()).then(|| {
                                div()
                                    .px(px(8.))
                                    .text_size(px(13.))
                                    .text_color(t.mut_)
                                    .child(detail.read_only_reason.clone())
                            }),
                        ]
                    })
                    .into_iter()
                    .flatten()
                    .flatten(),
            )
    }

    fn title_card(&self, shown: &Shown) -> Div {
        let t = self.theme;
        let row = &shown.detail.row;
        let (first, second) = when_text(row, &self.zone, self.today);
        let states = [
            (row.cancelled, "Cancelled"),
            (row.tentative, "Tentative"),
            (row.pending, "Not yet sent"),
        ];
        let states: Vec<&str> = states
            .into_iter()
            .filter_map(|(on, word)| on.then_some(word))
            .collect();
        let title = match row.title.trim() {
            "" => "(no title)".to_string(),
            title => title.to_string(),
        };
        card(&t)
            .flex_none()
            .p(px(16.))
            .flex()
            .gap(px(14.))
            .child(
                div()
                    .w(px(5.))
                    .flex_none()
                    .rounded_full()
                    .bg(hex(shown.colour)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(21.))
                            .line_height(px(27.))
                            .font_weight(SEMIBOLD)
                            .when(row.cancelled, |d| d.line_through())
                            .child(title),
                    )
                    .child(div().pt(px(6.)).child(first))
                    .child(div().text_color(t.mut_).child(second))
                    .when(!states.is_empty(), |d| {
                        d.child(
                            div()
                                .pt(px(4.))
                                .text_size(px(13.))
                                .font_weight(SEMIBOLD)
                                .text_color(t.acc)
                                .child(states.join(" \u{b7} ")),
                        )
                    }),
            )
    }

    fn facts(&self, shown: &Shown) -> Div {
        let t = self.theme;
        let detail = &shown.detail;
        let mut rows = Vec::new();
        let place = detail.row.location.trim();
        if !place.is_empty() {
            let place = div().children(linked(&t, "place-link", place));
            rows.push(fact(&t, "globe", place, "Place"));
        }
        let mut reminders = detail.draft.reminders.clone();
        reminders.sort_unstable();
        for minutes in reminders {
            let label = reminder_label(minutes, detail.row.all_day);
            rows.push(fact(&t, "history", label, "Reminder"));
        }
        if !detail.repeat_text.is_empty() {
            let until = detail.draft.repeat.until;
            rows.push(fact(
                &t,
                "sync",
                detail.repeat_text.clone(),
                until.map_or_else(String::new, |d| format!("Until {}", full_date(to_date(d)))),
            ));
        }
        rows.push(fact(
            &t,
            "calendar",
            shown.calendar.clone(),
            shown.account.clone(),
        ));
        let count = rows.len();
        card(&t).flex_none().py(px(4.)).children(
            rows.into_iter()
                .enumerate()
                .flat_map(|(ix, row)| [Some(row), (ix + 1 < count).then(|| rule(&t))])
                .flatten(),
        )
    }

    fn people(&self, shown: &Shown) -> Option<Div> {
        let t = self.theme;
        let detail = &shown.detail;
        let organiser = detail.organiser.as_ref().filter(|o| {
            !detail
                .attendees
                .iter()
                .any(|a| a.person.email.eq_ignore_ascii_case(&o.email))
        });
        if organiser.is_none() && detail.attendees.is_empty() {
            return None;
        }
        let attendees = detail.attendees.iter().map(|a| {
            let (word, colour) = match a.answer {
                Answer::Accepted => ("Coming", t.good),
                Answer::Tentative => ("Maybe", t.acc),
                Answer::Declined => ("Declined", t.err),
                Answer::NeedsAction | Answer::Other => ("No answer", t.mut_),
            };
            person(&a.person, word, colour)
        });
        Some(
            card(&t)
                .flex_none()
                .py(px(8.))
                .children(organiser.map(|o| person(o, "Organiser", t.pri)))
                .children(attendees),
        )
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let leaving = self.leaving;
        self.dismiss(window, cx);
        match act {
            Act::Dismiss => {}
            Act::Edit(scope) => self.edit_scope(scope, window, cx),
            Act::Delete(scope) => self.delete(scope, cx),
            Act::Save => self.save(true, window, cx),
            Act::Discard => {
                self.leaving = leaving;
                self.leave_form(window, cx);
            }
        }
    }

    pub(super) fn dialog_view(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let t = self.theme;
        const BOTH: [(&str, EditScope); 2] = [
            ("Only this one", EditScope::This),
            ("All of them", EditScope::All),
        ];
        let (title, text, choices) = match self.dialog? {
            Dialog::EditScope => (
                "Change a repeating event",
                "",
                BOTH.map(|(label, scope)| (label, Kind::Tonal, Act::Edit(scope)))
                    .to_vec(),
            ),
            Dialog::Delete => {
                let ask = delete_question(&self.shown.as_ref()?.detail);
                let choices = if ask.one_or_all {
                    BOTH.map(|(label, scope)| (label, Kind::Danger, Act::Delete(scope)))
                        .to_vec()
                } else {
                    vec![("Delete", Kind::Danger, Act::Delete(EditScope::All))]
                };
                (ask.title, ask.text, choices)
            }
            Dialog::Notify => (
                "Save and tell them?",
                "The people invited get an email.",
                vec![("Save", Kind::Primary, Act::Save)],
            ),
            Dialog::Discard => (
                "Discard your changes?",
                "",
                vec![("Discard", Kind::Danger, Act::Discard)],
            ),
        };
        let cancel = if self.dialog == Some(Dialog::Discard) {
            "Keep editing"
        } else {
            "Cancel"
        };
        let stacked = choices.len() > 1;
        let buttons = div()
            .flex()
            .gap(px(10.))
            .map(|d| {
                if stacked {
                    d.flex_col()
                } else {
                    d.justify_end()
                }
            })
            .when(!stacked, |d| {
                d.child(
                    pill(&t, "event-dialog-cancel", cancel, None, Kind::Tonal).on_click(
                        cx.listener(|this, _, window, cx| this.act(Act::Dismiss, window, cx)),
                    ),
                )
            })
            .children(
                choices
                    .into_iter()
                    .enumerate()
                    .map(|(ix, (label, kind, act))| {
                        pill(&t, ("event-dialog", ix), label, None, kind).on_click(
                            cx.listener(move |this, _, window, cx| this.act(act, window, cx)),
                        )
                    }),
            )
            .when(stacked, |d| {
                d.child(
                    pill(&t, "event-dialog-cancel", cancel, None, Kind::Outline).on_click(
                        cx.listener(|this, _, window, cx| this.act(Act::Dismiss, window, cx)),
                    ),
                )
            });
        let dialog = card(&t)
            .id("event-dialog-card")
            .role(Role::AlertDialog)
            .aria_label(title)
            .w(px(400.))
            .max_w_full()
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .shadow(t.lift())
            .child(div().text_size(px(20.)).font_weight(SEMIBOLD).child(title))
            .when(!text.is_empty(), |d| {
                d.child(div().text_color(t.mut_).child(text))
            })
            .child(buttons)
            .focus_trap("event-dialog-trap", &self.dialog_focus);
        let viewport = window.viewport_size();
        // Over the whole window, not only the pane.
        Some(
            deferred(
                anchored().position(point(px(0.), px(0.))).child(
                    div()
                        .w(viewport.width)
                        .h(viewport.height)
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(black().opacity(0.45))
                        .text_color(t.ink)
                        .text_size(px(15.))
                        .font_family(crate::FONT)
                        .child(dialog),
                ),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }
}
