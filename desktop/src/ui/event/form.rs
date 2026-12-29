//! The form for a new or existing event. Dates and times are typed, stepped with the arrow
//! keys or picked from a small month; each takes effect when its field is left.

use bemail_engine::{CalendarId, EditScope, RepeatKind};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, Focusable as _, MouseButton, Role, SharedString,
    Stateful, Subscription, Window, anchored, deferred, div, px,
};
use jiff::civil::Date;

use super::{
    DayAfter, DayBefore, EventPane, MonthAfter, MonthBefore, NextControl, PickDay, PreviousControl,
    StepDown, StepUp, WeekAfter, WeekBefore,
};
use crate::eventform::{
    Form, Problems, date_text, long_day, month_grid, parse_date, parse_interval, parse_time,
    plus_days, plus_months, reminder_choices, stepped, time_text,
};
use crate::icons::icon;
use crate::theme::{Theme, hex};
use crate::ui::widgets::{MEDIUM, SEMIBOLD, button, card, chip, icon_button, ring, rule, switch};

/// Minutes an arrow key moves a time by.
const STEP: i64 = 15;

/// The fields that are read from what is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Typed {
    StartDay,
    StartTime,
    EndDay,
    EndTime,
    Every,
    Until,
}

impl Typed {
    const ALL: [Self; 6] = [
        Self::StartDay,
        Self::StartTime,
        Self::EndDay,
        Self::EndTime,
        Self::Every,
        Self::Until,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::StartDay => "Starts on",
            Self::StartTime => "Starts at",
            Self::EndDay => "Ends on",
            Self::EndTime => "Ends at",
            Self::Every => "Every",
            Self::Until => "Until",
        }
    }

    /// Whether the field is on screen, and so counts.
    fn used(self, form: &Form, only_this: bool) -> bool {
        let repeats = !only_this && !matches!(form.kind, RepeatKind::Never | RepeatKind::Custom);
        match self {
            Self::StartDay | Self::EndDay => true,
            Self::StartTime | Self::EndTime => !form.all_day,
            Self::Every => repeats,
            Self::Until => repeats && form.until.is_some(),
        }
    }

    fn day(self, form: &Form) -> Date {
        match self {
            Self::EndDay | Self::EndTime => form.end.date(),
            Self::Until => form.until.unwrap_or_else(|| form.start.date()),
            _ => form.start.date(),
        }
    }

    fn text(self, form: &Form) -> String {
        match self {
            Self::StartDay | Self::EndDay | Self::Until => date_text(self.day(form)),
            Self::StartTime => time_text(form.start),
            Self::EndTime => time_text(form.end),
            Self::Every => form.interval.to_string(),
        }
    }

    fn set_day(self, form: &mut Form, day: Date) {
        match self {
            Self::StartDay => form.set_start(day.to_datetime(form.start.time())),
            Self::EndDay => form.set_end(day.to_datetime(form.end.time())),
            Self::Until => form.until = Some(day),
            _ => {}
        }
    }

    /// Takes what was typed, or says what is wrong with it.
    fn read(self, form: &mut Form, text: &str) -> Result<(), &'static str> {
        match self {
            Self::StartDay | Self::EndDay | Self::Until => {
                let day = parse_date(text, self.day(form)).ok_or("Enter a date, as 6 Jan 2027")?;
                self.set_day(form, day);
            }
            Self::StartTime | Self::EndTime => {
                let time = parse_time(text).ok_or("Enter a time, as 08:30")?;
                if self == Self::StartTime {
                    form.set_start(form.start.date().to_datetime(time));
                } else {
                    form.set_end(form.end.date().to_datetime(time));
                }
            }
            Self::Every => {
                form.interval = parse_interval(text).ok_or("Enter a number from 1 to 1000")?;
            }
        }
        Ok(())
    }

    fn step(self, form: &mut Form, up: bool) {
        let by = if up { 1 } else { -1 };
        match self {
            Self::StartDay => self.set_day(form, plus_days(form.start.date(), by)),
            Self::StartTime => form.set_start(stepped(form.start, by * STEP)),
            Self::EndDay => {
                form.step_end(plus_days(form.end.date(), by).to_datetime(form.end.time()));
            }
            Self::EndTime => form.step_end(stepped(form.end, by * STEP)),
            Self::Every => {
                form.interval = form
                    .interval
                    .saturating_add_signed(by as i32)
                    .clamp(1, crate::eventform::MAX_INTERVAL);
            }
            Self::Until => {
                form.until = form
                    .until
                    .map(|day| plus_days(day, by).max(form.start.date()));
            }
        }
    }
}

