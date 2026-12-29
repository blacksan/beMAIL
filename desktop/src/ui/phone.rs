//! "Set up a phone": the accounts and settings as a QR code for beMAIL on Android.

use std::collections::HashSet;

use bemail_engine::AccountId;
use gpui_kit::base::FocusTrapElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Bounds, Context, Div, MouseButton, Role, Stateful, Window, black, canvas, div,
    fill, point, px, size, white,
};

use super::widgets::{Kind, MEDIUM, SEMIBOLD, button, card, pill};
use super::{Mail, Overlay};
use crate::icons::icon;
use crate::transfer::{self, BORDER, Code, Squares};

/// The panel while it is open.
pub struct Phone {
    /// Accounts the phone would take: id, name and address.
    pub accounts: Vec<(AccountId, String, String)>,
    /// Unticked by the user.
    pub off: HashSet<AccountId>,
    /// Accounts it would refuse, as lines to show.
    pub left_out: Vec<String>,
    pub code: Code,
}

impl Phone {
    fn message(&self) -> &'static str {
        match self.code {
            Code::Ready { .. } => {
                "On the phone, open beMAIL, tap Add account and then Scan a code."
            }
            Code::TooMuch if self.accounts.len() - self.off.len() > 1 => {
                "That is more than one code can hold. Choose fewer accounts, and then do the others."
            }
            Code::TooMuch => "This account is more than one code can hold.",
            Code::Nothing if !self.accounts.is_empty() => "Choose at least one account.",
            Code::Nothing if !self.left_out.is_empty() => {
                "None of your accounts can go in the code."
            }
            Code::Nothing => "There is no account to share yet.",
        }
    }
}

/// Dark on white with its border whatever the theme, each square a whole number of
/// device pixels. Returns the box and its side.
fn code_box(squares: &Squares, budget: f32, scale: f32) -> (Stateful<Div>, f32) {
    let across = squares.width + 2 * BORDER;
    let cell = (budget * scale / across as f32).floor().max(1.) / scale;
    let side = cell * across as f32;
    let runs: Vec<_> = squares.runs().collect();
    let paint = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let scale = window.scale_factor();
            let snap = |v: f32| (v * scale).round() / scale;
            let left = snap(f32::from(bounds.origin.x)) + BORDER as f32 * cell;
            let top = snap(f32::from(bounds.origin.y)) + BORDER as f32 * cell;
            for &(x, y, len) in &runs {
                window.paint_quad(fill(
                    Bounds::new(
                        point(px(left + x as f32 * cell), px(top + y as f32 * cell)),
                        size(px(len as f32 * cell), px(cell)),
                    ),
                    black(),
                ));
            }
        },
    )
    .size_full();
    let element = div()
        .id("phone-code")
        .role(Role::Image)
        .aria_label("Code with your account settings")
        .size(px(side))
        .flex_none()
        .rounded(px(12.))
        .bg(white())
        .child(paint);
    (element, side)
}

