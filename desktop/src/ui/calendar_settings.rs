//! The calendars part of Settings: which accounts have one, which calendars show and
//! where new events go. After the Android app's `CalendarsScreen`.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use bemail_engine::{Account, AccountId, CalendarInfo, CalendarState, Result, Timestamp};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, Entity, EventEmitter, Role, Subscription, Window, div, px};
use jiff::tz::TimeZone;

use super::widgets::{Kind, MEDIUM, SEMIBOLD, card, chip, disc, field, pill, rule, switch};
use crate::service::{self, AppService, Service};
use crate::theme::{Theme, hex};

/// How long looking on the servers may take before the answer is left to arrive by itself.
const LOOK: Duration = Duration::from_secs(30);

pub enum CalendarSettingsEvent {
    /// Something could not be done.
    Failed(String),
    UpdatePassword(AccountId),
}

#[derive(Clone, Debug)]
struct AccountCalendars {
    account: AccountId,
    name: String,
    email: String,
    state: CalendarState,
    /// The address given by hand, or empty.
    address: String,
    calendars: Vec<CalendarInfo>,
}

struct Address {
    field: Entity<InputState>,
    /// What the field was last filled with.
    stored: String,
    wrong: bool,
    _changes: Subscription,
}

pub struct CalendarSettings {
    service: Service,
    theme: Theme,
    accounts: Vec<AccountCalendars>,
    addresses: HashMap<AccountId, Address>,
    /// Accounts whose address field was asked for.
    open: HashSet<AccountId>,
    looking: bool,
    generation: u64,
}

impl EventEmitter<CalendarSettingsEvent> for CalendarSettings {}

/// An https address with a host, or `None`.
fn calendar_address(typed: &str) -> Option<String> {
    let text = typed.trim();
    let rest = match text.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => rest,
        Some(_) => return None,
        None => text,
    };
    let server = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = match server.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() => host,
        Some(_) => return None,
        None => server,
    };
    // A name and password in the address would end up in places where they show.
    let odd = |c: char| c.is_whitespace() || matches!(c, '@' | '\\' | '"' | '<' | '>');
    (!host.is_empty() && !rest.contains(char::is_whitespace) && !server.contains(odd))
        .then(|| format!("https://{rest}"))
}

fn state_words(state: &CalendarState, now: Timestamp, zone: &TimeZone) -> String {
    match state {
        CalendarState::Off => "Off".into(),
        CalendarState::New => "Not checked yet".into(),
        CalendarState::NotFound => "No calendar found on the server".into(),
        CalendarState::UpToDate { .. } => "Up to date".into(),
        CalendarState::Offline { since } => {
            format!(
                "Offline since {}",
                crate::format::list_time(*since, now, zone)
            )
        }
        CalendarState::NeedsPassword => "The password was not accepted".into(),
        CalendarState::Failed { text } => text.clone(),
    }
}

fn read(service: &dyn AppService) -> Result<Vec<AccountCalendars>> {
    let calendars = service.calendars()?;
    service
        .accounts()?
        .into_iter()
        .map(|Account { id, settings, .. }| {
            Ok(AccountCalendars {
                account: id,
                name: settings.name,
                email: settings.email,
                state: service.calendar_state(id)?,
                address: service.calendar_url(id)?.unwrap_or_default(),
                calendars: calendars
                    .iter()
                    .filter(|c| c.account == id)
                    .cloned()
                    .collect(),
            })
        })
        .collect()
}

impl CalendarSettings {
    pub fn new(service: Service, theme: Theme) -> Self {
        Self {
            service,
            theme,
            accounts: Vec::new(),
            addresses: HashMap::new(),
            open: HashSet::new(),
            looking: false,
            generation: 0,
        }
    }

    pub fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    #[cfg(test)]
    pub fn shown(&self) -> usize {
        let calendars = self.accounts.iter().flat_map(|a| &a.calendars);
        calendars.filter(|c| c.shown).count()
    }

    #[cfg(test)]
    pub fn give_address(
        &mut self,
        id: AccountId,
        address: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = self.addresses[&id].field.clone();
        field.update(cx, |field, cx| {
            field.set_value(address.to_string(), window, cx)
        });
        self.use_address(id, cx);
    }

