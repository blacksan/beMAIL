//! App name, search pill and (on Windows and Linux) the window buttons.

use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Decorations, Div, MouseButton, Window, WindowControlArea, div, img, px};

use super::Mail;
use super::widgets::{SEMIBOLD, round};
use crate::icons::{icon, mark};

pub const HEIGHT: f32 = 60.;

impl Mail {
    pub(super) fn title_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let mac = cfg!(target_os = "macos");
        // Where the desktop draws its own decorations, a second set would be wrong.
        let own_buttons = cfg!(windows)
            || (cfg!(target_os = "linux")
                && matches!(window.window_decorations(), Decorations::Client { .. }));
        let drag = |area: Div| {
            area.window_control_area(WindowControlArea::Drag)
                .on_mouse_down(MouseButton::Left, |event, window, _| {
                    if cfg!(target_os = "linux") {
                        if event.click_count == 2 {
                            window.zoom_window();
                        } else {
                            window.start_window_move();
                        }
                    }
                })
        };
        let name = drag(div().flex_1().h_full().flex().items_center().gap(px(12.)))
            // The traffic lights sit here on macOS.
            .pl(px(if mac { 84. } else { 20. }))
            .text_size(px(15.))
            .font_weight(SEMIBOLD)
            .child(img(mark()).size(px(30.)))
            .child("beMAIL");

        let search = div()
            .w(px(460.))
            .h(px(44.))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(16.))
            .rounded_full()
            .bg(t.s1)
            .border_1()
            .border_color(t.out)
            .text_size(px(14.))
            .child(icon("line-search", 20., t.mut_))
            .child(
                div()
                    .flex_1()
                    .child(Input::new(&self.search).appearance(false)),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(SEMIBOLD)
                    .text_color(t.mut_)
                    .child(if mac { "⌘K" } else { "Ctrl+K" }),
            );

        let mut right = drag(div().flex_1().h_full().flex().items_center().justify_end())
            .pr(px(14.))
            .gap(px(10.))
            .child(
                round("theme", 30., t.tonal)
                    .child(icon("settings", 18., t.ink))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_theme(cx))),
            );
        if own_buttons {
            let button = |name: &'static str, area| {
                round(name, 28., t.tonal)
                    .occlude()
                    .window_control_area(area)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(icon(name, 14., t.ink))
            };
            right = right
                .gap(px(16.))
                .child(
                    button("win-min", WindowControlArea::Min)
                        .on_click(|_, window, _| window.minimize_window()),
                )
                .child(
                    button("win-max", WindowControlArea::Max)
                        .on_click(|_, window, _| window.zoom_window()),
                )
                .child(
                    button("win-close", WindowControlArea::Close)
                        .on_click(|_, window, _| window.remove_window()),
                );
        }

        div()
            .h(px(HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .child(name)
            .child(search)
            .child(right)
    }
}
