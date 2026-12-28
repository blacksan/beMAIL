//! How the engine proves who the user is. Only passwords for now; XOAUTH2 is ready for
//! when Gmail and Outlook browser sign-in have client ids.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use zeroize::Zeroizing;

use crate::api::{Error, Result, Secret};

pub(crate) enum Credentials {
    Password {
        user: String,
        password: Secret,
    },
    /// A bearer token from a browser sign-in.
    #[allow(dead_code)]
    XOAuth2 {
        user: String,
        token: Secret,
    },
}

impl Credentials {
    /// CR, LF and NUL could smuggle extra commands into a text protocol.
    pub fn password(user: &str, password: &Secret) -> Result<Self> {
        let bad = |s: &str| s.contains(['\r', '\n', '\0']);
        if bad(user) {
            return Err(Error::Invalid {
                field: "username",
                reason: "it contains a line break".into(),
            });
        }
        if bad(password.expose()) {
            return Err(Error::Invalid {
                field: "password",
                reason: "it contains a line break".into(),
            });
        }
        Ok(Self::Password {
            user: user.to_owned(),
            password: Secret::new(password.expose().to_owned()),
        })
    }

    pub fn user(&self) -> &str {
        match self {
            Self::Password { user, .. } | Self::XOAuth2 { user, .. } => user,
        }
    }

    pub fn secret(&self) -> &str {
        match self {
            Self::Password { password, .. } => password.expose(),
            Self::XOAuth2 { token, .. } => token.expose(),
        }
    }

    /// Removes the secret, however it was encoded, from text a server sent back.
    pub fn redact(&self, text: &str) -> String {
        let mut out = text.to_owned();
        if !self.secret().is_empty() {
            for hidden in [
                self.secret().to_owned(),
                STANDARD.encode(self.secret()),
                sasl_plain(self.user(), self.secret()).to_string(),
            ] {
                out = out.replace(&hidden, "***");
            }
        }
        out.chars().filter(|c| !c.is_control()).take(200).collect()
    }
}

/// The base64 SASL PLAIN response.
pub(crate) fn sasl_plain(user: &str, password: &str) -> Zeroizing<String> {
    let raw = Zeroizing::new(format!("\0{user}\0{password}"));
    Zeroizing::new(STANDARD.encode(raw.as_bytes()))
}

/// The base64 SASL XOAUTH2 response.
pub(crate) fn sasl_xoauth2(user: &str, token: &str) -> Zeroizing<String> {
    let raw = Zeroizing::new(format!("user={user}\x01auth=Bearer {token}\x01\x01"));
    Zeroizing::new(STANDARD.encode(raw.as_bytes()))
}

pub(crate) fn base64(text: &str) -> Zeroizing<String> {
    Zeroizing::new(STANDARD.encode(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xoauth2_string() {
        // The example from Google's XOAUTH2 description.
        assert_eq!(
            sasl_xoauth2(
                "someuser@example.com",
                "ya29.vF9dft4qmTc2Nvb3RlckBhdHRhdmlzdGEuY29tCg"
            )
            .as_str(),
            "dXNlcj1zb21ldXNlckBleGFtcGxlLmNvbQFhdXRoPUJlYXJlciB5YTI5LnZGOWRmdDRxbVRjMk52YjNSbGNrQmhkSFJoZG1semRHRXVZMjl0Q2cBAQ=="
        );
    }

    #[test]
    fn plain_and_redaction() {
        assert_eq!(sasl_plain("a", "b").as_str(), "AGEAYg==");
        let c = Credentials::password("a@example.com", &Secret::new("hunter2".into())).unwrap();
        assert_eq!(c.redact("bad hunter2\r\n"), "bad ***");
        assert!(Credentials::password("a\r\nX", &Secret::new("p".into())).is_err());
    }
}