    /// Reads it all again, as after `Event::CalendarChanged` or `Event::AccountsChanged`.
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let task = service::disk(&self.service, cx, read);
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                if generation != this.generation {
                    return;
                }
                match result {
                    Ok(accounts) => this.fill(accounts, window, cx),
                    // An account removed while reading: its event leads here again.
                    Err(bemail_engine::Error::NotFound) => {}
                    Err(error) => cx.emit(CalendarSettingsEvent::Failed(error.to_string())),
                }
            })
            .ok();
        })
        .detach();
    }

    fn fill(
        &mut self,
        accounts: Vec<AccountCalendars>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.addresses
            .retain(|id, _| accounts.iter().any(|a| a.account == *id));
        for account in &accounts {
            let id = account.account;
            let stored = account.address.clone();
            if let Some(address) = self.addresses.get_mut(&id) {
                if address.stored != stored {
                    address.stored = stored.clone();
                    address
                        .field
                        .update(cx, |field, cx| field.set_value(stored, window, cx));
                }
                continue;
            }
            let field = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("https://mail.example.com/dav/")
                    .default_value(stored.clone())
            });
            let changes = cx.subscribe(&field, move |this, _, event, cx| match event {
                InputEvent::PressEnter { .. } => this.use_address(id, cx),
                InputEvent::Change => {
                    if let Some(address) = this.addresses.get_mut(&id) {
                        address.wrong = false;
                    }
                    cx.notify();
                }
                _ => {}
            });
            self.addresses.insert(
                id,
                Address {
                    field,
                    stored,
                    wrong: false,
                    _changes: changes,
                },
            );
        }
        self.accounts = accounts;
        cx.notify();
    }

    /// Makes a change and then, if asked, looks on the servers. `CalendarChanged` shows it.
    fn change(
        &mut self,
        look: bool,
        cx: &mut Context<Self>,
        work: impl FnOnce(&dyn AppService) -> Result<()> + Send + 'static,
    ) {
        if look {
            self.looking = true;
            cx.notify();
        }
        let service = self.service.clone();
        cx.spawn(async move |this, cx| {
            let result = service::network(service, cx, move |s| {
                work(s)?;
                if look {
                    s.refresh_calendars(LOOK)?;
                }
                Ok(())
            })
            .await
            .and_then(|r| r);
            this.update(cx, |this, cx| {
                this.looking &= !look;
                if let Err(error) = result {
                    cx.emit(CalendarSettingsEvent::Failed(error.to_string()));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn typed(&self, id: AccountId, cx: &Context<Self>) -> String {
        self.addresses
            .get(&id)
            .map(|a| a.field.read(cx).value().trim().to_string())
            .unwrap_or_default()
    }

    /// The address as typed; an empty one means looking for it on the server.
    fn use_address(&mut self, id: AccountId, cx: &mut Context<Self>) {
        let typed = self.typed(id, cx);
        let Some(address) = self.addresses.get_mut(&id) else {
            return;
        };
        if typed == address.stored {
            return;
        }
        let url = calendar_address(&typed);
        if url.is_none() && !typed.is_empty() {
            address.wrong = true;
            cx.notify();
            return;
        }
        self.change(true, cx, move |s| s.set_calendar_url(id, url));
    }

    fn calendar_row(&self, calendar: &CalendarInfo, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let id = calendar.id;
        let (shown, default) = (calendar.shown, calendar.default);
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .pl(px(35.))
            .pr(px(18.))
            .py(px(8.))
            .child(
                div()
                    .size(px(14.))
                    .flex_none()
                    .rounded_full()
                    .bg(hex(calendar.colour)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .font_weight(MEDIUM)
                            .child(calendar.name.clone()),
                    )
                    .when(!calendar.writable, |d| {
                        d.child(
                            div()
                                .text_size(px(13.))
                                .text_color(t.mut_)
                                .child("Read only"),
                        )
                    }),
            )
            .when(calendar.writable, |d| {
                let label = if default {
                    "New events go here"
                } else {
                    "Use for new events"
                };
                d.child(
                    chip(&t, ("calendar-default", id as u64), label, default)
                        .role(Role::RadioButton)
                        .h(px(32.))
                        .text_size(px(13.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !default {
                                this.change(false, cx, move |s| s.set_default_calendar(id));
                            }
                        })),
                )
            })
            .child(
                switch(
                    &t,
                    ("calendar-shown", id as u64),
                    "Show this calendar",
                    shown,
                )
                .aria_label(format!("Show {}", calendar.name))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(false, cx, move |s| s.set_calendar_shown(id, !shown));
                })),
            )
    }

    fn address_row(&self, account: &AccountCalendars, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let id = account.account;
        let address = self.addresses.get(&id)?;
        let typed = self.typed(id, cx);
        // Only of use where nothing was found, or once it was.
        let wanted = self.open.contains(&id)
            || !account.address.is_empty()
            || matches!(
                account.state,
                CalendarState::NotFound | CalendarState::Failed { .. }
            );
        let row = div().pl(px(35.)).pr(px(18.)).py(px(8.));
        if !wanted {
            return Some(
                row.child(
                    div().flex().child(
                        chip(
                            &t,
                            ("calendar-address", id as u64),
                            "Give the address by hand",
                            false,
                        )
                        .h(px(32.))
                        .text_size(px(13.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open.insert(id);
                            cx.notify();
                        })),
                    ),
                ),
            );
        }
        Some(
            row.child(
                div()
                    .flex()
                    .items_end()
                    .gap(px(10.))
                    .child(field(
                        &t,
                        "Calendar address (only if it is not found)",
                        &address.field,
                    ))
                    .when(typed != address.stored, |d| {
                        let label = if typed.is_empty() {
                            "Find it on the server"
                        } else {
                            "Use this address"
                        };
                        d.child(
                            pill(
                                &t,
                                ("calendar-use-address", id as u64),
                                label,
                                None,
                                Kind::Primary,
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.use_address(id, cx))),
                        )
                    }),
            )
            .when(address.wrong, |d| {
                d.child(
                    div()
                        .pt(px(6.))
                        .px(px(4.))
                        .text_size(px(13.))
                        .text_color(t.err)
                        .child("Enter an address that starts with https://"),
                )
            }),
        )
    }

    fn account_part(&self, account: &AccountCalendars, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let id = account.account;
        let on = account.state != CalendarState::Off;
        let bad = matches!(
            account.state,
            CalendarState::Failed { .. } | CalendarState::NeedsPassword
        );
        let words = state_words(&account.state, crate::format::now(), &TimeZone::system());
        let mut part = div().py(px(6.)).child(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .px(px(18.))
                .py(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(15.))
                                .font_weight(SEMIBOLD)
                                .child(account.name.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .text_color(t.mut_)
                                .child(account.email.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(if bad { t.err } else { t.mut_ })
                                .child(words),
                        ),
                )
                .when(account.state == CalendarState::NeedsPassword, |d| {
                    d.child(
                        pill(
                            &t,
                            ("calendar-password", id as u64),
                            "Update the password",
                            None,
                            Kind::Primary,
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(CalendarSettingsEvent::UpdatePassword(id))
                        })),
                    )
                })
                .child(
                    switch(&t, ("calendar-account", id as u64), "Calendar", on)
                        .aria_label(format!("Calendar for {}", account.email))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.change(!on, cx, move |s| s.set_calendar_enabled(id, !on));
                        })),
                ),
        );
        if on {
            for calendar in &account.calendars {
                part = part.child(self.calendar_row(calendar, cx));
            }
            part = part.children(self.address_row(account, cx));
        }
        part
    }
}

