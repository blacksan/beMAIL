//! One event: its details, or the form for a new or existing one. Hosted by the calendar
//! screen, which gives it a column of its own. The logic is in `eventform`.

mod form;
#[cfg(test)]
mod tests;
mod view;

use bemail_engine::{
    CalendarDate, CalendarInfo, EditScope, Error, EventDetail, EventId, Result, Timestamp,
};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, EventEmitter, FocusHandle, KeyBinding, Window, actions, div, px};
use jiff::civil::Date;

use self::form::Editor;
use crate::eventform::{Form, day_of, to_date};
use crate::service::{self, AppService, Service};
use crate::theme::Theme;

actions!(
    event,
    [
        Save,
        Close,
        StepUp,
        StepDown,
        NextControl,
        PreviousControl,
        DayBefore,
        DayAfter,
        WeekBefore,
        WeekAfter,
        MonthBefore,
        MonthAfter,
        PickDay
    ]
);

pub fn bind_keys(cx: &mut App) {
    let save = if cfg!(target_os = "macos") {
        "cmd-enter"
    } else {
        "ctrl-enter"
    };
    let pane = Some("EventPane");
    // As deep as the text fields' own keys, and bound later, so these win.
    let field = Some("EventPane > Input");
    let step = Some("EventStep > Input");
    let notes = Some("EventNotes > Input");
    let days = Some("EventDays");
    cx.bind_keys([
        KeyBinding::new(save, Save, pane),
        KeyBinding::new(save, Save, field),
        KeyBinding::new("escape", Close, pane),
        KeyBinding::new("up", StepUp, step),
        KeyBinding::new("down", StepDown, step),
        KeyBinding::new("tab", NextControl, notes),
        KeyBinding::new("shift-tab", PreviousControl, notes),
        KeyBinding::new("left", DayBefore, days),
        KeyBinding::new("right", DayAfter, days),
        KeyBinding::new("up", WeekBefore, days),
        KeyBinding::new("down", WeekAfter, days),
        KeyBinding::new("pageup", MonthBefore, days),
        KeyBinding::new("pagedown", MonthAfter, days),
        KeyBinding::new("enter", PickDay, days),
        KeyBinding::new("space", PickDay, days),
    ]);
}

