//! Small pieces shared by the panes.

use gpui_kit::prelude::*;
use gpui_kit::{Div, ElementId, FontWeight, Hsla, SharedString, Stateful, div, px, white};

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

pub fn round(id: impl Into<ElementId>, size: f32, bg: Hsla) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(bg)
        .cursor_pointer()
        .hover(|s| s.opacity(0.85))
}

pub fn icon_button(
    id: impl Into<ElementId>,
    name: &str,
    size: f32,
    bg: Hsla,
    color: Hsla,
) -> Stateful<Div> {
    round(id, size, bg).child(icon(name, 24., color))
}

pub fn avatar(sender: &str, colour: u32, size: f32) -> Div {
    let initials: String = sender
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect();
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(hex(colour))
        .text_color(white())
        .text_size(px((size * 0.33).round()))
        .font_weight(SEMIBOLD)
        .child(initials)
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
        .child(label.into())
}
