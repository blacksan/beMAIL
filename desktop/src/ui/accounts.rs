//! The accounts screen: the list, the provider choice and the form. The password lives in
//! its masked field and goes to the engine as a `Secret`; it is kept nowhere else.

use bemail_engine::{Account, AccountId, AccountKind, Error, Secret, Security, SyncState};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Div, Entity, EventEmitter, Role, Stateful, Subscription, Window, div, img, px,
};

use super::widgets::{Kind, MEDIUM, SEMIBOLD, button, card, disc, field, pill, rule, switch, tag};
use crate::accountform::{Form, refused};
use crate::icons::{icon, mark};
use crate::service::{self, Service};
use crate::theme::Theme;

pub enum AccountsEvent {
    /// Back to the mail.
    Done,
    /// Something was saved.
    Changed,
    AskRemove(AccountId, String),
    SetUpPhone,
}

pub enum Mode {
    Choose,
    Form(Box<Form>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    #[default]
    Idle,
    Busy(&'static str),
    Error(String),
    Done(String),
}

struct Fields {
    email: Entity<InputState>,
    password: Entity<InputState>,
    name: Entity<InputState>,
    display_name: Entity<InputState>,
    username: Entity<InputState>,
    incoming: Entity<InputState>,
    incoming_port: Entity<InputState>,
    outgoing: Entity<InputState>,
    outgoing_port: Entity<InputState>,
}

pub struct Accounts {
    service: Service,
    theme: Theme,
    pub default_interval: u32,
    accounts: Vec<Account>,
    pub mode: Mode,
    pub status: Status,
    /// What the engine had to say about accounts.
    pub notices: std::collections::HashMap<AccountId, String>,
    warning: Option<String>,
    fields: Fields,
    /// Bumped whenever the form changes hands, so late answers are dropped.
    generation: u64,
    /// The address whose servers were last looked up.
    looked_up: String,
    show_password: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<AccountsEvent> for Accounts {}

impl Accounts {
    pub fn new(
        service: Service,
        theme: Theme,
        default_interval: u32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut input = |placeholder: &'static str, masked: bool| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .masked(masked)
            })
        };
        let fields = Fields {
            email: input("name@example.com", false),
            password: input("Password", true),
            name: input("Shown in the sidebar", false),
            display_name: input("Your name, as others see it", false),
            username: input("Same as the email address", false),
            incoming: input("imap.example.com", false),
            incoming_port: input("", false),
            outgoing: input("smtp.example.com", false),
            outgoing_port: input("", false),
        };
        let mut subscriptions =
            vec![
                cx.subscribe_in(&fields.email, window, |this, _, event, window, cx| {
                    if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        this.look_up(window, cx);
                    }
                }),
            ];
        subscriptions.push(cx.subscribe_in(
            &fields.password,
            window,
            |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.submit(window, cx);
                }
            },
        ));
        Self {
            service,
            theme,
            default_interval,
            accounts: Vec::new(),
            mode: Mode::Choose,
            status: Status::Idle,
            notices: Default::default(),
            warning: None,
            fields,
            generation: 0,
            looked_up: String::new(),
            show_password: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn set_accounts(&mut self, accounts: Vec<Account>, cx: &mut Context<Self>) {
        self.accounts = accounts;
        cx.notify();
    }

    /// Something wrong with this computer, shown above the forms.
    pub fn set_warning(&mut self, warning: String, cx: &mut Context<Self>) {
        self.warning = Some(warning);
        cx.notify();
    }

    fn warning_card(&self) -> Option<Stateful<Div>> {
        let t = self.theme;
        let warning = self.warning.clone()?;
        Some(
            div()
                .id("keychain-warning")
                .role(Role::Status)
                .aria_label(warning.clone())
                .flex_none()
                .px(px(20.))
                .py(px(14.))
                .rounded(px(24.))
                .bg(t.err.opacity(0.14))
                .text_size(px(14.))
                .child(warning),
        )
    }

    pub fn show_choices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        self.mode = Mode::Choose;
        self.status = Status::Idle;
        self.clear_password(window, cx);
        cx.notify();
    }

    fn clear_password(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_field(&self.fields.password.clone(), "", window, cx);
        self.set_password_shown(false, window, cx);
    }

    #[cfg(test)]
    pub fn focus_password(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.fields
            .password
            .update(cx, |field, cx| field.focus(window, cx));
    }

    #[cfg(test)]
    pub fn typed_password(&self, cx: &Context<Self>) -> String {
        self.fields.password.read(cx).value().to_string()
    }

    pub fn set_password_shown(&mut self, show: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.show_password = show;
        self.fields
            .password
            .update(cx, |field, cx| field.set_masked(!show, window, cx));
        cx.notify();
    }

    fn set_field(
        &self,
        field: &Entity<InputState>,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = value.to_string();
        field.update(cx, |field, cx| field.set_value(value, window, cx));
    }

    fn fill(&mut self, form: &Form, window: &mut Window, cx: &mut Context<Self>) {
        let f = &self.fields;
        let values = [
            (&f.email, &form.email),
            (&f.name, &form.name),
            (&f.display_name, &form.display_name),
            (&f.username, &form.username),
            (&f.incoming, &form.incoming.host),
            (&f.incoming_port, &form.incoming.port),
            (&f.outgoing, &form.outgoing.host),
            (&f.outgoing_port, &form.outgoing.port),
        ]
        .map(|(field, value)| (field.clone(), value.clone()));
        for (field, value) in values {
            self.set_field(&field, &value, window, cx);
        }
    }

    /// Copies what is typed into the form. The password is left where it is.
    fn read(&self, form: &mut Form, cx: &Context<Self>) {
        let value = |field: &Entity<InputState>| field.read(cx).value().to_string();
        let f = &self.fields;
        form.email = value(&f.email);
        form.name = value(&f.name);
        form.display_name = value(&f.display_name);
        form.username = value(&f.username);
        form.incoming.host = value(&f.incoming);
        form.incoming.port = value(&f.incoming_port);
        form.outgoing.host = value(&f.outgoing);
        form.outgoing.port = value(&f.outgoing_port);
    }

    /// A provider was picked on the first screen.
    pub fn choose(&mut self, kind: AccountKind, window: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        self.status = Status::Idle;
        match kind {
            // Ask the engine, and show what it says.
            AccountKind::Gmail | AccountKind::Outlook => {
                let mut form = Form::new(kind, self.default_interval);
                let (domain, host) = if kind == AccountKind::Gmail {
                    ("gmail.com", "gmail.com")
                } else {
                    ("outlook.com", "office365.com")
                };
                form.email = format!("sign-in@{domain}");
                form.incoming.host = format!("imap.{host}");
                form.outgoing.host = format!("smtp.{host}");
                let settings = match form.settings() {
                    Ok(settings) => settings,
                    Err(error) => {
                        self.status = Status::Error(error.to_string());
                        cx.notify();
                        return;
                    }
                };
                self.status = Status::Busy("Checking\u{2026}");
                let generation = self.generation;
                let service = self.service.clone();
                cx.spawn(async move |this, cx| {
                    let result = service::network(service, cx, move |s| {
                        // No password: these sign in through the browser.
                        s.test_account(&settings, &Secret::new(String::new()))
                    })
                    .await
                    .and_then(|r| r);
                    this.update(cx, |this, cx| {
                        if generation != this.generation {
                            return;
                        }
                        this.status = Status::Error(match result {
                            Err(error) => error.to_string(),
                            Ok(()) => "Browser sign-in is not available in this version".into(),
                        });
                        cx.notify();
                    })
                    .ok();
                })
                .detach();
            }
            AccountKind::Imap | AccountKind::Pop3 => {
                let form = Form::new(kind, self.default_interval);
                self.looked_up.clear();
                self.fill(&form, window, cx);
                self.clear_password(window, cx);
                self.mode = Mode::Form(Box::new(form));
                self.fields
                    .email
                    .update(cx, |field, cx| field.focus(window, cx));
            }
        }
        cx.notify();
    }

    pub fn edit(&mut self, id: AccountId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account) = self.accounts.iter().find(|a| a.id == id) else {
            return;
        };
        let form = Form::edit(id, &account.settings);
        self.generation += 1;
        self.status = Status::Idle;
        self.looked_up = form.email.clone();
        self.fill(&form, window, cx);
        self.clear_password(window, cx);
        self.mode = Mode::Form(Box::new(form));
        cx.notify();
    }

    /// Asks the engine for this domain's servers.
    pub fn look_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Form(form) = &self.mode else {
            return;
        };
        let email = self.fields.email.read(cx).value().trim().to_string();
        if form.editing.is_some() || !crate::mail::valid_email(&email) || email == self.looked_up {
            return;
        }
        self.looked_up = email.clone();
        let generation = self.generation;
        let service = self.service.clone();
        cx.spawn_in(window, async move |this, cx| {
            let found = service::network(service, cx, move |s| s.discover(&email))
                .await
                .and_then(|r| r);
            this.update_in(cx, |this, window, cx| {
                if generation != this.generation {
                    return;
                }
                let Mode::Form(form) = std::mem::replace(&mut this.mode, Mode::Choose) else {
                    return;
                };
                let mut form = form;
                this.read(&mut form, cx);
                if let Ok(Some(found)) = found {
                    form.discovered(&found);
                    this.fill(&form, window, cx);
                }
                this.mode = Mode::Form(form);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Test and connect, or save the changes.
    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.status, Status::Busy(_)) {
            return;
        }
        let Mode::Form(form) = std::mem::replace(&mut self.mode, Mode::Choose) else {
            return;
        };
        let mut form = form;
        self.read(&mut form, cx);
        let editing = form.editing;
        let settings = form.settings();
        self.mode = Mode::Form(form);
        let settings = match settings {
            Ok(settings) => settings,
            Err(error) => {
                self.status = Status::Error(error.to_string());
                cx.notify();
                return;
            }
        };
        let typed = self.fields.password.read(cx).value();
        let secret = (!typed.is_empty()).then(|| Secret::new(typed.to_string()));
        if editing.is_none() && secret.is_none() {
            self.status = Status::Error("Please enter the password".into());
            cx.notify();
            return;
        }
        self.status = Status::Busy("Testing the connection\u{2026}");
        cx.notify();
        let generation = self.generation;
        let service = self.service.clone();
        let tried = settings.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = service::network(service, cx, move |s| match editing {
                Some(id) => s.update_account(id, settings, secret),
                None => match secret {
                    Some(secret) => s.add_account(settings, secret).map(drop),
                    None => Err(Error::Auth),
                },
            })
            .await
            .and_then(|r| r);
            this.update_in(cx, |this, window, cx| {
                if generation != this.generation {
                    return;
                }
                match result {
                    Ok(()) => {
                        this.show_choices(window, cx);
                        this.status = Status::Done(if editing.is_some() {
                            "Saved".into()
                        } else {
                            "Account added".into()
                        });
                        cx.emit(AccountsEvent::Changed);
                        if editing.is_none() {
                            cx.emit(AccountsEvent::Done);
                        }
                    }
                    Err(Error::Refused { host, reason }) => {
                        this.status = Status::Error(refused(&host, &reason, &tried));
                    }
                    Err(error) => this.status = Status::Error(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn change_form(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Form),
    ) {
        let Mode::Form(form) = std::mem::replace(&mut self.mode, Mode::Choose) else {
            return;
        };
        let mut form = form;
        self.read(&mut form, cx);
        change(&mut form);
        self.fill(&form, window, cx);
        self.mode = Mode::Form(form);
        cx.notify();
    }

    fn status_line(&self) -> Option<Div> {
        let t = self.theme;
        let (text, color, icon_name): (&str, _, _) = match &self.status {
            Status::Idle => return None,
            Status::Busy(text) => (text, t.mut_, "sync"),
            Status::Error(text) => (text, t.err, "about"),
            Status::Done(text) => (text, t.good, "check"),
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(px(14.))
                .font_weight(MEDIUM)
                .text_color(color)
                .child(icon(icon_name, 20., color))
                .child(div().flex_1().min_w_0().child(text.to_string())),
        )
    }

    fn account_list(&self, editing: Option<AccountId>, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let rows = self.accounts.iter().map(|account| {
            let id = account.id;
            let settings = &account.settings;
            let pop = settings.kind == AccountKind::Pop3;
            let color = if pop { t.acc } else { t.pri };
            let state = match &account.state {
                SyncState::New => "Setting up".to_string(),
                SyncState::Syncing { done, total } => format!("Checking, {done} of {total}"),
                SyncState::UpToDate { .. } => "Up to date".into(),
                SyncState::Offline { .. } => "Offline".into(),
                SyncState::Failed(error) => error.to_string(),
            };
            let name = settings.name.clone();
            card(&t)
                .flex_none()
                .when(editing == Some(id), |d| d.border_2().border_color(t.pri))
                .flex()
                .items_center()
                .gap(px(14.))
                .px(px(16.))
                .py(px(12.))
                .child(disc(if pop { "device" } else { "accounts" }, color, 46.))
                .child(
                    button(&t, ("account", id as u64), format!("Edit {name}"))
                        .flex_1()
                        .min_w_0()
                        .rounded(px(12.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .text_size(px(16.))
                                .font_weight(SEMIBOLD)
                                .child(div().truncate().child(settings.name.clone()))
                                .child(tag(settings.kind.label(), color)),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .text_color(t.mut_)
                                .child(settings.email.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(12.))
                                .text_color(t.mut_)
                                .child(state),
                        )
                        .children(self.notices.get(&id).map(|notice| {
                            div()
                                .text_size(px(12.))
                                .text_color(t.err)
                                .child(notice.clone())
                        }))
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.edit(id, window, cx)),
                        ),
                )
                .child(
                    button(&t, ("remove", id as u64), format!("Remove {name}"))
                        .size(px(40.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(t.err.opacity(0.12))
                        .child(icon("trash", 20., t.err))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(AccountsEvent::AskRemove(id, name.clone()))
                        })),
                )
        });
        div()
            .w(px(360.))
            .flex_none()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .px(px(6.))
                    .text_size(px(20.))
                    .font_weight(SEMIBOLD)
                    .child("Accounts"),
            )
            .child(
                div()
                    .id("account-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .children(rows)
                    .child(
                        pill(&t, "add-another", "Add account", Some("add"), Kind::Outline)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.show_choices(window, cx)),
                            ),
                    )
                    .child(
                        pill(
                            &t,
                            "set-up-phone",
                            "Set up a phone",
                            Some("qr"),
                            Kind::Tonal,
                        )
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(AccountsEvent::SetUpPhone))),
                    ),
            )
    }

    fn choices(&self, first_run: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let provider = |ix: usize,
                        kind: AccountKind,
                        mark: Div,
                        title: &'static str,
                        text: &'static str,
                        how: &'static str,
                        cx: &mut Context<Self>| {
            card(&t).flex_1().min_w_0().child(
                button(&t, ("provider", ix), format!("{title}. {text}"))
                    .size_full()
                    .p(px(22.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .rounded(px(24.))
                    .hover(|s| s.bg(t.tonal.opacity(0.5)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(mark)
                            .child(tag(how, t.pri)),
                    )
                    .child(
                        div()
                            .child(div().text_size(px(20.)).font_weight(SEMIBOLD).child(title))
                            .child(div().text_size(px(14.)).text_color(t.mut_).child(text)),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.choose(kind, window, cx)),
                    ),
            )
        };
        let letter = |letter: &'static str| {
            div()
                .size(px(60.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(t.pri.opacity(0.14))
                .text_color(t.pri)
                .text_size(px(28.))
                .font_weight(SEMIBOLD)
                .child(letter)
        };
        let (title, hint) = if first_run {
            (
                "Welcome to beMAIL",
                "Add your first account. Where is your mail?",
            )
        } else {
            ("Add account", "Where is your mail?")
        };
        div()
            .id("choices")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .mx_auto()
                    .w_full()
                    .max_w(px(900.))
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(6.))
                            .py(px(10.))
                            .when(first_run, |d| d.child(img(mark()).size(px(72.))))
                            .child(div().text_size(px(24.)).font_weight(SEMIBOLD).child(title))
                            .child(div().text_size(px(14.)).text_color(t.mut_).child(hint)),
                    )
                    .children(self.warning_card())
                    .children(
                        self.status_line()
                            .map(|line| card(&t).px(px(20.)).py(px(14.)).role_status().child(line)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(16.))
                            .child(provider(
                                0,
                                AccountKind::Gmail,
                                letter("G"),
                                "Gmail",
                                "Gmail and Google Workspace",
                                "Browser sign-in",
                                cx,
                            ))
                            .child(provider(
                                1,
                                AccountKind::Outlook,
                                letter("O"),
                                "Outlook",
                                "Outlook.com, Hotmail, Live and Microsoft 365",
                                "Browser sign-in",
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(16.))
                            .child(provider(
                                2,
                                AccountKind::Imap,
                                disc("cloud", t.pri, 60.),
                                "Other, IMAP",
                                "Synced on every device",
                                "Password",
                                cx,
                            ))
                            .child(provider(
                                3,
                                AccountKind::Pop3,
                                disc("device", t.acc, 60.),
                                "Other, POP3",
                                "Downloaded and kept on this computer",
                                "Password",
                                cx,
                            )),
                    ),
            )
    }

    fn form_view(&self, form: &Form, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let pop = form.kind == AccountKind::Pop3;
        let editing = form.editing.is_some();

        // IMAP or POP3 can only be chosen for a new account.
        let segment = |ix: usize,
                       kind: AccountKind,
                       title: &'static str,
                       text: &'static str,
                       cx: &mut Context<Self>| {
            let on = form.kind == kind;
            button(&t, ("segment", ix), format!("{title}. {text}"))
                .role(Role::Tab)
                .aria_selected(on)
                .flex_1()
                .h(px(56.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .rounded_full()
                .when(on, |d| d.bg(t.sel).text_color(t.onsel))
                .child(div().text_size(px(16.)).font_weight(SEMIBOLD).child(title))
                .child(div().text_size(px(12.)).child(text))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.change_form(window, cx, |form| form.set_kind(kind))
                }))
        };
        let segments = (!editing).then(|| {
            div()
                .mx_auto()
                .w(px(420.))
                .flex()
                .p(px(6.))
                .rounded_full()
                .bg(t.bar)
                .shadow(t.lift())
                .child(segment(
                    0,
                    AccountKind::Imap,
                    "IMAP",
                    "Synced everywhere",
                    cx,
                ))
                .child(segment(
                    1,
                    AccountKind::Pop3,
                    "POP3",
                    "Kept on this device",
                    cx,
                ))
        });

        let heading =
            |text: &'static str| div().text_size(px(18.)).font_weight(SEMIBOLD).child(text);
        let server = |label: &'static str,
                      host: &Entity<InputState>,
                      port: &Entity<InputState>,
                      security: Security,
                      outgoing: bool,
                      cx: &mut Context<Self>| {
            let name = if security == Security::Tls {
                "SSL/TLS"
            } else {
                "STARTTLS"
            };
            div()
                .flex()
                .items_end()
                .gap(px(10.))
                .child(field(&t, label, host))
                .child(
                    div()
                        .w(px(84.))
                        .flex_none()
                        .flex()
                        .child(field(&t, "Port", port)),
                )
                .child(
                    button(
                        &t,
                        ("security", usize::from(outgoing)),
                        format!("{label} encryption: {name}. Press to change."),
                    )
                    .h(px(48.))
                    .w(px(88.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(18.))
                    .bg(t.tonal)
                    .text_size(px(12.))
                    .font_weight(SEMIBOLD)
                    .child(name)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.change_form(window, cx, |form| form.toggle_security(outgoing))
                    })),
                )
        };
        let password_label = if editing {
            "New password (leave empty to keep it)"
        } else {
            "Password"
        };
        let sign_in = card(&t)
            .flex_1()
            .min_w_0()
            .p(px(18.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(heading("Sign-in"))
            .child(field(&t, "Email address", &self.fields.email))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        div()
                            .px(px(4.))
                            .text_size(px(12.))
                            .font_weight(MEDIUM)
                            .text_color(t.mut_)
                            .child(password_label),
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
                            .child(
                                Input::new(&self.fields.password)
                                    .appearance(false)
                                    .aria_label("Password"),
                            )
                            .child({
                                let (name, label) = if self.show_password {
                                    ("line-eye-off", "Hide the password")
                                } else {
                                    ("line-eye", "Show the password")
                                };
                                div()
                                    .id("show-password")
                                    .role(Role::Button)
                                    .aria_label(label)
                                    .flex_none()
                                    .size(px(36.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .cursor_pointer()
                                    .hover(|s| s.bg(t.tonal))
                                    .child(icon(name, 20., t.mut_))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.set_password_shown(!this.show_password, window, cx)
                                    }))
                            }),
                    ),
            )
            .when_some(form.found.clone(), |d, found| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(13.))
                        .text_color(t.good)
                        .child(icon("line-check", 18., t.good))
                        .child(format!("Server settings found for {found}")),
                )
            })
            .child(heading("Servers"))
            .child(server(
                if pop {
                    "Incoming (POP3)"
                } else {
                    "Incoming (IMAP)"
                },
                &self.fields.incoming,
                &self.fields.incoming_port,
                form.incoming.security,
                false,
                cx,
            ))
            .child(server(
                "Outgoing (SMTP)",
                &self.fields.outgoing,
                &self.fields.outgoing_port,
                form.outgoing.security,
                true,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(13.))
                    .text_color(t.good)
                    .child(icon("lock", 18., t.good))
                    .child(form.secure_on_both()),
            );

        let option = |name: &str, title: &'static str, hint: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .px(px(16.))
                .py(px(11.))
                .child(disc(name, t.pri, 44.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_size(px(15.)).font_weight(SEMIBOLD).child(title))
                        .child(div().text_size(px(13.)).text_color(t.mut_).child(hint)),
                )
        };
        // A button that steps through its choices.
        let value = |id: &'static str, label: String| {
            button(&t, id, label.clone())
                .flex_none()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(8.))
                .h(px(36.))
                .rounded_full()
                .text_size(px(14.))
                .font_weight(SEMIBOLD)
                .child(label)
                .child(icon("line-down", 16., t.mut_))
        };
        let mut options = card(&t).py(px(4.));
        if pop {
            options = options
                .child(
                    option(
                        "cloud",
                        "Leave a copy on the server",
                        "So other devices can still download it",
                    )
                    .child(
                        switch(
                            &t,
                            "leave",
                            "Leave a copy on the server",
                            form.leave_on_server,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.change_form(window, cx, |form| {
                                form.leave_on_server = !form.leave_on_server
                            })
                        })),
                    ),
                )
                .child(rule(&t));
            if form.leave_on_server {
                let days = form
                    .delete_after_days
                    .map_or("Never".to_string(), |d| format!("After {d} days"));
                options = options
                    .child(
                        option(
                            "trash",
                            "Remove from server",
                            "Clears old copies to free space",
                        )
                        .child(value("delete-after", days).on_click(
                            cx.listener(|this, _, window, cx| {
                                this.change_form(window, cx, |form| {
                                    form.delete_after_days = match form.delete_after_days {
                                        None => Some(7),
                                        Some(7) => Some(14),
                                        Some(14) => Some(30),
                                        Some(30) => Some(90),
                                        Some(_) => None,
                                    }
                                })
                            }),
                        )),
                    )
                    .child(rule(&t));
            }
        }
        options = options
            .child(
                option("history", "Check for new mail", "While beMAIL is open").child(
                    value(
                        "interval",
                        format!("Every {} min", form.check_every_minutes),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.change_form(window, cx, |form| {
                            form.check_every_minutes = crate::settings::CHECK_CHOICES
                                .into_iter()
                                .find(|m| *m > form.check_every_minutes)
                                .unwrap_or(crate::settings::CHECK_CHOICES[0])
                        })
                    })),
                ),
            )
            .child(rule(&t))
            .child(
                option(
                    "inbox",
                    "Show in All inboxes",
                    "Mix with your other accounts",
                )
                .child(
                    switch(&t, "in-all", "Show in All inboxes", form.in_all_inboxes).on_click(
                        cx.listener(|this, _, window, cx| {
                            this.change_form(window, cx, |form| {
                                form.in_all_inboxes = !form.in_all_inboxes
                            })
                        }),
                    ),
                ),
            );

        let names = card(&t)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(field(&t, "Account name", &self.fields.name))
                    .child(field(&t, "Your name", &self.fields.display_name)),
            )
            .child(field(&t, "User name", &self.fields.username));

        let note =
            pop.then(|| {
                card(&t)
                    .px(px(18.))
                    .py(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(disc("device", t.acc, 44.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(SEMIBOLD)
                                    .child("This mail lives on this computer"),
                            )
                            .child(div().text_size(px(13.)).text_color(t.mut_).child(
                                "POP3 has no folders or read status to sync to other devices.",
                            )),
                    )
            });

        let submit_label = if editing {
            "Test and save"
        } else {
            "Test and connect"
        };
        let footer = div()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(10.))
            .child(div().flex_1().min_w_0().children(self.status_line()))
            .child(
                pill(&t, "cancel", "Cancel", None, Kind::Tonal)
                    .on_click(cx.listener(|this, _, window, cx| this.show_choices(window, cx))),
            )
            .child(
                pill(&t, "connect", submit_label, Some("check"), Kind::Primary)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            );

        div()
            .id("form")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(12.))
            .children(self.warning_card())
            .children(segments)
            .child(
                div()
                    .id("form-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(14.))
                            .child(sign_in)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(12.))
                                    .child(options)
                                    .child(names)
                                    .children(note),
                            ),
                    ),
            )
            .child(footer)
    }
}

trait StatusRole {
    fn role_status(self) -> Stateful<Div>;
}

impl StatusRole for Div {
    fn role_status(self) -> Stateful<Div> {
        self.id("account-status").role(Role::Status)
    }
}

impl Render for Accounts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let first_run = self.accounts.is_empty();
        let editing = match &self.mode {
            Mode::Form(form) => form.editing,
            Mode::Choose => None,
        };
        let right = match &self.mode {
            Mode::Choose => self.choices(first_run, cx),
            Mode::Form(form) => {
                let form = form.clone();
                self.form_view(&form, cx)
            }
        };
        let t = self.theme;
        div()
            .size_full()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .gap(px(16.))
            .text_color(t.ink)
            .font_family(crate::FONT)
            .when(!first_run, |d| d.child(self.account_list(editing, cx)))
            .child(right)
    }
}