/// A text field and what the form last put in it: a field that still holds that was not
/// touched, whatever the field itself made of the text.
pub(super) struct Field<S> {
    pub input: Entity<S>,
    shown: SharedString,
}

/// The small month under a date field.
pub(super) struct Picker {
    field: Typed,
    /// The highlighted day; its month is the one shown.
    day: Date,
}

pub(super) struct Editor {
    pub form: Form,
    original: Form,
    pub scope: EditScope,
    title: Field<InputState>,
    location: Field<InputState>,
    pub notes: Field<TextareaState>,
    /// In the order of [`Typed::ALL`].
    typed: Vec<Field<InputState>>,
    typed_errors: [Option<&'static str>; Typed::ALL.len()],
    /// From the last try to save.
    pub problems: Problems,
    pub picker: Option<Picker>,
    choosing_calendar: bool,
    _subscriptions: Vec<Subscription>,
}

impl Editor {
    /// The form with the free texts as typed.
    fn current(&self, cx: &App) -> Form {
        let mut form = self.form.clone();
        let title = self.title.input.read(cx).value();
        if title != self.title.shown {
            form.title = title.to_string();
        }
        let location = self.location.input.read(cx).value();
        if location != self.location.shown {
            form.location = location.to_string();
        }
        let notes = self.notes.input.read(cx).value();
        if notes != self.notes.shown {
            form.notes = notes.to_string();
        }
        form
    }

    #[cfg(test)]
    pub fn input(&self, field: Typed) -> Entity<InputState> {
        self.typed[field as usize].input.clone()
    }

    fn only_this(&self) -> bool {
        self.scope == EditScope::This
    }

    fn touched(&self, field: Typed, cx: &App) -> bool {
        let state = &self.typed[field as usize];
        state.input.read(cx).value() != state.shown
    }

    pub fn changed(&self, cx: &App) -> bool {
        self.current(cx) != self.original
            || Typed::ALL
                .into_iter()
                .any(|f| f.used(&self.form, self.only_this()) && self.touched(f, cx))
    }

    /// Reads one field if it was typed in. `false` if it makes no sense; then it stays as it
    /// is, with the reason under it.
    fn commit(&mut self, field: Typed, cx: &App) -> bool {
        if !self.touched(field, cx) || !field.used(&self.form, self.only_this()) {
            self.typed_errors[field as usize] = None;
            return true;
        }
        let text = self.typed[field as usize].input.read(cx).value();
        let result = field.read(&mut self.form, &text);
        self.typed_errors[field as usize] = result.err();
        if result.is_ok() {
            // Written afresh, even if it comes to the same.
            self.typed[field as usize].shown = text;
            self.problems.end = None;
            self.problems.until = None;
        }
        result.is_ok()
    }

    fn commit_all(&mut self, cx: &App) -> bool {
        // Not `all`, which would stop at the first.
        Typed::ALL
            .into_iter()
            .filter(|field| !self.commit(*field, cx))
            .count()
            == 0
    }

    /// Writes the form's dates, times and numbers into their fields, except where something
    /// typed is still to be read.
    fn refill(&mut self, window: &mut Window, cx: &mut App) {
        for field in Typed::ALL {
            if self.touched(field, cx) {
                continue;
            }
            let text = field.text(&self.form);
            let state = &mut self.typed[field as usize];
            if state.shown != text {
                state.input.update(cx, |input, cx| {
                    input.set_value(text, window, cx);
                });
                state.shown = state.input.read(cx).value();
            }
        }
    }

