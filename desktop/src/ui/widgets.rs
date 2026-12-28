//! Small pieces shared by the screens. Everything clickable is a button to assistive
//! technology, takes keyboard focus and shows a ring when focused from the keyboard.

use bemail_engine::Address;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    BoxShadow, Div, ElementId, Entity, FontWeight, Hsla, Role, SharedString, Stateful, div, point,
    px, white,
};

use crate::icons::icon;
use crate::theme::{Theme, hex};

pub const SEMIBOLD: FontWeight = FontWeight::SEMIBOLD;
pub const MEDIUM: FontWeight = FontWeight::MEDIUM;

/// A 24 dp card with a one pixel outline.
pub fn card(t: &Theme) -> Div {
    div()
        .bg(t.s1)
        .rounded(px(24.))
        .border_1()
        .border_color(t.out)
}

/// The floating pill bar.
pub fn bar(t: &Theme) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded_full()
        .bg(t.bar)
        .shadow(t.lift())
}

/// The focus ring, drawn as a shadow so nothing moves.
pub fn ring(color: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color,
        offset: point(px(0.), px(0.)),
        blur_radius: px(0.),
        spread_radius: px(2.),
        inset: false,
    }]
}

/// The base of every button.
pub fn button(
    t: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    let color = if t.dark { white() } else { t.pri };
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.into())
        .tab_index(0)
        .cursor_pointer()
        .focus_visible(move |s| s.shadow(ring(color)))
}

pub fn round(
    t: &Theme,
    id: impl Into<ElementId>,
    label: &'static str,
    size: f32,
    bg: Hsla,
) -> Stateful<Div> {
    button(t, id, label)
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(bg)
        .hover(|s| s.opacity(0.82))
}

pub fn icon_button(
    t: &Theme,
    id: impl Into<ElementId>,
    label: &'static str,
    name: &str,
    size: f32,
    bg: Hsla,
    color: Hsla,
) -> Stateful<Div> {
    round(t, id, label, size, bg).child(icon(name, if size < 40. { 18. } else { 24. }, color))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Tonal,
    Outline,
    Danger,
}

/// A labelled pill button.
pub fn pill(
    t: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    name: Option<&str>,
    kind: Kind,
) -> Stateful<Div> {
    let label = label.into();
    let (bg, fg, border) = match kind {
        Kind::Primary => (t.pri, t.onpri, t.pri),
        Kind::Tonal => (t.tonal, t.ink, t.tonal),
        Kind::Outline => (t.s1, t.ink, t.line),
        Kind::Danger => (t.err, t.bg, t.err),
    };
    button(t, id, label.clone())
        .h(px(48.))
        .px(px(20.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.))
        .rounded_full()
        .bg(bg)
        .border_1()
        .border_color(border)
        .text_color(fg)
        .text_size(px(15.))
        .font_weight(SEMIBOLD)
        .whitespace_nowrap()
        .hover(|s| s.opacity(0.88))
        .when_some(name, |d, name| d.child(icon(name, 22., fg)))
        .child(label)
}

pub fn chip(
    t: &Theme,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on: bool,
) -> Stateful<Div> {
    let label = label.into();
    button(t, id, label.clone())
        .aria_selected(on)
        .h(px(38.))
        .px(px(14.))
        .flex_none()
        .flex()
        .items_center()
        .rounded_full()
        .text_size(px(14.))
        .font_weight(SEMIBOLD)
        .whitespace_nowrap()
        .border_1()
        .map(|d| {
            if on {
                d.bg(t.sel).text_color(t.onsel).border_color(t.sel)
            } else {
                d.bg(t.tonal).text_color(t.ink).border_color(t.line)
            }
        })
        .child(label)
}

pub fn avatar(who: &Address, size: f32) -> Div {
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(hex(crate::format::colour(who)))
        .text_color(white())
        .text_size(px((size * 0.33).round()))
        .font_weight(SEMIBOLD)
        .child(crate::format::initials(who))
}

/// A tinted circle with an icon.
pub fn disc(name: &str, color: Hsla, size: f32) -> Div {
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(color.opacity(0.14))
        .child(icon(name, (size * 0.52).round(), color))
}

pub fn tag(label: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .h(px(24.))
        .px(px(10.))
        .flex_none()
        .flex()
        .items_center()
        .rounded_full()
        .bg(color.opacity(0.15))
        .text_color(color)
        .text_size(px(12.))
        .font_weight(SEMIBOLD)
        .whitespace_nowrap()
        .child(label.into())
}

pub fn switch(t: &Theme, id: impl Into<ElementId>, label: &'static str, on: bool) -> Stateful<Div> {
    button(t, id, label)
        .role(Role::Switch)
        .aria_toggled(on.into())
        .w(px(52.))
        .h(px(32.))
        .p(px(3.))
        .flex_none()
        .flex()
        .items_center()
        .rounded_full()
        .border_1()
        .map(|d| {
            if on {
                d.bg(t.pri).border_color(t.pri).justify_end()
            } else {
                d.bg(t.tonal).border_color(t.line).justify_start()
            }
        })
        .child(
            div()
                .size(px(24.))
                .rounded_full()
                .bg(if on { t.onpri } else { t.line }),
        )
}

/// A labelled text field in the form style.
pub fn field(t: &Theme, label: &'static str, state: &Entity<InputState>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(5.))
        .child(
            div()
                .px(px(4.))
                .text_size(px(12.))
                .font_weight(MEDIUM)
                .text_color(t.mut_)
                .child(label),
        )
        .child(
            div()
                .h(px(48.))
                .px(px(6.))
                .flex()
                .items_center()
                .rounded(px(18.))
                .border_1()
                .border_color(t.line)
                .bg(t.bg)
                .text_size(px(15.))
                .child(Input::new(state).appearance(false).aria_label(label)),
        )
}

pub fn rule(t: &Theme) -> Div {
    div().h(px(1.)).flex_none().mx(px(18.)).bg(t.out)
}