impl Render for CalendarSettings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let looking = self.looking;
        let accounts = self.accounts.clone();
        card(&t)
            .py(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .px(px(18.))
                    .py(px(12.))
                    .child(disc("calendar", t.pri, 44.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(SEMIBOLD)
                                    .child("Calendars"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .text_color(t.mut_)
                                    .child("Found on the server of each account"),
                            ),
                    )
                    .child(
                        pill(
                            &t,
                            "calendar-look",
                            if looking {
                                "Looking\u{2026}"
                            } else {
                                "Look again"
                            },
                            None,
                            Kind::Tonal,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.looking {
                                this.change(true, cx, |_| Ok(()));
                            }
                        })),
                    ),
            )
            .children(accounts.iter().flat_map(|account| {
                [
                    rule(&t).into_any_element(),
                    self.account_part(account, cx).into_any_element(),
                ]
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_https_without_a_password() {
        let ok = |typed: &str| calendar_address(typed);
        assert_eq!(
            ok(" mail.example.com/dav ").as_deref(),
            Some("https://mail.example.com/dav")
        );
        assert_eq!(
            ok("HTTPS://mail.example.com:8443").as_deref(),
            Some("https://mail.example.com:8443")
        );
        assert_eq!(
            ok("https://mail.example.com/dav/a@example.com/").as_deref(),
            Some("https://mail.example.com/dav/a@example.com/")
        );
        for bad in [
            "",
            "http://mail.example.com",
            "https://",
            "https://me:secret@mail.example.com",
            "https://mail.example.com:port",
            "two words",
        ] {
            assert_eq!(ok(bad), None, "{bad}");
        }
    }
}
