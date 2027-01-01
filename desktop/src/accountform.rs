//! The add and edit account form, apart from the password, which never leaves its field.

use bemail_engine::{
    AccountId, AccountKind, AccountSettings, Error, Pop3Options, Result, Security, Server,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    pub editing: Option<AccountId>,
    pub kind: AccountKind,
    pub name: String,
    pub display_name: String,
    pub email: String,
    /// Empty if it is the address, so that it follows when the address is corrected.
    pub username: String,
    /// What discovery last wrote there.
    username_filled: String,
    pub incoming: ServerFields,
    pub outgoing: ServerFields,
    pub leave_on_server: bool,
    pub delete_after_days: Option<u32>,
    pub check_every_minutes: u32,
    pub in_all_inboxes: bool,
    /// The domain whose settings were filled in.
    pub found: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerFields {
    pub host: String,
    pub port: String,
    pub security: Security,
    /// What discovery last wrote, so a later lookup can replace it but not the user's own.
    filled: String,
}

impl ServerFields {
    fn empty(port: u16) -> Self {
        Self {
            host: String::new(),
            port: port.to_string(),
            security: Security::Tls,
            filled: String::new(),
        }
    }

    fn of(server: &Server) -> Self {
        Self {
            host: server.host.clone(),
            port: server.port.to_string(),
            security: server.security,
            filled: server.host.clone(),
        }
    }

    fn server(&self, what: &'static str) -> Result<Server> {
        let host = self.host.trim();
        if host.is_empty() || host.contains(char::is_whitespace) || host.contains('/') {
            return Err(Error::Invalid {
                field: what,
                reason: "enter a server name such as mail.example.com".into(),
            });
        }
        let port = self
            .port
            .trim()
            .parse()
            .ok()
            .filter(|p| *p > 0)
            .ok_or_else(|| Error::Invalid {
                field: "the port",
                reason: "enter a number from 1 to 65535".into(),
            })?;
        Ok(Server {
            host: host.into(),
            port,
            security: self.security,
        })
    }
}

fn incoming_port(kind: AccountKind, security: Security) -> u16 {
    match (kind == AccountKind::Pop3, security) {
        (false, Security::Tls) => 993,
        (false, Security::StartTls) => 143,
        (true, Security::Tls) => 995,
        (true, Security::StartTls) => 110,
    }
}

fn outgoing_port(security: Security) -> u16 {
    match security {
        Security::Tls => 465,
        Security::StartTls => 587,
    }
}

impl Form {
    pub fn new(kind: AccountKind, check_every_minutes: u32) -> Self {
        Self {
            editing: None,
            kind,
            name: String::new(),
            display_name: String::new(),
            email: String::new(),
            username: String::new(),
            username_filled: String::new(),
            incoming: ServerFields::empty(incoming_port(kind, Security::Tls)),
            outgoing: ServerFields::empty(465),
            leave_on_server: true,
            delete_after_days: Some(14),
            check_every_minutes,
            in_all_inboxes: true,
            found: None,
        }
    }

    pub fn edit(id: AccountId, settings: &AccountSettings) -> Self {
        let pop3 = settings.pop3.clone().unwrap_or(Pop3Options {
            leave_on_server: true,
            delete_after_days: Some(14),
        });
        Self {
            editing: Some(id),
            kind: settings.kind,
            name: settings.name.clone(),
            display_name: settings.display_name.clone(),
            email: settings.email.clone(),
            username: unless_address(&settings.username, &settings.email),
            username_filled: String::new(),
            incoming: ServerFields::of(&settings.incoming),
            outgoing: ServerFields::of(&settings.outgoing),
            leave_on_server: pop3.leave_on_server,
            delete_after_days: pop3.delete_after_days,
            check_every_minutes: settings.check_every_minutes,
            in_all_inboxes: settings.in_all_inboxes,
            found: None,
        }
    }

    /// Switches between IMAP and POP3.
    pub fn set_kind(&mut self, kind: AccountKind) {
        if self.kind == kind {
            return;
        }
        let old = self.kind;
        self.kind = kind;
        if self.incoming.port == incoming_port(old, self.incoming.security).to_string() {
            self.incoming.port = incoming_port(kind, self.incoming.security).to_string();
        }
        // A discovered IMAP host is no use for POP3.
        if self.incoming.host == self.incoming.filled {
            self.incoming.host.clear();
            self.incoming.filled.clear();
            self.found = None;
        }
    }

    pub fn toggle_security(&mut self, outgoing: bool) {
        let kind = self.kind;
        let fields = if outgoing {
            &mut self.outgoing
        } else {
            &mut self.incoming
        };
        let port = |s| {
            if outgoing {
                outgoing_port(s)
            } else {
                incoming_port(kind, s)
            }
        };
        let next = match fields.security {
            Security::Tls => Security::StartTls,
            Security::StartTls => Security::Tls,
        };
        if fields.port == port(fields.security).to_string() {
            fields.port = port(next).to_string();
        }
        fields.security = next;
    }

    /// Takes what discovery found, without overwriting servers the user typed.
    pub fn discovered(&mut self, found: &AccountSettings) {
        let fill = |fields: &mut ServerFields, server: &Server| {
            if fields.host.trim().is_empty() || fields.host == fields.filled {
                *fields = ServerFields::of(server);
                true
            } else {
                false
            }
        };
        let pop = self.kind == AccountKind::Pop3;
        let mut any = false;
        if pop == (found.kind == AccountKind::Pop3) {
            any |= fill(&mut self.incoming, &found.incoming);
        } else if self.incoming.host.trim().is_empty()
            && let Some(rest) = found.incoming.host.strip_prefix("imap.")
        {
            // The usual POP3 name beside an IMAP one; the user sees it and the test checks it.
            self.incoming.host = format!("pop.{rest}");
            self.incoming.filled = self.incoming.host.clone();
            any = true;
        }
        any |= fill(&mut self.outgoing, &found.outgoing);
        if self.username.trim().is_empty() || self.username == self.username_filled {
            self.username = unless_address(&found.username, &found.email);
            self.username_filled = self.username.clone();
        }
        self.found = any.then(|| domain(&self.email).to_string());
    }

    pub fn secure_on_both(&self) -> &'static str {
        match (self.incoming.security, self.outgoing.security) {
            (Security::Tls, Security::Tls) => "SSL/TLS on both servers",
            (Security::StartTls, Security::StartTls) => "STARTTLS on both servers",
            (Security::Tls, Security::StartTls) => "SSL/TLS incoming, STARTTLS outgoing",
            (Security::StartTls, Security::Tls) => "STARTTLS incoming, SSL/TLS outgoing",
        }
    }

    pub fn settings(&self) -> Result<AccountSettings> {
        let email = self.email.trim();
        if !crate::mail::valid_email(email) {
            return Err(Error::Invalid {
                field: "the email address",
                reason: "enter it as name@example.com".into(),
            });
        }
        let username = match self.username.trim() {
            "" => email,
            other => other,
        };
        let name = match self.name.trim() {
            "" => domain(email),
            other => other,
        };
        let pop = self.kind == AccountKind::Pop3;
        Ok(AccountSettings {
            name: name.into(),
            display_name: self.display_name.trim().into(),
            email: email.into(),
            username: username.into(),
            kind: self.kind,
            incoming: self.incoming.server("the incoming server")?,
            outgoing: self.outgoing.server("the outgoing server")?,
            pop3: pop.then_some(Pop3Options {
                leave_on_server: self.leave_on_server,
                delete_after_days: self.delete_after_days.filter(|_| self.leave_on_server),
            }),
            check_every_minutes: self.check_every_minutes.max(1),
            in_all_inboxes: self.in_all_inboxes,
        })
    }
}

