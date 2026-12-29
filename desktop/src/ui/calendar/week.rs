//! A week with its hours. What takes whole days is above them.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Role, div, point, px, relative};

use super::CalendarScreen;
use crate::calendar_view::{self as view, Loaded, plus};
use crate::ui::widgets::{SEMIBOLD, card};

const HOUR: f32 = 48.;
/// The column of the hours' names.
const NAMES: f32 = 56.;
/// The lines of whole-day events, as in the month's cells.
const LINE: f32 = 22.;
const MOST_LINES: usize = 4;

impl CalendarScreen {
    /// To the first event of the week, or eight in the morning if that is earlier.
    pub(super) fn scroll_to_morning(&self, loaded: Option<&Loaded>) {
        let start = view::week_start(self.chosen, self.first);
        let earliest = loaded
            .into_iter()
            .flat_map(|loaded| {
                (0..7).flat_map(|ix| view::slots(loaded, plus(start, ix), &self.zone))
            })
            .map(|slot| slot.from)
            .min()
            .unwrap_or(24 * 60)
            .min(8 * 60);
        let top = (earliest as f32 / 60. - 0.5).max(0.) * HOUR;
        self.hours.set_offset(point(px(0.), px(-top)));
    }

    pub(super) fn week_view(&self, loaded: &Loaded, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let start = view::week_start(self.chosen, self.first);
        let days: Vec<_> = (0..7).map(|ix| plus(start, ix)).collect();
        let names = || div().w(px(NAMES)).flex_none();
        let line = |d: Div, ix: usize| d.when(ix > 0, |d| d.border_l_1().border_color(t.out));

        let heads = days.iter().enumerate().map(|(ix, day)| {
            div()
                .id(("calendar-week-day", ix))
                .role(Role::GridCell)
                .aria_label(self.day_label(*day, loaded))
                .aria_selected(*day == self.chosen)
                .cursor_pointer()
                .flex_1()
                .min_w_0()
                .py(px(8.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .hover(|s| s.bg(t.pri.opacity(0.05)))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(SEMIBOLD)
                        .text_color(t.mut_)
                        .child(day.strftime("%a").to_string()),
                )
                .child(self.day_number(*day, false))
                .on_click(self.day_click(*day, cx))
        });
        let heads: Vec<_> = heads.collect();

        let bars = view::bars(&loaded.occurrences, start, MOST_LINES, view::above_hours);
        let crowded = bars.hidden.iter().any(|n| *n > 0);
        let used = bars.shown.iter().map(|b| b.lane + 1).max().unwrap_or(0);
        let lines = if crowded { MOST_LINES } else { used };
        let chips: Vec<_> = (bars.shown.iter())
            .map(|bar| self.bar_chip("calendar-whole", loaded, bar, 2., true, cx))
            .collect();
        let more: Vec<_> = (bars.hidden.iter().enumerate())
            .filter(|(_, hidden)| **hidden > 0)
            .map(|(ix, hidden)| {
                self.more("calendar-whole-more", days[ix], *hidden, cx)
                    .top(px(2. + (MOST_LINES - 1) as f32 * LINE))
                    .left(relative(ix as f32 / 7.))
            })
            .collect();
        let whole = (lines > 0).then(|| {
            div()
                .flex()
                .flex_none()
                .border_t_1()
                .border_color(t.out)
                .child(
                    names()
                        .pt(px(5.))
                        .pr(px(8.))
                        .flex()
                        .justify_end()
                        .text_size(px(11.))
                        .text_color(t.mut_)
                        .child("All day"),
                )
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .h(px(lines as f32 * LINE + 4.))
                        .children(chips)
                        .children(more),
                )
        });

        let minute = |m: u32| px(m as f32 * HOUR / 60.);
        let now = view::minute_of_day(self.now, &self.zone);
        let columns: Vec<_> = days
            .iter()
            .enumerate()
            .map(|(ix, day)| {
                let slots: Vec<_> = view::slots(loaded, *day, &self.zone)
                    .into_iter()
                    .map(|slot| {
                        let o = &loaded.occurrences[slot.occurrence];
                        let share = 1. / slot.columns as f32;
                        let title = view::title(o).to_string();
                        // Where it stands says when it is; there is room for that in words
                        // too if it lasts.
                        let words = if slot.to - slot.from < 60 {
                            div().truncate().child(title)
                        } else {
                            let time = crate::format::clock(o.start, &self.zone);
                            div()
                                .py(px(2.))
                                .child(
                                    div()
                                        .line_height(px(15.))
                                        // Beside another there is no width to wrap words in.
                                        .when(slot.columns > 1, |d| d.truncate())
                                        .child(title),
                                )
                                .child(div().text_size(px(11.)).text_color(t.mut_).child(time))
                        };
                        let id = ("calendar-slot", slot.occurrence);
                        div()
                            .absolute()
                            .top(minute(slot.from) + px(1.))
                            .h(minute(slot.to - slot.from) - px(1.))
                            .left(relative(slot.column as f32 * share))
                            .w(relative(share))
                            .pl(px(2.))
                            .pr(px(1.))
                            .child(
                                self.chip(id, loaded, o, (true, true), words, cx)
                                    .size_full()
                                    .tab_index(0),
                            )
                    })
                    .collect();
                line(div(), ix)
                    // An event over midnight is in two columns.
                    .id(("calendar-column", ix))
                    .flex_1()
                    .min_w_0()
                    .relative()
                    .child(
                        div()
                            .id(("calendar-hours-of", ix))
                            .absolute()
                            .inset_0()
                            .when(*day == self.chosen, |d| d.bg(t.pri.opacity(0.06)))
                            .on_click(self.day_click(*day, cx)),
                    )
                    .children(slots)
                    .when(*day == self.today, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(minute(now) - px(1.))
                                .left_0()
                                .w_full()
                                .h(px(2.))
                                .bg(t.err),
                        )
                    })
            })
            .collect();
        let hours = div()
            .id("calendar-hours")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.hours)
            .border_t_1()
            .border_color(t.out)
            .child(
                div()
                    .relative()
                    .h(px(24. * HOUR))
                    .flex()
                    .children((1..24).map(|hour| {
                        div()
                            .absolute()
                            .top(px(hour as f32 * HOUR))
                            .left(px(NAMES))
                            .right_0()
                            .h(px(1.))
                            .bg(t.out)
                    }))
                    .child(names().relative().children((1..24).map(|hour| {
                        div()
                            .absolute()
                            .top(px(hour as f32 * HOUR - 8.))
                            .right(px(8.))
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(t.mut_)
                            .child(format!("{hour:02}:00"))
                    })))
                    .children(columns),
            );

        card(&t)
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(div().flex().flex_none().child(names()).children(heads))
            .children(whole)
            .child(hours)
    }
}
