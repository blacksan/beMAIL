//! The list of people under the recipient field being typed in. It is drawn in the
//! editor's own window, which has no web view to hide it.

use bemail_engine::Address;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Context, FontWeight, HighlightStyle, KeyBinding, MouseButton, Pixels,
    Role, SharedString, StyledText, Window, actions, anchored, canvas, deferred, div, point, px,
};

use super::{Compose, Line};
use crate::service;
use crate::suggest::{self, Offer};
use crate::ui::widgets::{SEMIBOLD, avatar, card};

actions!(
    suggestions,
    [
        PreviousSuggestion,
        NextSuggestion,
        TakeSuggestion,
        CloseSuggestions
    ]
);

pub fn bind_keys(cx: &mut App) {
    // As deep as the text fields' own keys, and bound later, so these win.
    let field = Some("Suggesting > Input");
    cx.bind_keys([
        KeyBinding::new("up", PreviousSuggestion, field),
        KeyBinding::new("down", NextSuggestion, field),
        KeyBinding::new("enter", TakeSuggestion, field),
        KeyBinding::new("tab", TakeSuggestion, field),
        KeyBinding::new("escape", CloseSuggestions, field),
    ]);
}

/// Where the text of a field starts within its row.
pub(super) const INDENT: f32 = 72.;
const WIDTH: f32 = 440.;
pub(super) const ROW: f32 = 52.;
const PADDING: f32 = 6.;
/// Kept free around the list.
const MARGIN: f32 = 12.;

