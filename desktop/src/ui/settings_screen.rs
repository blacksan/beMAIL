//! Settings and the list of keyboard shortcuts.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Stateful, div, px};

use super::widgets::{MEDIUM, SEMIBOLD, card, chip, disc, pill, rule, switch};
use super::{Mail, SHORTCUTS, calendar};
use crate::settings::{CHECK_CHOICES, ThemeChoice, UNDO_CHOICES};

/// Where the calendars are among the parts of the page.
pub const CALENDARS: usize = 2;

impl Mail {
    fn setting(&self, icon: &str, title: &'static str, hint: &'static str) -> Div {
        let t = self.theme;
        div()
            .flex()
            .items_center()
            .gap(px(14.))
            .px(px(18.))
            .py(px(12.))
            .child(disc(icon, t.pri, 44.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(16.)).font_weight(SEMIBOLD).child(title))
                    .child(div().text_size(px(13.)).text_color(t.mut_).child(hint)),
            )
    }

    pub fn set_check_interval(&mut self, minutes: u32, cx: &mut Context<Self>) {
        self.settings.check_every_minutes = minutes;
        self.save_settings(cx);
        self.accounts_view
            .update(cx, |view, _| view.default_interval = minutes);
        let accounts = self.accounts.clone();
        self.change_slowly(cx, move |s| {
            for account in accounts {
                let mut settings = account.settings;
                settings.check_every_minutes = minutes;
                s.update_account(account.id, settings, None)?;
            }
            Ok(())
        });
        cx.notify();
    }

    /// Whether the mail server is asked for recipients.
    pub fn toggle_directory(&mut self, cx: &mut Context<Self>) {
        self.settings.search_directory = !self.settings.search_directory;
        self.save_settings(cx);
        cx.notify();
    }

    pub(super) fn settings_screen(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let s = self.settings.clone();
        let choices = || div().flex().flex_none().gap(px(6.));
        let themes = [
            (ThemeChoice::System, "System"),
            (ThemeChoice::Light, "Light"),
            (ThemeChoice::Dark, "Dark"),
        ];
        let general = card(&t)
            .py(px(4.))
            .child(
                self.setting("options", "Theme", "HTML mail stays on a light sheet")
                    .child(choices().children(themes.into_iter().enumerate().map(
                        |(ix, (value, label))| {
                            chip(&t, ("theme", ix), label, s.theme == value).on_click(cx.listener(
                                move |this, _, window, cx| this.set_theme_choice(value, window, cx),
                            ))
                        },
                    ))),
            )
            .child(rule(&t))
            .child(
                self.setting("history", "Check for new mail", "Minutes between checks")
                    .child(choices().children(CHECK_CHOICES.into_iter().map(|minutes| {
                        chip(
                            &t,
                            ("every", minutes as usize),
                            minutes.to_string(),
                            s.check_every_minutes == minutes,
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.set_check_interval(minutes, cx)),
                        )
                    }))),
            )
            .child(rule(&t))
            .child(
                self.setting(
                    "send",
                    "Undo send",
                    "Seconds a message waits before it leaves",
                )
                .child(choices().children(UNDO_CHOICES.into_iter().map(|seconds| {
                    let label = if seconds == 0 {
                        "Off".to_string()
                    } else {
                        seconds.to_string()
                    };
                    chip(
                        &t,
                        ("undo-seconds", seconds as usize),
                        label,
                        s.undo_send_seconds == seconds,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.undo_send_seconds = seconds;
                        this.save_settings(cx);
                        cx.notify();
                    }))
                }))),
            )
            .child(rule(&t))
            .child(
                self.setting(
                    "line-search",
                    "Suggest from the directory",
                    "What you type in To, Cc and Bcc is looked up on the mail server you send from, if it is a Zimbra server",
                )
                .child(
                    switch(
                        &t,
                        "search-directory",
                        "Suggest from the directory",
                        s.search_directory,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_directory(cx))),
                ),
            )
            .child(rule(&t))
            .child(
                self.setting(
                    "cloud",
                    "Show remote images",
                    "Off: senders cannot tell that you opened their mail",
                )
                .child(
                    switch(
                        &t,
                        "remote-images",
                        "Show remote images",
                        s.show_remote_images,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings.show_remote_images = !this.settings.show_remote_images;
                        this.save_settings(cx);
                        cx.notify();
                    })),
                ),
            )
            .child(rule(&t))
            .child(
                self.setting("inbox", "Notifications", "Tell me when new mail arrives")
                    .child(
                        switch(&t, "notifications", "Notifications", s.notifications).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.settings.notifications = !this.settings.notifications;
                                this.save_settings(cx);
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(rule(&t))
            .child(
                self.setting(
                    "calendar",
                    "Calendar reminders",
                    "Ring while beMAIL is open, for events that have a reminder",
                )
                .child(
                    switch(&t, "reminders", "Calendar reminders", s.reminders).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.settings.reminders = !this.settings.reminders;
                            this.save_settings(cx);
                            cx.notify();
                        }),
                    ),
                ),
            )
            .child(rule(&t))
            .child(
                self.setting("accounts", "Accounts", "Add, change or remove accounts")
                    .child(
                        pill(
                            &t,
                            "manage-accounts",
                            "Manage",
                            None,
                            super::widgets::Kind::Tonal,
                        )
                        .on_click(
                            cx.listener(|this, _, window, cx| this.show_accounts(window, cx)),
                        ),
                    ),
            )
            .child(rule(&t))
            .child(
                self.setting(
                    "qr",
                    "Set up a phone",
                    "A code for beMAIL on Android, without passwords",
                )
                .child(
                    pill(
                        &t,
                        "settings-phone",
                        "Show code",
                        None,
                        super::widgets::Kind::Tonal,
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.set_up_phone(window, cx))),
                ),
            );

        let shortcuts =
            card(&t)
                .p(px(18.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .text_size(px(13.))
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(SEMIBOLD)
                        .child("Keyboard shortcuts"),
                )
                .children(SHORTCUTS.iter().chain(calendar::SHORTCUTS).map(
                    |(combination, does)| {
                        div()
                            .flex()
                            .gap(px(12.))
                            .child(div().flex_1().child(*does))
                            .child(
                                div()
                                    .text_color(t.mut_)
                                    .font_weight(MEDIUM)
                                    .child(written(combination)),
                            )
                    },
                ));

        let part = || div().flex_none().mx_auto().w_full().max_w(px(760.));
        div()
            .id("settings")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.settings_scroll)
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(
                part()
                    .px(px(6.))
                    .text_size(px(24.))
                    .font_weight(SEMIBOLD)
                    .child("Settings"),
            )
            .child(part().child(general))
            .child(part().child(self.calendar_settings.clone()))
            .child(part().child(shortcuts))
    }
}

/// A key binding as people write it: "mod-shift-r" becomes "Ctrl+Shift+R".
fn written(keys: &str) -> String {
    let m = if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    };
    let capital = |word: &str| {
        let mut letters = word.chars();
        letters.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(letters).collect()
        })
    };
    keys.split(' ')
        .map(|part| {
            part.split('-')
                .map(|key| if key == "mod" { m.into() } else { capital(key) })
                .collect::<Vec<_>>()
                .join("+")
        })
        .collect::<Vec<_>>()
        .join(" ")
}
