//! The questions the calendar asks, over the whole window.

use bemail_engine::EditScope;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, MouseButton, Role, Stateful, Window, anchored, deferred, div, point,
    px,
};

use super::{Ask, CalendarScreen};
use crate::calendar_view as view;
use crate::ui::widgets::{Kind, SEMIBOLD, card, pill};

impl CalendarScreen {
    pub(super) fn ask(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        self.ask = Some(ask);
        window.focus(&self.dialog_focus, cx);
        cx.notify();
    }

    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // An event's form gets the keyboard back.
        let discard = matches!(self.ask.take(), Some(Ask::Discard(_)));
        let focus = if discard && self.pane.is_some() {
            &self.pane_focus
        } else {
            &self.focus
        };
        window.focus(focus, cx);
        cx.notify();
    }

    pub(super) fn discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Ask::Discard(next)) = self.ask.take() {
            window.focus(&self.focus, cx);
            self.show(next, window, cx);
        }
    }

    /// "Use mine" or "Delete it anyway"; a repeating event needs one more answer.
    pub(super) fn use_mine(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ask::Conflict(conflict)) = self.ask.take() else {
            return;
        };
        if view::asks_scope(&conflict) {
            self.ask(Ask::Scope(conflict), window, cx);
        } else {
            self.settle(conflict, Some(EditScope::All), window, cx);
        }
    }

    pub(super) fn keep_servers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Ask::Conflict(conflict)) = self.ask.take() {
            self.settle(conflict, None, window, cx);
        }
    }

    pub(super) fn use_mine_for(
        &mut self,
        scope: EditScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(Ask::Scope(conflict)) = self.ask.take() {
            self.settle(conflict, Some(scope), window, cx);
        }
    }

    pub(super) fn dialog(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = self.theme;
        type Act = fn(&mut CalendarScreen, &mut Window, &mut Context<CalendarScreen>);
        let button =
            |id: &'static str, label: &'static str, kind, act: Act, cx: &mut Context<Self>| {
                pill(&t, id, label, None, kind)
                    .on_click(cx.listener(move |this, _, window, cx| act(this, window, cx)))
            };
        let (title, texts, buttons): (String, Vec<String>, Vec<Stateful<Div>>) =
            match self.ask.as_ref()? {
                Ask::Discard(_) => (
                    "Discard your changes?".into(),
                    vec!["The event has changes that are not saved.".into()],
                    vec![
                        button(
                            "calendar-keep-editing",
                            "Keep editing",
                            Kind::Tonal,
                            Self::close_dialog,
                            cx,
                        ),
                        button(
                            "calendar-discard",
                            "Discard",
                            Kind::Danger,
                            Self::discard,
                            cx,
                        ),
                    ],
                ),
                Ask::Conflict(conflict) => {
                    let title = match conflict.title.trim() {
                        "" => "An event",
                        title => title,
                    };
                    let mut buttons = vec![button(
                        "calendar-keep-servers",
                        "Keep the server's",
                        Kind::Tonal,
                        Self::keep_servers,
                        cx,
                    )];
                    if conflict.mine.is_some() {
                        buttons.push(button(
                            "calendar-use-mine",
                            "Use mine",
                            Kind::Primary,
                            Self::use_mine,
                            cx,
                        ));
                    } else if conflict.event.is_some() {
                        buttons.push(button(
                            "calendar-delete-anyway",
                            "Delete it anyway",
                            Kind::Danger,
                            Self::use_mine,
                            cx,
                        ));
                    }
                    let mine = view::mine_text(conflict, self.today, &self.zone);
                    (title.into(), vec![conflict.text.clone(), mine], buttons)
                }
                Ask::Scope(_) => (
                    "Use yours for a repeating event".into(),
                    Vec::new(),
                    vec![
                        button(
                            "calendar-scope-cancel",
                            "Cancel",
                            Kind::Tonal,
                            Self::close_dialog,
                            cx,
                        ),
                        button(
                            "calendar-scope-this",
                            "Only this one",
                            Kind::Primary,
                            |this, window, cx| this.use_mine_for(EditScope::This, window, cx),
                            cx,
                        ),
                        button(
                            "calendar-scope-all",
                            "All of them",
                            Kind::Primary,
                            |this, window, cx| this.use_mine_for(EditScope::All, window, cx),
                            cx,
                        ),
                    ],
                ),
            };
        let dialog = card(&t)
            .id("calendar-dialog")
            .role(Role::AlertDialog)
            .aria_label(title.clone())
            .key_context("Menu")
            .track_focus(&self.dialog_focus)
            .tab_group()
            .w(px(460.))
            .p(px(24.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .shadow(t.lift())
            .child(div().text_size(px(20.)).font_weight(SEMIBOLD).child(title))
            .children(
                texts
                    .into_iter()
                    .map(|text| div().text_size(px(15.)).text_color(t.mut_).child(text)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_end()
                    .gap(px(10.))
                    .children(buttons),
            );
        let size = window.viewport_size();
        Some(
            deferred(
                anchored().position(point(px(0.), px(0.))).child(
                    div()
                        .w(size.width)
                        .h(size.height)
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(gpui_kit::black().opacity(0.45))
                        .text_color(t.ink)
                        .font_family(crate::FONT)
                        .child(dialog),
                ),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}