impl Compose {
    /// What a field holds changed: looks it up after a short pause. Only the latest is answered.
    pub(super) fn suggest(&mut self, line: Line, cx: &mut Context<Self>) {
        let typed = self.line(line).input.read(cx).value().trim().to_string();
        // Dropping the older task drops its answer.
        self.lookup = None;
        if typed.is_empty() {
            self.offered = None;
            cx.notify();
            return;
        }
        // Those of another field must not be taken for this one.
        self.offered = self.offered.take().filter(|(of, _)| *of == line);
        if let Some((_, offer)) = &mut self.offered {
            offer.narrow(&typed);
        }
        cx.notify();
        let (service, main) = (self.service.clone(), self.main.clone());
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(suggest::DELAY).await;
            let words = typed.clone();
            let mail = cx.update(|cx| {
                service::disk(&service, cx, move |s| {
                    s.suggest_addresses(&words, suggest::LOOKED_UP)
                })
            });
            let mail = mail.await.unwrap_or_default();
            let Ok(account) = this.update(cx, |this, cx| {
                let mut known = this.named.get(&this.account).cloned().unwrap_or_default();
                known.retain(|person| suggest::matches(person, &typed));
                this.offer(line, &typed, &mail, &known, cx);
                this.account
            }) else {
                return;
            };
            cx.background_executor()
                .timer(suggest::DIRECTORY_DELAY)
                .await;
            if !main.read_with(cx, |main, _| main.settings.search_directory) {
                return;
            }
            let words = typed.clone();
            // Offline, or refused: those from the mail stand on their own.
            let found = service::network(service, cx, move |s| s.search_directory(account, &words))
                .await
                .and_then(|found| found)
                .unwrap_or_default();
            if found.is_empty() {
                return;
            }
            this.update(cx, |this, cx| {
                let known = this.named.entry(account).or_default();
                for person in &found {
                    if !known.contains(person) {
                        known.push(person.clone());
                    }
                }
                this.offer(line, &typed, &mail, &found, cx);
            })
            .ok();
        });
        self.lookup = Some((line, task));
    }

    fn offer(
        &mut self,
        line: Line,
        typed: &str,
        mail: &[Address],
        directory: &[Address],
        cx: &mut Context<Self>,
    ) {
        let added = [&self.to, &self.cc, &self.bcc]
            .into_iter()
            .flat_map(|recipients| &recipients.chips);
        let people = suggest::choose(mail, directory, added);
        match &mut self.offered {
            Some((of, offer)) if *of == line => offer.replace(people),
            offered => *offered = Some((line, Offer::new(typed, people))),
        }
        cx.notify();
    }

    /// The field was left or filled, or the list closed.
    pub(super) fn stop_suggesting(&mut self, line: Line, cx: &mut Context<Self>) {
        if self.lookup.as_ref().is_some_and(|(of, _)| *of == line) {
            self.lookup = None;
        }
        if self.offered.as_ref().is_some_and(|(of, _)| *of == line) {
            self.offered = None;
        }
        cx.notify();
    }

    /// Another account sends: its own server is asked, and the other's people go.
    pub(super) fn sender_changed(&mut self, cx: &mut Context<Self>) {
        self.offered = None;
        if let Some((line, _)) = self.lookup {
            self.suggest(line, cx);
        }
    }

    /// The list, if there is anyone in it.
    pub(super) fn offered_for(&self, line: Line) -> Option<&Offer> {
        self.offered
            .as_ref()
            .filter(|(of, offer)| *of == line && !offer.people.is_empty())
            .map(|(_, offer)| offer)
    }

    pub(super) fn step_suggestion(&mut self, down: bool, cx: &mut Context<Self>) {
        if let Some((_, offer)) = &mut self.offered {
            offer.step(down);
            if let Some(ix) = offer.current() {
                self.offered_scroll.scroll_to_item(ix);
            }
            cx.notify();
        }
    }

    /// Enter or Tab. With a whole address typed they do what they always do.
    pub(super) fn take_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.offered.as_ref().and_then(|(_, offer)| offer.current()) {
            Some(ix) => self.take_suggestion(ix, window, cx),
            None => cx.propagate(),
        }
    }

    /// Puts someone from the list in the place of what was typed.
    fn take_suggestion(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((line, mut offer)) = self.offered.take() else {
            return;
        };
        self.lookup = None;
        if ix < offer.people.len() {
            let recipients = self.line(line);
            recipients.chips.push(offer.people.swap_remove(ix));
            recipients.input.clone().update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.focus(window, cx);
            });
            self.error = None;
            self.changed(cx);
        }
        cx.notify();
    }

    /// Notes where the row of a field is, for the list to go under it.
    pub(super) fn measure(&self, line: Line, cx: &Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            move |bounds, window, cx| {
                let moved = this
                    .update(cx, |this, _| {
                        let place = &mut this.line(line).place;
                        std::mem::replace(place, bounds) != bounds
                            && this.offered_for(line).is_some()
                    })
                    .unwrap_or(false);
                if moved {
                    let this = this.clone();
                    window.defer(cx, move |_, cx| {
                        this.update(cx, |_, cx| cx.notify()).ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    pub(super) fn suggestion_list(
        &self,
        line: Line,
        place: Bounds<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let t = self.theme;
        let offer = self.offered_for(line)?;
        let current = offer.current();
        let marked = |text: &str| {
            let style = HighlightStyle {
                color: Some(t.pri),
                font_weight: Some(FontWeight::BOLD),
                ..Default::default()
            };
            StyledText::new(SharedString::from(text.to_string()))
                .with_highlights(suggest::emphasis(text, &offer.typed).map(|range| (range, style)))
        };
        let count = offer.people.len();
        let rows = offer.people.iter().enumerate().map(|(ix, person)| {
            let name = person.name.trim();
            let named = !name.is_empty() && !name.eq_ignore_ascii_case(&person.email);
            let on = current == Some(ix);
            div()
                .id(("suggestion", ix))
                .role(Role::ListBoxOption)
                .aria_label(crate::mail::display(person))
                .aria_selected(on)
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(count)
                .cursor_pointer()
                .h(px(ROW))
                .flex_none()
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(14.))
                // Fainter under the pointer, so it is plain which one Enter takes.
                .map(|d| {
                    if on {
                        d.bg(t.tonal)
                    } else {
                        d.hover(|s| s.bg(t.tonal.opacity(0.45)))
                    }
                })
                .child(avatar(person, 36.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .when(named, |d| {
                            d.child(
                                div()
                                    .truncate()
                                    .text_size(px(14.))
                                    .font_weight(SEMIBOLD)
                                    .child(marked(name)),
                            )
                        })
                        .child(
                            div()
                                .truncate()
                                .text_size(px(if named { 12.5 } else { 14. }))
                                .when(named, |d| d.text_color(t.mut_))
                                .child(marked(&person.email)),
                        ),
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.take_suggestion(ix, window, cx)),
                )
        });
        let left = place.left() + px(INDENT);
        let room = window.viewport_size().height - place.bottom() - px(MARGIN);
        let list = card(&t)
            .id("suggestions")
            .role(Role::ListBox)
            .aria_label("Suggestions")
            .occlude()
            // The field keeps the keyboard, or leaving it would add what was typed so far.
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .w((place.right() - left - px(MARGIN)).min(px(WIDTH)))
            .max_h(room.max(px(2. * ROW)))
            .overflow_y_scroll()
            .track_scroll(&self.offered_scroll)
            .p(px(PADDING))
            .flex()
            .flex_col()
            .rounded(px(20.))
            .shadow(t.lift())
            .text_color(t.ink)
            .font_family(crate::FONT)
            .children(rows);
        Some(
            deferred(
                anchored()
                    .position(point(left, place.bottom()))
                    .snap_to_window_with_margin(px(MARGIN))
                    .child(list),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    /// Types for the user: `--show suggestions` and the tests.
    pub fn type_recipient(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.to.input.update(cx, |input, cx| {
            input.set_value(text.to_string(), window, cx);
            input.focus(window, cx);
        });
        self.suggest(Line::To, cx);
    }
}
