//! The agenda beside or under the grid, the notices above it, and what is shown while
//! there is no calendar.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Role, Stateful, div, px};
use jiff::civil::Date;

use super::{Ask, CalendarScreen, CalendarScreenEvent, Next};
use crate::calendar_view::{self as view, Content, Loaded};
use crate::icons::icon;
use crate::theme::hex;
use crate::ui::widgets::{Kind, SEMIBOLD, button, card, disc, icon_button, pill, rule};

impl CalendarScreen {
    pub(super) fn agenda(
        &self,
        loaded: &Loaded,
        with_grid: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let days: Vec<_> = loaded
            .agenda(self.chosen, self.span)
            .into_iter()
            .map(|(day, list)| self.agenda_day(day, list, loaded, cx))
            .collect();
        div()
            .id("calendar-agenda")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.agenda)
            .flex()
            .flex_col()
            .gap(px(10.))
            .when(with_grid, |d| d.child(self.small_grid(loaded, cx)))
            .children(self.notices(loaded, cx))
            .children(days)
            .when(self.span < view::MAX_SPAN, |d| {
                d.child(
                    div().flex().flex_none().justify_center().py(px(6.)).child(
                        button(&t, "calendar-later", "Show later events")
                            .h(px(36.))
                            .px(px(16.))
                            .flex()
                            .items_center()
                            .rounded_full()
                            .text_size(px(13.))
                            .font_weight(SEMIBOLD)
                            .text_color(t.mut_)
                            .hover(|s| s.bg(t.tonal))
                            .child("Show later events")
                            .on_click(cx.listener(|this, _, _, cx| this.show_later(cx))),
                    ),
                )
            })
    }

    fn agenda_day(
        &self,
        day: Date,
        list: &[usize],
        loaded: &Loaded,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let heading = view::day_heading(day, self.today);
        let mut rows = card(&t).overflow_hidden();
        for (ix, o) in list.iter().map(|ix| &loaded.occurrences[*ix]).enumerate() {
            let (from, to) = view::time_lines(o, day, &self.zone);
            let under = view::subtitle(o, loaded.calendar(o));
            let (event, occurrence) = (o.event, o.occurrence);
            let label = format!("{from} {to}, {}, {under}", view::title(o));
            let row = button(&t, ("calendar-agenda-row", ix), label)
                .px(px(16.))
                .py(px(11.))
                .flex()
                .gap(px(12.))
                .rounded(px(22.))
                .hover(|s| s.bg(t.tonal))
                .child(
                    div()
                        .w(px(42.))
                        .flex_none()
                        .text_size(px(13.))
                        .child(div().font_weight(SEMIBOLD).child(from))
                        .child(div().text_color(t.mut_).child(to)),
                )
                .child(
                    div()
                        .w(px(4.))
                        .flex_none()
                        .rounded_full()
                        .bg(hex(loaded.colour(o))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(SEMIBOLD)
                                .when(o.cancelled, |d| d.line_through())
                                .child(view::title(o).to_string()),
                        )
                        .when(!under.is_empty(), |d| {
                            d.child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(t.mut_)
                                    .child(under.clone()),
                            )
                        }),
                )
                .when(o.repeating, |d| d.child(icon("sync", 17., t.mut_)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.go(Next::Show(event, occurrence), window, cx)
                }));
            rows = rows.when(ix > 0, |d| d.child(rule(&t))).child(row);
        }
        if list.is_empty() {
            rows = rows.child(
                div()
                    .px(px(16.))
                    .py(px(12.))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .text_size(px(14.))
                    .text_color(t.mut_)
                    .child("No events")
                    .when(loaded.can_create(), |d| {
                        d.child(
                            pill(
                                &t,
                                "calendar-new-here",
                                "New event",
                                Some("add"),
                                Kind::Tonal,
                            )
                            .h(px(38.))
                            .text_size(px(14.))
                            .on_click(cx.listener(
                                move |this, _, window, cx| this.new_event(day, window, cx),
                            )),
                        )
                    }),
            );
        }
        div()
            // The rows' ids are per day.
            .id((
                "calendar-agenda-day",
                (day.year() as usize) * 1000 + day.day_of_year() as usize,
            ))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .id("calendar-agenda-heading")
                    .role(Role::Heading)
                    .aria_label(heading.clone())
                    .px(px(6.))
                    .text_size(px(13.))
                    .font_weight(SEMIBOLD)
                    .text_color(t.mut_)
                    .child(heading),
            )
            .child(rows)
    }

    /// Changes the server did not take, and accounts that need something.
    pub(super) fn notices(&self, loaded: &Loaded, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let t = self.theme;
        let line = |id: (&'static str, usize), icon, colour, title: String, text: String| {
            card(&t).flex_none().overflow_hidden().id(id).map(|d| {
                let row = button(&t, "notice", title.clone())
                    .aria_description(text.clone())
                    .px(px(14.))
                    .py(px(11.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded(px(22.))
                    .hover(|s| s.bg(t.tonal))
                    .child(disc(icon, colour, 38.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(15.)).font_weight(SEMIBOLD).child(title))
                            .child(div().text_size(px(13.)).text_color(t.mut_).child(text)),
                    );
                (d, row)
            })
        };
        let mut lines = Vec::new();
        if let Some(conflict) = loaded.conflicts.first() {
            let title = match loaded.conflicts.len() {
                1 => "1 change was not saved".into(),
                n => format!("{n} changes were not saved"),
            };
            let text = "The event had also changed on the server. Choose which to keep.".into();
            let conflict = conflict.clone();
            let (d, row) = line(("calendar-conflicts", 0), "about", t.err, title, text);
            lines.push(
                d.child(row.on_click(cx.listener(move |this, _, window, cx| {
                    this.ask(Ask::Conflict(conflict.clone()), window, cx)
                }))),
            );
        }
        for notice in view::notices(&loaded.statuses) {
            let (icon, colour, event) = if notice.needs_password {
                let event = CalendarScreenEvent::UpdatePassword(notice.account);
                ("lock", t.err, event)
            } else {
                ("cloud", t.pri, CalendarScreenEvent::Calendars)
            };
            let id = ("calendar-notice", notice.account as usize);
            let (d, row) = line(id, icon, colour, notice.title, notice.text);
            lines.push(
                d.child(row.on_click(cx.listener(move |_, _, _, cx| cx.emit(event.clone())))),
            );
        }
        lines
    }

    /// Something that went wrong here, until dismissed.
    pub(super) fn error_line(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let t = self.theme;
        let error = self.error.clone()?;
        Some(
            div()
                .id("calendar-error")
                .role(Role::Status)
                .aria_label(error.clone())
                .flex_none()
                .flex()
                .items_center()
                .gap(px(12.))
                .pl(px(20.))
                .pr(px(8.))
                .py(px(6.))
                .rounded(px(24.))
                .bg(t.err.opacity(0.14))
                .text_size(px(14.))
                .child(div().flex_1().min_w_0().child(error))
                .child(
                    icon_button(
                        &t,
                        "calendar-error-close",
                        "Dismiss",
                        "line-x",
                        32.,
                        gpui_kit::transparent_black(),
                        t.ink,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.error = None;
                        cx.notify();
                    })),
                ),
        )
    }

    /// When there is no calendar to show: what is wrong, and what can be done about it.
    pub(super) fn no_calendar(&self, content: Content, cx: &mut Context<Self>) -> Div {
        #[derive(Clone)]
        enum Do {
            Look,
            Tell(CalendarScreenEvent),
        }
        let calendars = || Do::Tell(CalendarScreenEvent::Calendars);
        let on_server = "beMAIL looks for a calendar on the mail server.";
        let (title, text, buttons): (_, String, Vec<(&'static str, Do)>) = match content {
            Content::Events => return div(),
            Content::Looking => ("Looking for your calendar", on_server.into(), vec![]),
            Content::NoneFound => (
                "No calendar found",
                on_server.into(),
                vec![("Look again", Do::Look), ("Enter its address", calendars())],
            ),
            Content::TurnedOff => (
                "The calendar is off",
                "Turn it on for an account under Calendars.".into(),
                vec![("Calendars", calendars())],
            ),
            Content::Offline => (
                "Offline",
                "The server can't be reached. beMAIL will look for your calendar again.".into(),
                vec![("Try again", Do::Look)],
            ),
            Content::NeedsPassword(account) => (
                "Password needed",
                "The calendar did not accept the account's password.".into(),
                vec![
                    (
                        "Update the password",
                        Do::Tell(CalendarScreenEvent::UpdatePassword(account)),
                    ),
                    ("Look again", Do::Look),
                ],
            ),
            Content::Failed(text) => (
                "The calendar could not be read",
                text,
                vec![("Try again", Do::Look), ("Calendars", calendars())],
            ),
        };
        let t = self.theme;
        let buttons: Vec<_> = buttons
            .into_iter()
            .enumerate()
            .map(|(ix, (label, what))| {
                let kind = if ix == 0 { Kind::Primary } else { Kind::Tonal };
                pill(&t, ("calendar-help", ix), label, None, kind).on_click(cx.listener(
                    move |this, _, _, cx| match what.clone() {
                        Do::Look => this.check(cx),
                        Do::Tell(event) => cx.emit(event),
                    },
                ))
            })
            .collect();
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                card(&t)
                    .w(px(460.))
                    .max_w_full()
                    .p(px(32.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .text_center()
                    .child(disc("calendar", t.pri, 72.))
                    .child(
                        div()
                            .id("calendar-none")
                            .role(Role::Status)
                            .aria_label(format!("{title}. {text}"))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(6.))
                            .child(div().text_size(px(22.)).font_weight(SEMIBOLD).child(title))
                            .child(div().text_size(px(15.)).text_color(t.mut_).child(text)),
                    )
                    .when(!buttons.is_empty(), |d| {
                        d.child(
                            div()
                                .pt(px(8.))
                                .flex()
                                .flex_wrap()
                                .justify_center()
                                .gap(px(10.))
                                .children(buttons),
                        )
                    }),
            )
    }
}
