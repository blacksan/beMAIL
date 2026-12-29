//! The month: a big grid with titles in its day cells, and a small one with dots.

use bemail_engine::Occurrence;
use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, Context, Div, Role, Stateful, Window, div, px, relative};
use jiff::civil::Date;

use super::CalendarScreen;
use crate::calendar_view::{self as view, Bar, Loaded, plus, same_month};
use crate::theme::hex;
use crate::ui::widgets::{MEDIUM, SEMIBOLD, card};

/// A line of a day cell, with the space under it, and where the first one is.
const LINE: f32 = 22.;
const FIRST_LINE: f32 = 34.;

impl CalendarScreen {
    /// What a day is called by assistive technology.
    pub(super) fn day_label(&self, day: Date, loaded: &Loaded) -> String {
        let mut label = view::full_date(day);
        if day == self.today {
            label += ", today";
        }
        match loaded.on(day).len() {
            0 => {}
            1 => label += ", 1 event",
            n => label += &format!(", {n} events"),
        }
        label
    }

    /// A click goes to the day, a double click starts an event on it.
    pub(super) fn day_click(
        &self,
        day: Date,
        cx: &Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let this = cx.weak_entity();
        move |event, window, cx| {
            this.update(cx, |this, cx| {
                if event.click_count() == 2 {
                    this.new_event(day, window, cx);
                } else {
                    this.choose(day, window, cx);
                }
            })
            .ok();
        }
    }

    /// The names of the week's days above a grid.
    fn weekday_names(&self, format: &str) -> Div {
        let t = self.theme;
        let start = view::week_start(self.chosen, self.first);
        div().flex().flex_none().children((0..7).map(|ix| {
            let name = plus(start, ix).strftime(format).to_string();
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .justify_center()
                .text_size(px(12.))
                .font_weight(SEMIBOLD)
                .text_color(t.mut_)
                .child(name)
        }))
    }

    /// The number of a day in its circle: filled when chosen, ringed today.
    pub(super) fn day_number(&self, day: Date, dim: bool) -> Div {
        let t = self.theme;
        let (chosen, today) = (day == self.chosen, day == self.today);
        div()
            .h(px(26.))
            .min_w(px(26.))
            .px(px(4.))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(if today && !chosen {
                t.pri
            } else {
                gpui_kit::transparent_black()
            })
            .text_size(px(14.))
            .font_weight(if chosen || today { SEMIBOLD } else { MEDIUM })
            .text_color(match () {
                _ if chosen => t.onsel,
                _ if today => t.pri,
                _ if dim => t.mut_.opacity(0.6),
                _ => t.ink,
            })
            .when(chosen, |d| d.bg(t.sel))
            .child(day.day().to_string())
    }

    /// An event as a coloured block with its words.
    pub(super) fn chip(
        &self,
        id: (&'static str, usize),
        loaded: &Loaded,
        o: &Occurrence,
        ends: (bool, bool),
        words: Div,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let colour = hex(loaded.colour(o));
        // Opaque, as the lines of the grid run under it.
        let fill = |strength: f32| t.s1.blend(colour.opacity(strength));
        let (rest, hover) = if t.dark { (0.3, 0.42) } else { (0.2, 0.32) };
        let (event, occurrence) = (o.event, o.occurrence);
        let showing = (self.pane.as_ref()).is_some_and(|p| p.showing == Some((event, occurrence)));
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(view::brief(o, &self.zone))
            .occlude()
            .cursor_pointer()
            .overflow_hidden()
            .flex()
            .bg(fill(rest))
            .hover(|s| s.bg(fill(hover)))
            .focus_visible(|s| s.border_color(t.ink))
            .when(ends.0, |d| d.rounded_l(px(6.)))
            .when(ends.1, |d| d.rounded_r(px(6.)))
            .border_1()
            .border_color(if showing { t.ink } else { fill(rest) })
            .when(ends.0, |d| d.child(div().w(px(4.)).flex_none().bg(colour)))
            .text_size(px(12.))
            .font_weight(MEDIUM)
            .text_color(t.ink)
            .when(o.tentative, |d| d.italic())
            .when(o.cancelled, |d| d.line_through().text_color(t.mut_))
            .child(words.flex_1().min_w_0().px(px(5.)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.go(super::Next::Show(event, occurrence), window, cx)
            }))
    }

    /// Puts an event over its days, `top` pixels down.
    pub(super) fn bar_chip(
        &self,
        id: &'static str,
        loaded: &Loaded,
        bar: &Bar,
        top: f32,
        tab: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let o = &loaded.occurrences[bar.occurrence];
        let sevenths = |n: usize| relative(n as f32 / 7.);
        let words = div().truncate().child(view::brief(o, &self.zone));
        let ends = (bar.starts, bar.ends);
        div()
            .absolute()
            .top(px(top + bar.lane as f32 * LINE))
            .left(sevenths(bar.first))
            .w(sevenths(bar.last + 1 - bar.first))
            .h(px(LINE - 2.))
            .when(bar.starts, |d| d.pl(px(3.)))
            .when(bar.ends, |d| d.pr(px(2.)))
            .child(
                self.chip((id, bar.occurrence), loaded, o, ends, words, cx)
                    .size_full()
                    .when(tab, |d| d.tab_index(0)),
            )
    }