/// What the pane opens with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventStart {
    Show {
        event: EventId,
        occurrence: i64,
    },
    /// The form for a new event on `day`, at the first full hour after `zone_now`.
    New {
        day: CalendarDate,
        zone_now: Timestamp,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventPaneEvent {
    /// The pane is done: take it away.
    Closed,
    /// Something was saved or deleted. The pane stays unless [`Self::Closed`] follows.
    Changed,
}

/// An event with what its page says about its calendar.
struct Shown {
    detail: EventDetail,
    calendar: String,
    account: String,
    colour: u32,
}

/// A calendar that can be written to.
#[derive(Clone)]
struct Choice {
    info: CalendarInfo,
    account: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dialog {
    /// One time of a repeating event, or all of them?
    EditScope,
    Delete,
    /// Other people get an email when this is saved.
    Notify,
    Discard,
}

pub struct EventPane {
    service: Service,
    theme: Theme,
    zone: String,
    today: Date,
    /// `None` for a new event.
    event: Option<(EventId, i64)>,
    shown: Option<Shown>,
    choices: Vec<Choice>,
    editor: Option<Editor>,
    dialog: Option<Dialog>,
    error: Option<String>,
    /// A save or delete is on its way.
    busy: bool,
    /// The host asked the whole pane to go, not only the form.
    leaving: bool,
    /// Late answers are dropped.
    generation: u64,
    focus: FocusHandle,
    dialog_focus: FocusHandle,
    days_focus: FocusHandle,
    /// Where the focus was before a dialog.
    before_dialog: Option<FocusHandle>,
}

impl EventEmitter<EventPaneEvent> for EventPane {}

fn choices(service: &dyn AppService) -> Result<Vec<Choice>> {
    let accounts = service.accounts()?;
    let mut choices: Vec<Choice> = service
        .calendars()?
        .into_iter()
        .map(|info| Choice {
            account: accounts
                .iter()
                .find(|a| a.id == info.account)
                .map(|a| a.settings.email.clone())
                .unwrap_or_default(),
            info,
        })
        .collect();
    choices.sort_by_key(|c| !c.info.default);
    Ok(choices)
}

impl EventPane {
    pub fn new(
        service: Service,
        theme: Theme,
        start: EventStart,
        zone: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let now = match start {
            EventStart::Show { .. } => crate::format::now(),
            EventStart::New { zone_now, .. } => zone_now,
        };
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut this = Self {
            service,
            theme,
            today: day_of(now, &zone),
            zone,
            event: None,
            shown: None,
            choices: Vec::new(),
            editor: None,
            dialog: None,
            error: None,
            busy: false,
            leaving: false,
            generation: 0,
            focus,
            dialog_focus: cx.focus_handle(),
            days_focus: cx.focus_handle(),
            before_dialog: None,
        };
        match start {
            EventStart::Show { event, occurrence } => {
                this.event = Some((event, occurrence));
                this.load(cx);
            }
            EventStart::New { day, zone_now } => this.start_new(to_date(day), zone_now, window, cx),
        }
        this
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    /// The calendar changed, here or on the server: read the event again. A form in use is
    /// left alone; saving only writes what was changed in it.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.editor.is_none() && !self.busy {
            self.load(cx);
        }
    }

    /// The event on show, if it is not a new one.
    pub fn event(&self) -> Option<(EventId, i64)> {
        self.event
    }

    /// Whether an event has been read and is on show.
    pub fn is_shown(&self) -> bool {
        self.shown.is_some()
    }

    pub fn is_editing(&self) -> bool {
        self.editor.is_some()
    }

    /// Whether closing would lose something typed.
    pub fn has_unsaved(&self, cx: &App) -> bool {
        self.editor.as_ref().is_some_and(|e| e.changed(cx))
    }

    /// Closes the whole pane, asking first if something typed would be lost. Once it may go,
    /// [`EventPaneEvent::Closed`] is emitted.
    pub fn ask_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        if self.has_unsaved(cx) {
            self.leaving = true;
            self.ask(Dialog::Discard, window, cx);
        } else {
            self.close(cx);
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.editor = None;
        self.dialog = None;
        cx.emit(EventPaneEvent::Closed);
        cx.notify();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let Some((event, occurrence)) = self.event else {
            return;
        };
        self.generation += 1;
        let generation = self.generation;
        let zone = self.zone.clone();
        let task = service::disk(&self.service, cx, move |s| {
            let detail = s.event_detail(event, occurrence, &zone)?;
            Ok::<_, Error>((detail, choices(s)?))
        });
        cx.spawn(async move |this, cx| {
            let loaded = task.await;
            this.update(cx, |this, cx| {
                if generation == this.generation {
                    this.loaded(loaded, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn loaded(&mut self, loaded: Result<(EventDetail, Vec<Choice>)>, cx: &mut Context<Self>) {
        match loaded {
            Ok((detail, choices)) => {
                let calendar = choices.iter().find(|c| c.info.id == detail.row.calendar);
                self.shown = Some(Shown {
                    calendar: calendar.map_or_else(String::new, |c| c.info.name.clone()),
                    account: calendar.map_or_else(String::new, |c| c.account.clone()),
                    colour: calendar.map_or(0x80_80_80, |c| c.info.colour),
                    detail,
                });
                self.choices = choices;
                self.choices.retain(|c| c.info.writable);
                self.today = day_of(crate::format::now(), &self.zone);
                self.error = None;
            }
            // Deleted meanwhile, here or elsewhere.
            Err(Error::NotFound) if self.shown.is_some() => self.close(cx),
            Err(Error::NotFound) => self.error = Some("That event no longer exists".into()),
            Err(error) => self.error = Some(error.to_string()),
        }
        cx.notify();
    }

    fn start_new(
        &mut self,
        day: Date,
        now: Timestamp,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let generation = self.generation;
        let task = service::disk(&self.service, cx, choices);
        cx.spawn_in(window, async move |this, cx| {
            let found = task.await;
            this.update_in(cx, |this, window, cx| {
                if generation != this.generation {
                    return;
                }
                match found {
                    Ok(choices) => this.choices = choices,
                    Err(error) => this.error = Some(error.to_string()),
                }
                this.choices.retain(|c| c.info.writable);
                let calendar = this.choices.first().map_or(0, |c| c.info.id);
                let form = Form::new(day, now, &this.zone, calendar);
                this.open_editor(form, EditScope::All, window, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Edit was pressed.
    fn edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = &self.shown else { return };
        if !shown.detail.editable || self.busy {
            return;
        }
        if shown.detail.row.repeating {
            self.ask(Dialog::EditScope, window, cx);
        } else {
            self.edit_scope(EditScope::All, window, cx);
        }
    }

    fn edit_scope(&mut self, scope: EditScope, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shown) = &self.shown else { return };
        let form = Form::of(&shown.detail.draft, &self.zone);
        // A read still on its way must not change what is being edited.
        self.generation += 1;
        self.open_editor(form, scope, window, cx);
    }

    fn delete(&mut self, scope: EditScope, cx: &mut Context<Self>) {
        let Some((event, occurrence)) = self.event.filter(|_| !self.busy) else {
            return;
        };
        self.busy = true;
        self.error = None;
        self.generation += 1;
        let task = service::disk(&self.service, cx, move |s| {
            s.delete_event(event, occurrence, scope)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(()) => {
                        cx.emit(EventPaneEvent::Changed);
                        this.close(cx);
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn save(&mut self, confirmed: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.dialog.is_some() {
            return;
        }
        let writable: Vec<_> = self.choices.iter().map(|c| c.info.id).collect();
        let Some(editor) = &mut self.editor else {
            return;
        };
        if !editor.check(&writable, window, cx) {
            cx.notify();
            return;
        }
        if self.event.is_some() && !editor.changed(cx) {
            self.leave_form(window, cx);
            return;
        }
        let notifies = self
            .shown
            .as_ref()
            .is_some_and(|s| s.detail.notifies_others);
        if notifies && !confirmed {
            self.ask(Dialog::Notify, window, cx);
            return;
        }
        let (event, occurrence) = match self.event {
            Some((event, occurrence)) => (Some(event), occurrence),
            None => (None, 0),
        };
        let (draft, scope) = (editor.form.draft(event, occurrence), editor.scope);
        self.busy = true;
        self.error = None;
        let task = service::disk(&self.service, cx, move |s| s.save_event(draft, scope));
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(_) => {
                        cx.emit(EventPaneEvent::Changed);
                        this.leave_form(window, cx);
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// Back to the event the form was for, or away if there was none.
    fn leave_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.event.is_none() || std::mem::take(&mut self.leaving) {
            self.close(cx);
            return;
        }
        self.editor = None;
        self.error = None;
        window.focus(&self.focus, cx);
        self.load(cx);
        cx.notify();
    }

    /// Escape and the cross: closes what is on top.
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            self.dismiss(window, cx);
        } else if self.editor.as_ref().is_some_and(|e| e.picker.is_some()) {
            self.close_picker(window, cx);
        } else if self.busy {
            // The answer decides what is shown next.
        } else if self.has_unsaved(cx) {
            self.ask(Dialog::Discard, window, cx);
        } else if self.editor.is_some() {
            self.leave_form(window, cx);
        } else {
            self.close(cx);
        }
    }

    fn ask(&mut self, dialog: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            self.before_dialog = window.focused(cx);
        }
        if let Some(editor) = &mut self.editor {
            editor.picker = None;
        }
        self.dialog = Some(dialog);
        window.focus(&self.dialog_focus, cx);
        cx.notify();
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = None;
        self.leaving = false;
        let focus = self.before_dialog.take();
        window.focus(focus.as_ref().unwrap_or(&self.focus), cx);
        cx.notify();
    }
}

impl Render for EventPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let content = match &self.editor {
            Some(editor) => self.form_view(editor, window, cx).into_any_element(),
            None => self.details_view(cx).into_any_element(),
        };
        div()
            .key_context("EventPane")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(false, window, cx)))
            .on_action(cx.listener(|this, _: &Close, window, cx| this.back(window, cx)))
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(12.))
            .text_color(t.ink)
            .text_size(px(15.))
            .font_family(crate::FONT)
            .child(self.header(cx))
            .children(self.error_line())
            .child(content)
            .children(self.dialog_view(window, cx))
    }
}