fn unless_address(username: &str, email: &str) -> String {
    if username == email {
        String::new()
    } else {
        username.into()
    }
}

/// What to say when a server refuses the sign-in: which one, as whom, and what often helps.
pub fn refused(host: &str, reason: &str, settings: &AccountSettings) -> String {
    let host_lower = host.to_lowercase();
    let is = |names: &[&str]| {
        names
            .iter()
            .any(|n| host_lower == *n || host_lower.ends_with(&format!(".{n}")))
    };
    let advice = if is(&["gmail.com", "googlemail.com"]) {
        "Gmail wants an app password here, not your usual one. Make one at myaccount.google.com/apppasswords"
    } else if is(&["yahoo.com", "mail.me.com", "aol.com"]) {
        "This provider wants an app password here, not your usual one. Make one in your account's security settings"
    } else if is(&["office365.com", "outlook.com"]) {
        "Microsoft only accepts its own browser sign-in, which beMAIL cannot do yet"
    } else {
        "Check the password with the eye beside it, and the user name under Servers"
    };
    // The server's own words tell a wrong password from a locked account.
    let reason = match reason.trim().trim_end_matches('.') {
        "" => String::new(),
        said => format!(" It said: \u{201c}{said}\u{201d}."),
    };
    format!(
        "{host} did not accept the password for {}.{reason} {advice}.",
        settings.username
    )
}

