//! The reply window. Plain text only; formatting is not part of the spike.

use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Context, Entity, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px,
    size,
};

use crate::app::Mail;
use crate::icons::icon;
use crate::theme::Theme;

#[derive(Default)]
pub struct Draft {
    pub title: &'static str,
    pub to: String,
    pub subject: String,
    pub body: String,
    pub message: Option<i64>,
}

struct Compose {
    theme: Theme,
    title: &'static str,
    message: Option<i64>,
    to: Entity<InputState>,
    subject: Entity<InputState>,
    body: Entity<TextareaState>,
    main: Entity<Mail>,
}

pub fn open(draft: Draft, theme: Theme, main: Entity<Mail>, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(700.), px(640.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(format!("beMAIL: {}", draft.title).into()),
            ..Default::default()
        }),
        window_min_size: Some(size(px(480.), px(420.))),
        app_id: Some("bemail-spike".into()),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        cx.new(|cx| Compose::new(draft, theme, main, window, cx))
    })
    .detach_and_log_err(cx);
}

impl Compose {
    fn new(
        draft: Draft,
        theme: Theme,
        main: Entity<Mail>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let to = cx.new(|cx| InputState::new(window, cx).default_value(draft.to));
        let subject = cx.new(|cx| InputState::new(window, cx).default_value(draft.subject));
        let body = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("Write your message")
                .default_value(draft.body)
        });
        body.update(cx, |body, cx| body.focus(window, cx));
        Self {
            theme,
            title: draft.title,
            message: draft.message,
            to,
            subject,
            body,
            main,
        }
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let body = self.body.read(cx).value().trim().to_string();
        if body.is_empty() {
            return;
        }
        let (message, main) = (self.message, self.main.clone());
        // The main window holds the text fields, so update it through its own window.
        let target = cx
            .windows()
            .into_iter()
            .find(|w| *w != window.window_handle());
        cx.defer(move |cx| {
            if let Some(target) = target {
                target
                    .update(cx, |_, window, cx| {
                        main.update(cx, |mail, cx| {
                            mail.record_sent(message, body, message.is_some(), window, cx)
                        })
                    })
                    .ok();
            }
        });
        window.remove_window();
    }
}

impl Render for Compose {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let field = |label: &'static str, state: &Entity<InputState>| {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .min_h(px(52.))
                .px(px(18.))
                .child(
                    div()
                        .w(px(52.))
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(t.mut_)
                        .child(label),
                )
                .child(div().flex_1().child(Input::new(state).appearance(false)))
        };
        let card = || {
            div()
                .bg(t.s1)
                .rounded(px(24.))
                .border_1()
                .border_color(t.out)
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(14.))
            .p(px(16.))
            .bg(t.bg)
            .text_color(t.ink)
            .text_size(px(15.))
            .font_family(crate::FONT)
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(18.))
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(self.title),
                    )
                    .child(
                        div()
                            .id("compose-send")
                            .h(px(48.))
                            .px(px(20.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .rounded_full()
                            .bg(t.pri)
                            .text_color(t.onpri)
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .child(icon("send", 22., t.onpri))
                            .child("Send")
                            .on_click(cx.listener(|this, _, window, cx| this.send(window, cx))),
                    ),
            )
            .child(
                card()
                    .py(px(2.))
                    .child(field("To", &self.to))
                    .child(div().h(px(1.)).mx(px(18.)).bg(t.out))
                    .child(field("Subject", &self.subject)),
            )
            .child(
                card()
                    .flex_1()
                    .min_h_0()
                    .p(px(12.))
                    .child(Textarea::new(&self.body).h_full().appearance(false)),
            )
    }
}