    /// Whether the form can be saved; if not, it says why at the fields and goes to the first.
    pub fn check(&mut self, writable: &[CalendarId], window: &mut Window, cx: &mut App) -> bool {
        self.picker = None;
        let read = self.commit_all(cx);
        self.refill(window, cx);
        self.form = self.current(cx);
        self.title.shown = self.title.input.read(cx).value();
        self.location.shown = self.location.input.read(cx).value();
        self.notes.shown = self.notes.input.read(cx).value();
        self.problems = self.form.problems(writable);
        if self.only_this() {
            self.problems.until = None;
        }
        if self.problems.title.is_some() {
            self.title
                .input
                .update(cx, |input, cx| input.focus(window, cx));
        } else if let Some(field) = Typed::ALL
            .into_iter()
            .find(|field| self.error_at(*field).is_some())
        {
            self.typed[field as usize]
                .input
                .update(cx, |input, cx| input.focus(window, cx));
        }
        self.choosing_calendar |= self.problems.calendar.is_some();
        read && self.problems == Problems::default()
    }

    pub fn error_at(&self, field: Typed) -> Option<&'static str> {
        self.typed_errors[field as usize].or(match field {
            Typed::EndDay if self.form.all_day => self.problems.end,
            Typed::EndTime if !self.form.all_day => self.problems.end,
            Typed::Until => self.problems.until,
            _ => None,
        })
    }
}

fn error_text(t: &Theme, id: &'static str, text: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Alert)
        .aria_label(text)
        .px(px(4.))
        .text_size(px(12.))
        .font_weight(MEDIUM)
        .text_color(t.err)
        .child(text)
}

/// The box around a text field.
fn frame(t: &Theme, focused: bool, wrong: bool) -> Div {
    div()
        .flex()
        .items_center()
        .rounded(px(14.))
        .border_1()
        .border_color(match (wrong, focused) {
            (true, _) => t.err,
            (false, true) => t.pri,
            (false, false) => t.line,
        })
        .when(focused, |d| {
            d.shadow(ring(if wrong { t.err } else { t.pri }.opacity(0.35)))
        })
        .bg(t.bg)
        .text_size(px(15.))
}

fn label(t: &Theme, text: &'static str) -> Div {
    div()
        .px(px(4.))
        .text_size(px(12.))
        .font_weight(MEDIUM)
        .text_color(t.mut_)
        .child(text)
}

fn heading(text: impl Into<SharedString>) -> Div {
    div().font_weight(SEMIBOLD).child(text.into())
}

impl EventPane {
    pub(super) fn open_editor(
        &mut self,
        form: Form,
        scope: EditScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut subscriptions = Vec::new();
        let line = |text: String, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
            Field {
                shown: input.read(cx).value(),
                input,
            }
        };
        let title = line(form.title.clone(), window, cx);
        let location = line(form.location.clone(), window, cx);
        let typed: Vec<_> = Typed::ALL
            .iter()
            .map(|field| line(field.text(&form), window, cx))
            .collect();
        let notes = {
            let text = form.notes.clone();
            let input = cx.new(|cx| TextareaState::new(window, cx).default_value(text));
            Field {
                shown: input.read(cx).value(),
                input,
            }
        };
        subscriptions.push(
            cx.subscribe(&title.input, |this, _, event: &InputEvent, cx| {
                if let (InputEvent::Change, Some(editor)) = (event, &mut this.editor) {
                    editor.problems.title = None;
                    this.error = None;
                }
                cx.notify();
            }),
        );
        subscriptions.push(cx.subscribe(&location.input, |_, _, _: &InputEvent, cx| cx.notify()));
        subscriptions.push(cx.subscribe(&notes.input, |_, _, _: &InputEvent, cx| cx.notify()));
        for field in Typed::ALL {
            subscriptions.push(cx.subscribe_in(
                &typed[field as usize].input,
                window,
                move |this, _, event, window, cx| {
                    match event {
                        InputEvent::Blur | InputEvent::PressEnter { .. } => {
                            this.commit(field, window, cx);
                        }
                        InputEvent::Change => {
                            if let Some(editor) = &mut this.editor {
                                editor.typed_errors[field as usize] = None;
                            }
                        }
                        InputEvent::Focus => {}
                    }
                    cx.notify();
                },
            ));
        }
        title.input.update(cx, |input, cx| input.focus(window, cx));
        self.editor = Some(Editor {
            original: form.clone(),
            form,
            scope,
            title,
            location,
            notes,
            typed,
            typed_errors: [None; Typed::ALL.len()],
            problems: Problems::default(),
            picker: None,
            choosing_calendar: false,
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    fn commit(&mut self, field: Typed, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.editor {
            editor.commit(field, cx);
            editor.refill(window, cx);
            cx.notify();
        }
    }

    /// Changes the form from a button or an arrow key, after reading what was typed.
    pub(super) fn change(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Form),
    ) {
        if let Some(editor) = &mut self.editor {
            editor.commit_all(cx);
            change(&mut editor.form);
            editor.problems = Problems {
                title: editor.problems.title,
                ..Problems::default()
            };
            editor.refill(window, cx);
            self.error = None;
            cx.notify();
        }
    }

    fn step(&mut self, field: Typed, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        if editor.commit(field, cx) {
            self.change(window, cx, |form| field.step(form, up));
        }
        cx.notify();
    }

    // ---- the small month ----

    pub(super) fn open_picker(
        &mut self,
        field: Typed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit(field, window, cx);
        if let Some(editor) = &mut self.editor {
            let day = field.day(&editor.form);
            editor.picker = Some(Picker { field, day });
            window.focus(&self.days_focus, cx);
            cx.notify();
        }
    }

    pub(super) fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = &mut self.editor
            && let Some(picker) = editor.picker.take()
        {
            editor.typed[picker.field as usize]
                .input
                .update(cx, |input, cx| input.focus(window, cx));
            cx.notify();
        }
    }