    pub(super) fn more(
        &self,
        id: &'static str,
        day: Date,
        hidden: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let ordinal = day.day_of_year() as usize;
        div()
            .id((id, ordinal))
            .role(Role::Button)
            .aria_label(format!("{hidden} more on {}", view::full_date(day)))
            .occlude()
            .cursor_pointer()
            .absolute()
            .h(px(LINE - 2.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .text_size(px(12.))
            .font_weight(SEMIBOLD)
            .text_color(t.mut_)
            .hover(|s| s.bg(t.tonal))
            .child(format!("+{hidden} more"))
            .on_click(cx.listener(move |this, _, window, cx| this.choose(day, window, cx)))
    }

    pub(super) fn month_grid(&self, loaded: &Loaded, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let weeks = view::month_weeks(self.chosen, self.first);
        let height = f32::from(self.grid.height) / weeks.len() as f32;
        let lines = (((height - FIRST_LINE - 2.) / LINE).floor()).clamp(1., 30.) as usize;
        let rows: Vec<_> = weeks
            .iter()
            .map(|start| self.week_row(*start, lines, loaded, cx))
            .collect();
        card(&t)
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(self.weekday_names("%a").pt(px(10.)).pb(px(8.)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(self.measure(cx, |this, size| {
                        std::mem::replace(&mut this.grid, size) != size
                    }))
                    .children(rows),
            )
    }

    fn week_row(
        &self,
        start: Date,
        lines: usize,
        loaded: &Loaded,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let bars = view::bars(&loaded.occurrences, start, lines, |_| true);
        let outside = |day: Date| !same_month(day, self.chosen);
        let cells: Vec<_> = (0..7usize)
            .map(|ix| {
                let day = plus(start, ix as i64);
                div()
                    .id(("calendar-day", ix))
                    .role(Role::GridCell)
                    .aria_label(self.day_label(day, loaded))
                    .aria_selected(day == self.chosen)
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pt(px(4.))
                    .flex()
                    .justify_center()
                    .items_start()
                    .when(ix > 0, |d| d.border_l_1().border_color(t.out))
                    .when(day == self.chosen, |d| d.bg(t.pri.opacity(0.08)))
                    .hover(|s| s.bg(t.pri.opacity(0.05)))
                    .child(self.day_number(day, outside(day)))
                    .on_click(self.day_click(day, cx))
            })
            .collect();
        let chips: Vec<_> = bars
            .shown
            .iter()
            .map(|bar| {
                let dim = (bar.first..=bar.last).all(|ix| outside(plus(start, ix as i64)));
                self.bar_chip("calendar-chip", loaded, bar, FIRST_LINE, false, cx)
                    .when(dim, |d| d.opacity(0.5))
            })
            .collect();
        let more: Vec<_> = (bars.hidden.iter().enumerate())
            .filter(|(_, hidden)| **hidden > 0)
            .map(|(ix, hidden)| {
                self.more("calendar-more", plus(start, ix as i64), *hidden, cx)
                    .top(px(FIRST_LINE + (lines - 1) as f32 * LINE))
                    .left(relative(ix as f32 / 7.))
            })
            .collect();
        div()
            // Ids are per week.
            .id(("calendar-week-row", start.day_of_year() as usize))
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .border_t_1()
            .border_color(t.out)
            .child(div().absolute().inset_0().flex().children(cells))
            .children(chips)
            .children(more)
    }

    /// For narrow windows: the month, or only the chosen week, with dots for events.
    pub(super) fn small_grid(&self, loaded: &Loaded, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let weeks = if self.week {
            vec![view::week_start(self.chosen, self.first)]
        } else {
            view::month_weeks(self.chosen, self.first)
        };
        let mut rows = Vec::new();
        for start in weeks {
            let days: Vec<_> = (0..7)
                .map(|ix| {
                    let day = plus(start, ix);
                    let chosen = day == self.chosen;
                    let outside = !same_month(day, self.chosen);
                    let dots = if outside {
                        Vec::new()
                    } else {
                        loaded.dots(day)
                    };
                    let cell =
                        div()
                            .id(("calendar-small-day", day.day_of_year() as usize))
                            .role(Role::GridCell)
                            .aria_label(self.day_label(day, loaded))
                            .aria_selected(chosen)
                            .cursor_pointer()
                            .w(px(46.))
                            .h(px(44.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(3.))
                            .rounded(px(15.))
                            .border_1()
                            .border_color(if day == self.today && !chosen {
                                t.pri
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .map(|d| match () {
                                _ if chosen => d.bg(t.sel).text_color(t.onsel),
                                _ if outside => d.text_color(t.mut_.opacity(0.6)),
                                _ if day == self.today => d.text_color(t.pri),
                                _ => d.text_color(t.ink),
                            })
                            .when(!chosen, |d| d.hover(|s| s.bg(t.tonal)))
                            .text_size(px(15.))
                            .line_height(px(18.))
                            .font_weight(if chosen || day == self.today {
                                SEMIBOLD
                            } else {
                                MEDIUM
                            })
                            .child(day.day().to_string())
                            .child(div().h(px(5.)).flex().gap(px(2.)).children(
                                dots.into_iter().map(|colour| {
                                    div().size(px(5.)).rounded_full().bg(if chosen {
                                        t.onsel
                                    } else {
                                        hex(colour)
                                    })
                                }),
                            ))
                            .on_click(self.day_click(day, cx));
                    div().flex_1().flex().justify_center().child(cell)
                })
                .collect();
            rows.push(div().flex().children(days));
        }
        card(&t)
            .flex_none()
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(self.weekday_names("%a").pb(px(4.)))
            .children(rows)
    }
}