impl Mail {
    pub fn set_up_phone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut accounts = Vec::new();
        let mut left_out = Vec::new();
        for account in &self.accounts {
            let settings = &account.settings;
            match transfer::refusal(settings) {
                None => {
                    accounts.push((account.id, settings.name.clone(), settings.email.clone()));
                }
                Some(why) => left_out.push(format!("Left out: {}, because {why}.", settings.name)),
            }
        }
        let mut phone = Phone {
            accounts,
            off: HashSet::new(),
            left_out,
            code: Code::Nothing,
        };
        self.make_code(&mut phone);
        self.overlay = Some(Overlay::Phone(Box::new(phone)));
        window.focus(&self.overlay_focus, cx);
        cx.notify();
    }

    fn make_code(&self, phone: &mut Phone) {
        let chosen: Vec<_> = phone
            .accounts
            .iter()
            .filter(|(id, ..)| !phone.off.contains(id))
            .filter_map(|(id, ..)| self.account(*id).map(|a| &a.settings))
            .collect();
        phone.code = Code::new(
            &chosen,
            self.settings.theme,
            self.settings.check_every_minutes,
        );
    }

    /// Puts an account in the code, or takes it out.
    pub fn toggle_phone_account(&mut self, id: AccountId, cx: &mut Context<Self>) {
        let Some(Overlay::Phone(mut phone)) = self.overlay.take() else {
            return;
        };
        if !phone.off.remove(&id) {
            phone.off.insert(id);
        }
        self.make_code(&mut phone);
        self.overlay = Some(Overlay::Phone(phone));
        cx.notify();
    }

    pub(super) fn phone_layer(
        &self,
        phone: &Phone,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme;
        let budget = (f32::from(window.viewport_size().height) - 96.).clamp(160., 496.);

        let code = match &phone.code {
            Code::Ready { squares, .. } => code_box(squares, budget, window.scale_factor()).0,
            _ => div()
                .id("phone-no-code")
                .size(px(budget))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(12.))
                .bg(t.tonal)
                .child(icon("qr", 72., t.mut_)),
        };

        let rows = (phone.accounts.len() > 1).then(|| {
            phone.accounts.iter().map(|(id, name, email)| {
                let id = *id;
                let on = !phone.off.contains(&id);
                let tick = div()
                    .size(px(22.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(7.))
                    .border_2()
                    .border_color(if on { t.pri } else { t.line })
                    .when(on, |d| d.bg(t.pri).child(icon("line-check", 16., t.onpri)));
                button(&t, ("phone-account", id as u64), format!("{name}, {email}"))
                    .role(Role::CheckBox)
                    .aria_toggled(on.into())
                    .debug_selector(move || format!("phone-account-{id}"))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .px(px(8.))
                    .py(px(5.))
                    .rounded(px(12.))
                    .hover(|s| s.bg(t.tonal))
                    .child(tick)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.))
                                    .font_weight(SEMIBOLD)
                                    .child(name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .text_color(t.mut_)
                                    .child(email.clone()),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_phone_account(id, cx)))
            })
        });
        let list = div()
            .id("phone-accounts")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.))
            .when_some(rows, |d, rows| {
                d.child(
                    div()
                        .px(px(8.))
                        .text_size(px(12.))
                        .font_weight(MEDIUM)
                        .text_color(t.mut_)
                        .child("In the code"),
                )
                .children(rows)
            })
            .children(phone.left_out.iter().map(|line| {
                div()
                    .flex_none()
                    .px(px(8.))
                    .py(px(3.))
                    .text_size(px(12.))
                    .text_color(t.err)
                    .child(line.clone())
            }));

        let message = phone.message();
        let details =
            div()
                .w(px(300.))
                .h(px(budget))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(SEMIBOLD)
                        .child("Set up a phone"),
                )
                .child(
                    div()
                        .id("phone-message")
                        .role(Role::Status)
                        .aria_label(message)
                        .text_size(px(15.))
                        .child(message),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .child(icon("lock", 20., t.good))
                        .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .text_color(t.mut_)
                            .child(
                                "Passwords are not in the code: you type each one on the phone. \
                                 It does show your addresses and server names, so do not post a \
                                 picture of it.",
                            ),
                    ),
                )
                .child(list)
                .child(div().flex().justify_end().child(
                    pill(&t, "phone-close", "Close", None, Kind::Tonal).on_click(
                        cx.listener(|this, _, window, cx| this.close_overlay(window, cx)),
                    ),
                ));

        let dialog = card(&t)
            .id("phone-dialog")
            .role(Role::Dialog)
            .aria_label("Set up a phone")
            .key_context("Menu")
            .p(px(24.))
            .flex()
            .gap(px(22.))
            .shadow(t.lift())
            .text_color(t.ink)
            .child(
                div()
                    .size(px(budget))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(code),
            )
            .child(details)
            // Tab stays among the dialog's own controls.
            .focus_trap("phone-dialog", &self.overlay_focus);

        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.45))
            .child(dialog)
            .into_any_element()
    }
}