    fn move_day(&mut self, cx: &mut Context<Self>, to: impl FnOnce(Date) -> Date) {
        if let Some(picker) = self.editor.as_mut().and_then(|e| e.picker.as_mut()) {
            picker.day = to(picker.day);
            cx.notify();
        }
    }

    fn pick(&mut self, day: Date, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        let Some(field) = editor.picker.as_ref().map(|p| p.field) else {
            return;
        };
        // The day picked replaces whatever was typed there.
        let state = &mut editor.typed[field as usize];
        state.shown = state.input.read(cx).value();
        editor.typed_errors[field as usize] = None;
        self.change(window, cx, |form| field.set_day(form, day));
        self.close_picker(window, cx);
    }

    fn month_view(&self, picker: &Picker, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let shown = picker.day;
        let chosen = self
            .editor
            .as_ref()
            .map(|e| picker.field.day(&e.form))
            .unwrap_or(shown);
        let days = month_grid(shown);
        let turn = |id: &'static str, label: &'static str, name: &str, by: i64| {
            icon_button(&t, id, label, name, 34., t.tonal, t.ink).on_click(
                cx.listener(move |this, _, _, cx| this.move_day(cx, |day| plus_months(day, by))),
            )
        };
        let cell = || {
            div()
                .size(px(36.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(14.))
        };
        let weeks = days.chunks(7).map(|week| {
            div().flex().children(week.iter().map(|day| {
                let day = *day;
                let outside = day.month() != shown.month();
                cell()
                    .id(SharedString::from(day.to_string()))
                    .role(Role::Button)
                    .aria_label(long_day(day, self.today))
                    .aria_selected(day == chosen)
                    .cursor_pointer()
                    .rounded_full()
                    .border_2()
                    .border_color(if day == shown {
                        t.pri
                    } else {
                        t.s1.opacity(0.)
                    })
                    .map(|d| {
                        if day == chosen {
                            d.bg(t.pri).text_color(t.onpri).font_weight(SEMIBOLD)
                        } else if day == self.today {
                            d.text_color(t.pri).font_weight(SEMIBOLD)
                        } else {
                            d.text_color(if outside { t.mut_ } else { t.ink })
                        }
                    })
                    .when(day != chosen, |d| d.hover(|s| s.bg(t.tonal)))
                    .child(day.day().to_string())
                    .on_click(cx.listener(move |this, _, window, cx| this.pick(day, window, cx)))
            }))
        });
        let month =
            card(&t)
                .id("event-days")
                .role(Role::Dialog)
                .aria_label(long_day(shown, self.today))
                .key_context("EventDays")
                .track_focus(&self.days_focus)
                .on_action(cx.listener(|this, _: &DayBefore, _, cx| {
                    this.move_day(cx, |day| plus_days(day, -1))
                }))
                .on_action(cx.listener(|this, _: &DayAfter, _, cx| {
                    this.move_day(cx, |day| plus_days(day, 1))
                }))
                .on_action(cx.listener(|this, _: &WeekBefore, _, cx| {
                    this.move_day(cx, |day| plus_days(day, -7))
                }))
                .on_action(cx.listener(|this, _: &WeekAfter, _, cx| {
                    this.move_day(cx, |day| plus_days(day, 7))
                }))
                .on_action(cx.listener(|this, _: &MonthBefore, _, cx| {
                    this.move_day(cx, |day| plus_months(day, -1))
                }))
                .on_action(cx.listener(|this, _: &MonthAfter, _, cx| {
                    this.move_day(cx, |day| plus_months(day, 1))
                }))
                .on_action(cx.listener(|this, _: &PickDay, window, cx| {
                    let day = this.editor.as_ref().and_then(|e| e.picker.as_ref());
                    if let Some(day) = day.map(|p| p.day) {
                        this.pick(day, window, cx);
                    }
                }))
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    // Whatever was pressed instead takes the focus.
                    if let Some(editor) = &mut this.editor {
                        editor.picker = None;
                        cx.notify();
                    }
                }))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .occlude()
                .p(px(12.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .shadow(t.lift())
                .text_color(t.ink)
                .font_family(crate::FONT)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(turn("month-before", "Previous month", "line-back", -1))
                        .child(heading(shown.strftime("%B %Y").to_string()))
                        .child(turn("month-after", "Next month", "line-chevron", 1)),
                )
                .child(div().flex().children(
                    ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map(|name| {
                        cell()
                            .h(px(22.))
                            .text_size(px(12.))
                            .text_color(t.mut_)
                            .child(name)
                    }),
                ))
                .children(weeks);
        div()
            .absolute()
            .top_full()
            .left_0()
            .child(
                deferred(
                    anchored()
                        .snap_to_window_with_margin(px(12.))
                        .child(div().pt(px(6.)).child(month)),
                )
                .with_priority(2),
            )
            .into_any_element()
    }

    // ---- the fields ----

    fn text_field(
        &self,
        name: &'static str,
        state: &Entity<InputState>,
        error: Option<&'static str>,
        window: &Window,
        cx: &App,
    ) -> Div {
        let t = self.theme;
        let focused = state.read(cx).focus_handle(cx).is_focused(window);
        div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(label(&t, name))
            .child(
                frame(&t, focused, error.is_some())
                    .h(px(44.))
                    .px(px(6.))
                    .child(Input::new(state).appearance(false).aria_label(name)),
            )
            .children(error.map(|error| error_text(&t, name, error)))
    }

    fn typed_field(
        &self,
        editor: &Editor,
        field: Typed,
        width: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let state = &editor.typed[field as usize].input;
        let focused = state.read(cx).focus_handle(cx).is_focused(window);
        let is_day = matches!(field, Typed::StartDay | Typed::EndDay | Typed::Until);
        let picker = editor.picker.as_ref().filter(|p| p.field == field);
        frame(&t, focused, editor.error_at(field).is_some())
            .id(("typed", field as usize))
            .key_context("EventStep")
            .on_action(
                cx.listener(move |this, _: &StepUp, window, cx| this.step(field, true, window, cx)),
            )
            .on_action(cx.listener(move |this, _: &StepDown, window, cx| {
                this.step(field, false, window, cx)
            }))
            .relative()
            .w(px(width))
            .flex_none()
            .h(px(40.))
            .pl(px(2.))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(state)
                        .appearance(false)
                        .aria_label(field.label()),
                ),
            )
            .when(is_day, |d| {
                d.child(
                    button(
                        &t,
                        ("pick", field as usize),
                        format!("{}: choose a day", field.label()),
                    )
                    .aria_expanded(picker.is_some())
                    .size(px(30.))
                    .mr(px(4.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .hover(|s| s.bg(t.tonal))
                    .child(icon("line-down", 16., t.mut_))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_picker(field, window, cx)),
                    ),
                )
            })
            .children(picker.map(|p| self.month_view(p, cx)))
    }

    fn when_row(
        &self,
        editor: &Editor,
        name: &'static str,
        day: Typed,
        time: Typed,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme;
        let error = editor.error_at(day).or(editor.error_at(time));
        div()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(4.))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_1().font_weight(MEDIUM).child(name))
                    .child(self.typed_field(editor, day, 186., window, cx))
                    .when(!editor.form.all_day, |d| {
                        d.child(self.typed_field(editor, time, 76., window, cx))
                    }),
            )
            .children(error.map(|error| error_text(&t, name, error)))
    }

    fn repeat_choice(&self, editor: &Editor, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let form = &editor.form;
        let section = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(heading("Repeat"));
        if form.kind == RepeatKind::Custom {
            let words = self
                .shown
                .as_ref()
                .map_or_else(String::new, |s| s.detail.repeat_text.clone());
            return section.child(div().child(words)).child(
                div()
                    .text_size(px(13.))
                    .text_color(t.mut_)
                    .child("Set in another app; kept as it is."),
            );
        }
        let chips = || div().flex().flex_wrap().items_center().gap(px(6.));
        let kinds = [
            (RepeatKind::Never, "Never"),
            (RepeatKind::Daily, "Daily"),
            (RepeatKind::Weekly, "Weekly"),
            (RepeatKind::Monthly, "Monthly"),
            (RepeatKind::Yearly, "Yearly"),
        ];
        let units = match form.kind {
            RepeatKind::Daily => ["day", "days"],
            RepeatKind::Weekly => ["week", "weeks"],
            RepeatKind::Monthly => ["month", "months"],
            _ => ["year", "years"],
        };
        let on = form.repeat_days();
        section
            .child(
                chips().children(kinds.into_iter().enumerate().map(|(ix, (kind, name))| {
                    chip(&t, ("repeat", ix), name, form.kind == kind).on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.change(window, cx, |form| form.set_kind(kind));
                        },
                    ))
                })),
            )
            .when(form.kind == RepeatKind::Weekly, |d| {
                let names = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
                d.child(
                    // All seven in one row.
                    div()
                        .flex()
                        .gap(px(4.))
                        .children(names.into_iter().zip(1..).map(|(name, day)| {
                            chip(&t, ("weekday", day as usize), name, on.contains(&day))
                                .flex_1()
                                .min_w_0()
                                .px(px(0.))
                                .justify_center()
                                .text_size(px(13.))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.change(window, cx, |form| form.toggle_weekday(day));
                                }))
                        })),
                )
            })
            .when(form.kind != RepeatKind::Never, |d| {
                let every = editor.error_at(Typed::Every);
                let until = editor.error_at(Typed::Until);
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child("Every")
                        .child(self.typed_field(editor, Typed::Every, 64., window, cx))
                        .child(units[usize::from(form.interval != 1)]),
                )
                .children(every.map(|error| error_text(&t, "Every", error)))
                .child(
                    chips()
                        .child(chip(&t, "no-end", "No end", form.until.is_none()).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.change(window, cx, |form| form.until = None);
                            }),
                        ))
                        .child(chip(&t, "until", "Until", form.until.is_some()).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.change(window, cx, |form| {
                                    let month = plus_months(form.start.date(), 1);
                                    form.until.get_or_insert(month);
                                });
                            }),
                        ))
                        .when(form.until.is_some(), |d| {
                            d.child(self.typed_field(editor, Typed::Until, 186., window, cx))
                        }),
                )
                .children(until.map(|error| error_text(&t, "Until", error)))
            })
    }

    fn reminder_choice(&self, form: &Form, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let choices = reminder_choices(form.all_day, &form.reminders);
        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(heading("Remind me"))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(
                        chip(&t, "no-reminder", "None", form.reminders.is_empty()).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.change(window, cx, |form| form.reminders.clear());
                            }),
                        ),
                    )
                    .children(choices.into_iter().map(|(minutes, name)| {
                        let on = form.reminders.contains(&minutes);
                        chip(&t, ("reminder", minutes as usize), name, on).on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.change(window, cx, |form| form.toggle_reminder(minutes));
                            },
                        ))
                    })),
            )
    }

    /// The calendar, with the others to choose from for a new event.
    fn calendar_choice(&self, editor: &Editor, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let chosen = self
            .choices
            .iter()
            .find(|c| c.info.id == editor.form.calendar);
        let words = |name: String, account: String, colour| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().size(px(12.)).flex_none().rounded_full().bg(colour))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().font_weight(MEDIUM).child(name))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .text_color(t.mut_)
                                .child(account),
                        ),
                )
        };
        let current = match chosen {
            Some(c) => words(c.info.name.clone(), c.account.clone(), hex(c.info.colour)),
            None => words("Calendar".into(), "Choose one".into(), t.line),
        };
        let fixed = self.event.is_some() || self.choices.len() < 2 && chosen.is_some();
        let open = editor.choosing_calendar && !fixed;
        let row = |id: usize, name: String| {
            button(&t, ("calendar", id), name)
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(16.))
                .py(px(9.))
                .rounded(px(16.))
                .hover(|s| s.bg(t.tonal.opacity(0.5)))
        };
        card(&t)
            .flex_none()
            .py(px(4.))
            .child(if fixed {
                div()
                    .px(px(16.))
                    .py(px(9.))
                    .child(current)
                    .into_any_element()
            } else {
                let name = chosen.map_or("none", |c| &c.info.name);
                row(0, format!("Calendar: {name}. Press to choose."))
                    .aria_expanded(open)
                    .child(current)
                    .child(icon("line-down", 18., t.mut_))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.choosing_calendar = !editor.choosing_calendar;
                            cx.notify();
                        }
                    }))
                    .into_any_element()
            })
            .when(open, |d| {
                d.child(rule(&t))
                    .children(self.choices.iter().enumerate().map(|(ix, c)| {
                        let id = c.info.id;
                        let on = id == editor.form.calendar;
                        row(ix + 1, format!("{}, {}", c.info.name, c.account))
                            .role(Role::RadioButton)
                            .aria_selected(on)
                            .child(words(
                                c.info.name.clone(),
                                c.account.clone(),
                                hex(c.info.colour),
                            ))
                            .when(on, |d| d.child(icon("line-check", 18., t.pri)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.change(window, cx, |form| form.calendar = id);
                                if let Some(editor) = &mut this.editor {
                                    editor.choosing_calendar = false;
                                }
                            }))
                    }))
            })
            .children(editor.problems.calendar.map(|error| {
                div()
                    .px(px(12.))
                    .pb(px(8.))
                    .child(error_text(&t, "Calendar", error))
            }))
    }

    pub(super) fn form_view(
        &self,
        editor: &Editor,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let form = &editor.form;
        let block = || card(&t).flex_none().p(px(16.)).flex().flex_col();
        let line = || div().h(px(1.)).flex_none().bg(t.out);
        let on = form.all_day;
        let notes_focused = editor
            .notes
            .input
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        div()
            .id("event-form")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                block()
                    .gap(px(12.))
                    .child(self.text_field(
                        "Title",
                        &editor.title.input,
                        editor.problems.title,
                        window,
                        cx,
                    ))
                    .child(self.text_field("Place", &editor.location.input, None, window, cx)),
            )
            .child(
                block()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(heading("All day"))
                            .child(switch(&t, "all-day", "All day", on).on_click(cx.listener(
                                move |this, _, window, cx| {
                                    this.change(window, cx, |form| form.set_all_day(!on));
                                },
                            ))),
                    )
                    .child(line())
                    .child(self.when_row(
                        editor,
                        "Starts",
                        Typed::StartDay,
                        Typed::StartTime,
                        window,
                        cx,
                    ))
                    .child(self.when_row(
                        editor,
                        "Ends",
                        Typed::EndDay,
                        Typed::EndTime,
                        window,
                        cx,
                    )),
            )
            .child(
                block()
                    .gap(px(14.))
                    .when(!editor.only_this(), |d| {
                        d.child(self.repeat_choice(editor, window, cx))
                            .child(line())
                    })
                    .child(self.reminder_choice(form, cx)),
            )
            .child(self.calendar_choice(editor, cx))
            .child(
                block()
                    .gap(px(5.))
                    .key_context("EventNotes")
                    .on_action(cx.listener(|_, _: &NextControl, window, cx| window.focus_next(cx)))
                    .on_action(
                        cx.listener(|_, _: &PreviousControl, window, cx| window.focus_prev(cx)),
                    )
                    .child(label(&t, "Notes"))
                    .child(
                        frame(&t, notes_focused, false).h(px(120.)).p(px(6.)).child(
                            Textarea::new(&editor.notes.input)
                                .h_full()
                                .appearance(false)
                                .aria_label("Notes"),
                        ),
                    ),
            )
    }
}