pub fn domain(email: &str) -> &str {
    email.rsplit_once('@').map_or(email, |(_, domain)| domain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found() -> AccountSettings {
        let mut form = Form::new(AccountKind::Imap, 10);
        form.email = "a@example.org".into();
        form.incoming.host = "imap.example.org".into();
        form.outgoing.host = "smtp.example.org".into();
        form.settings().expect("valid")
    }

    #[test]
    fn discovery_fills_but_does_not_overwrite() {
        let mut form = Form::new(AccountKind::Imap, 10);
        form.email = "a@example.org".into();
        form.outgoing.host = "mine.example.org".into();
        form.discovered(&found());
        assert_eq!(form.incoming.host, "imap.example.org");
        assert_eq!(form.outgoing.host, "mine.example.org");
        assert_eq!(form.found.as_deref(), Some("example.org"));
    }

    #[test]
    fn a_corrected_address_is_the_user_name_too() {
        let mut form = Form::new(AccountKind::Imap, 10);
        form.email = "a@example.org".into();
        form.discovered(&found());
        assert_eq!(form.username, "");
        form.email = "ab@example.org".into();
        assert_eq!(form.settings().expect("valid").username, "ab@example.org");

        // A server that wants only the first part.
        let mut short = found();
        short.username = "a".into();
        form.discovered(&short);
        assert_eq!(form.username, "a");
        short.username = "ab".into();
        form.discovered(&short);
        assert_eq!(form.username, "ab");
        form.username = "mine".into();
        form.discovered(&short);
        assert_eq!(form.username, "mine");
        assert_eq!(Form::edit(1, &found()).username, "");
    }

    #[test]
    fn a_refusal_names_the_server_and_helps() {
        let text = refused("mail.example.org", "LOGIN failed.", &found());
        assert!(text.contains("mail.example.org did not accept the password for a@example.org."));
        assert!(text.contains("It said: \u{201c}LOGIN failed\u{201d}. "));
        assert!(refused("imap.gmail.com", "", &found()).contains("app password"));
        assert!(!refused("imap.notgmail.com", "", &found()).contains("app password"));
    }

    #[test]
    fn pop3_has_its_own_ports_hosts_and_options() {
        let mut form = Form::new(AccountKind::Imap, 10);
        form.email = "a@example.org".into();
        form.discovered(&found());
        form.set_kind(AccountKind::Pop3);
        assert_eq!(
            (form.incoming.port.as_str(), form.incoming.host.as_str()),
            ("995", "")
        );
        form.discovered(&found());
        assert_eq!(form.incoming.host, "pop.example.org");
        form.leave_on_server = false;
        let settings = form.settings().expect("valid");
        assert_eq!(
            settings.pop3,
            Some(Pop3Options {
                leave_on_server: false,
                delete_after_days: None
            })
        );
        form.toggle_security(true);
        assert_eq!(form.outgoing.port, "587");
    }

    #[test]
    fn bad_input_names_the_field() {
        let mut form = Form::new(AccountKind::Imap, 10);
        let field = |form: &Form| match form.settings() {
            Err(Error::Invalid { field, .. }) => field,
            other => panic!("{other:?}"),
        };
        assert_eq!(field(&form), "the email address");
        form.email = "a@example.org".into();
        assert_eq!(field(&form), "the incoming server");
        form.incoming.host = "imap.example.org".into();
        form.outgoing.host = "smtp.example.org".into();
        form.incoming.port = "0".into();
        assert_eq!(field(&form), "the port");
    }
}
