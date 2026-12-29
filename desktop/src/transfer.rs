//! The text inside the "Set up a phone" code, as beMAIL for Android reads it
//! (`android/core/model/.../TransferCode.kt`): `BEMAIL1:` and base64url of deflated JSON.
//! There is no place in it for a password, and nothing here touches the keychain.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bemail_engine::{AccountKind, AccountSettings, Security, Server};
use qrcode::{Color, EcLevel, QrCode};
use serde::Serialize;

use crate::settings::ThemeChoice;

const MARK: &str = "BEMAIL1:";
/// The longest text that a phone's camera still reads easily.
pub const MAX_LENGTH: usize = 900;
/// What the phone accepts in one code.
const MAX_ACCOUNTS: usize = 50;

// Short keys, and default values left out, both as in the Kotlin.

#[derive(Serialize)]
struct WireServer<'a> {
    h: &'a str,
    p: u16,
    #[serde(skip_serializing_if = "is_false")]
    s: bool,
}

#[derive(Serialize)]
struct WireAccount<'a> {
    e: &'a str,
    i: WireServer<'a>,
    o: WireServer<'a>,
    #[serde(skip_serializing_if = "is_false")]
    k: bool,
    #[serde(skip_serializing_if = "str::is_empty")]
    n: &'a str,
    #[serde(skip_serializing_if = "str::is_empty")]
    d: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    u: Option<&'a str>,
    #[serde(skip_serializing_if = "is_true")]
    l: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    a: Option<u32>,
    #[serde(skip_serializing_if = "is_true")]
    b: bool,
}

#[derive(Serialize)]
struct WireSettings {
    t: &'static str,
    #[serde(skip_serializing_if = "is_default_minutes")]
    m: u32,
}

#[derive(Serialize)]
struct Wire<'a> {
    a: Vec<WireAccount<'a>>,
    s: WireSettings,
}

fn is_false(value: &bool) -> bool {
    !value
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_default_minutes(minutes: &u32) -> bool {
    *minutes == 15
}

/// The phone takes 0 (never) or 15 minutes to a day.
fn phone_minutes(minutes: u32) -> u32 {
    if minutes == 0 {
        0
    } else {
        minutes.clamp(15, 1440)
    }
}

/// Letters, digits and inner hyphens, in two or more parts.
fn dotted_name(name: &str) -> bool {
    let part = |part: &str| {
        !part.is_empty()
            && !part.starts_with('-')
            && !part.ends_with('-')
            && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    name.contains('.') && name.split('.').all(part)
}

fn email_address(address: &str) -> bool {
    let local = |b: u8| b.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&b);
    address
        .trim()
        .split_once('@')
        .is_some_and(|(name, domain)| {
            !name.is_empty() && name.bytes().all(local) && dotted_name(domain)
        })
}

/// Why the phone would not take this account, if it would not.
pub fn refusal(account: &AccountSettings) -> Option<&'static str> {
    let server = |s: &Server| dotted_name(s.host.trim()) && s.port > 0;
    let days = account.pop3.as_ref().and_then(|p| p.delete_after_days);
    if !matches!(account.kind, AccountKind::Imap | AccountKind::Pop3) {
        Some("only IMAP and POP3 accounts can be shared")
    } else if !email_address(&account.email) {
        Some("the email address is not one the phone accepts")
    } else if !server(&account.incoming) || !server(&account.outgoing) {
        Some("a server name needs a dot, such as mail.example.com, and a port")
    } else if days.is_some_and(|d| !(1..=3650).contains(&d)) {
        Some("mail can be removed from the server after 1 to 3650 days")
    } else {
        None
    }
}

fn wire_server(server: &Server) -> WireServer<'_> {
    WireServer {
        h: server.host.trim(),
        p: server.port,
        s: server.security == Security::StartTls,
    }
}

fn json(accounts: &[&AccountSettings], theme: ThemeChoice, check_minutes: u32) -> String {
    let accounts = accounts
        .iter()
        .map(|account| {
            let email = account.email.trim();
            let username = account.username.as_str();
            let pop = account.pop3.as_ref();
            WireAccount {
                e: email,
                i: wire_server(&account.incoming),
                o: wire_server(&account.outgoing),
                k: account.kind == AccountKind::Pop3,
                n: &account.name,
                d: &account.display_name,
                u: (!username.is_empty() && username != email).then_some(username),
                l: pop.is_none_or(|p| p.leave_on_server),
                a: pop.and_then(|p| p.delete_after_days),
                b: account.in_all_inboxes,
            }
        })
        .collect();
    let wire = Wire {
        a: accounts,
        s: WireSettings {
            t: match theme {
                ThemeChoice::System => "SYSTEM",
                ThemeChoice::Light => "LIGHT",
                ThemeChoice::Dark => "DARK",
            },
            m: phone_minutes(check_minutes),
        },
    };
    // Strings, numbers and booleans only: this cannot fail.
    serde_json::to_string(&wire).unwrap_or_default()
}

/// The text for these accounts. Only ones that pass [`refusal`] belong in it.
pub fn encode(accounts: &[&AccountSettings], theme: ThemeChoice, check_minutes: u32) -> String {
    let json = json(accounts, theme, check_minutes);
    let packed = miniz_oxide::deflate::compress_to_vec(json.as_bytes(), 10);
    format!("{MARK}{}", URL_SAFE_NO_PAD.encode(packed))
}

/// The squares of a QR code, without its border.
#[derive(Debug)]
pub struct Squares {
    pub width: usize,
    dark: Vec<bool>,
}

/// White squares needed around the code for a camera to find it.
pub const BORDER: usize = 4;

impl Squares {
    fn of(text: &str) -> Option<Self> {
        let code = QrCode::with_error_correction_level(text, EcLevel::M).ok()?;
        Some(Self {
            width: code.width(),
            dark: code.to_colors().iter().map(|c| *c == Color::Dark).collect(),
        })
    }

    /// Dark squares as horizontal runs: column, row and length, so neighbours are drawn as
    /// one and no hairline shows between them.
    pub fn runs(&self) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        self.dark
            .chunks(self.width)
            .enumerate()
            .flat_map(|(y, row)| {
                let mut x = 0;
                row.chunk_by(|a, b| a == b).filter_map(move |run| {
                    let start = x;
                    x += run.len();
                    run[0].then_some((start, y, run.len()))
                })
            })
    }
}

#[derive(Debug)]
pub enum Code {
    Ready {
        text: String,
        squares: Squares,
    },
    /// No account is chosen.
    Nothing,
    /// More than one code can hold.
    TooMuch,
}

impl Code {
    pub fn new(accounts: &[&AccountSettings], theme: ThemeChoice, check_minutes: u32) -> Self {
        if accounts.is_empty() {
            return Self::Nothing;
        }
        if accounts.len() > MAX_ACCOUNTS {
            return Self::TooMuch;
        }
        let text = encode(accounts, theme, check_minutes);
        match (text.len() <= MAX_LENGTH).then(|| Squares::of(&text)) {
            Some(Some(squares)) => Self::Ready { text, squares },
            _ => Self::TooMuch,
        }
    }
}

#[cfg(test)]
mod tests {
    use bemail_engine::{MailService as _, Pop3Options, Secret};

    use super::*;

    fn server(host: &str, port: u16, security: Security) -> Server {
        Server {
            host: host.into(),
            port,
            security,
        }
    }

    // The two accounts of the Kotlin test.
    fn imap() -> AccountSettings {
        AccountSettings {
            name: "Work é".into(),
            display_name: "A Person".into(),
            email: "a.person@example.org".into(),
            username: "a.person@example.org".into(),
            kind: AccountKind::Imap,
            incoming: server("mail.example.org", 993, Security::Tls),
            outgoing: server("relay.example.org", 587, Security::StartTls),
            pop3: None,
            check_every_minutes: 10,
            in_all_inboxes: true,
        }
    }

    fn pop() -> AccountSettings {
        AccountSettings {
            name: String::new(),
            display_name: String::new(),
            email: "old@example.net".into(),
            username: "old-user".into(),
            kind: AccountKind::Pop3,
            incoming: server("pop.example.net", 995, Security::Tls),
            outgoing: server("smtp.example.net", 465, Security::Tls),
            pop3: Some(Pop3Options {
                leave_on_server: true,
                delete_after_days: Some(30),
            }),
            check_every_minutes: 10,
            in_all_inboxes: false,
        }
    }

    fn unpack(text: &str) -> String {
        let data = URL_SAFE_NO_PAD
            .decode(text.strip_prefix("BEMAIL1:").expect("mark"))
            .expect("base64url without padding");
        String::from_utf8(miniz_oxide::inflate::decompress_to_vec(&data).expect("raw deflate"))
            .expect("UTF-8")
    }

    /// Key for key what `WireAccount`, `WireServer` and `WireSettings` in the Kotlin declare.
    const VECTOR: &str = concat!(
        r#"{"a":["#,
        r#"{"e":"a.person@example.org","i":{"h":"mail.example.org","p":993},"#,
        r#""o":{"h":"relay.example.org","p":587,"s":true},"n":"Work é","d":"A Person"},"#,
        r#"{"e":"old@example.net","i":{"h":"pop.example.net","p":995},"#,
        r#""o":{"h":"smtp.example.net","p":465},"k":true,"u":"old-user","a":30,"b":false}"#,
        r#"],"s":{"t":"DARK","m":30}}"#,
    );

    /// [`VECTOR`] packed, as read back by the Android app's own `TransferCode.decode`.
    const SCANNED: &str = concat!(
        "BEMAIL1:bdC9CsIwFIbhW5FvjkXwP5OCm4u4OIhDpEctTZuQtKCUXJDX4Y152qK06Bi-B85LKijIYwWC",
        "hIosOW_yFd1VZjVFxl0hkEBWuPGeqURH_c1CLpfjIGA-yJFWj181XcwFPGThSmKeszwYlw5eT95jfq0H",
        "u-Y4gmhrjI6_ITkV3RBrbNSfmo5pt8NnxR80mdUobTsEyvbOsPTkGPBXjEcCZ8iL0p7CqUmuUDDbrPdb",
        "JllNQngD",
    );

    #[test]
    fn the_fixed_vector() {
        assert_eq!(unpack(SCANNED), VECTOR);
        let text = encode(&[&imap(), &pop()], ThemeChoice::Dark, 30);
        assert_eq!(unpack(&text), VECTOR);
        assert!(text.len() <= MAX_LENGTH);
        assert!(
            text[MARK.len()..]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        );
    }

    #[test]
    fn defaults_are_left_out() {
        let mut account = pop();
        account.username = account.email.clone();
        account.in_all_inboxes = true;
        account.pop3 = Some(Pop3Options {
            leave_on_server: false,
            delete_after_days: None,
        });
        // 10 minutes is below what the phone takes, so it becomes its default.
        assert_eq!(
            unpack(&encode(&[&account], ThemeChoice::System, 10)),
            concat!(
                r#"{"a":[{"e":"old@example.net","i":{"h":"pop.example.net","p":995},"#,
                r#""o":{"h":"smtp.example.net","p":465},"k":true,"l":false}],"s":{"t":"SYSTEM"}}"#,
            )
        );
        assert_eq!([0, 5, 60, 5000].map(phone_minutes), [0, 15, 60, 1440]);
    }

    #[test]
    fn accounts_the_phone_would_refuse() {
        assert_eq!(refusal(&imap()), None);
        assert_eq!(refusal(&pop()), None);
        let refused = |change: fn(&mut AccountSettings)| {
            let mut account = pop();
            change(&mut account);
            refusal(&account).is_some()
        };
        assert!(refused(|a| a.kind = AccountKind::Gmail));
        assert!(refused(|a| a.email = "nobody".into()));
        assert!(refused(|a| a.email = "a@localhost".into()));
        assert!(refused(|a| a.email = "a b@example.org".into()));
        assert!(refused(|a| a.incoming.host = "localhost".into()));
        assert!(refused(|a| a.incoming.host = "mail_1.example.org".into()));
        assert!(refused(|a| a.outgoing.host = "-mail.example.org".into()));
        assert!(refused(|a| a.outgoing.host = "mail..example.org".into()));
        assert!(refused(|a| a.outgoing.port = 0));
        assert!(refused(|a| {
            a.pop3 = Some(Pop3Options {
                leave_on_server: true,
                delete_after_days: Some(4000),
            })
        }));
        assert!(!refused(|a| a.incoming.host = "192.168.1.2".into()));
    }

    #[test]
    fn no_password_goes_in() {
        const PASSWORD: &str = "correct-horse-battery";
        let demo = crate::service::demo(crate::demo::Options {
            empty: true,
            ..Default::default()
        });
        demo.add_account(imap(), Secret::new(PASSWORD.into()))
            .expect("added");
        let accounts = demo.accounts().expect("accounts");
        let settings: Vec<_> = accounts.iter().map(|a| &a.settings).collect();
        let text = encode(&settings, ThemeChoice::System, 15);
        let json = unpack(&text);
        assert!(!json.contains(PASSWORD) && !text.contains(PASSWORD));
        // And there is no key it could hide under.
        let value: serde_json::Value = serde_json::from_str(&json).expect("JSON");
        let keys: Vec<&String> = value["a"][0].as_object().expect("account").keys().collect();
        assert!(
            keys.iter()
                .all(|k| ["e", "i", "o", "k", "n", "d", "u", "l", "a", "b"].contains(&k.as_str())),
            "{keys:?}"
        );
    }

    #[test]
    fn too_much_for_one_code_is_said() {
        // Names with little in common, so they do not pack away.
        let many: Vec<AccountSettings> = (0..50u64)
            .map(|i| {
                let odd = (i + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                let mut account = imap();
                account.email = format!("p{odd:x}@c{odd:o}.example.org");
                account.incoming.host = format!("mail.c{odd:o}.example.org");
                account
            })
            .collect();
        let refs: Vec<&AccountSettings> = many.iter().collect();
        let code = |n: usize| Code::new(&refs[..n], ThemeChoice::System, 15);
        assert!(matches!(code(0), Code::Nothing));
        assert!(matches!(code(6), Code::Ready { .. }));
        assert!(matches!(code(50), Code::TooMuch));
    }

    /// What a camera sees: the runs the panel paints, black on white with the border.
    #[test]
    fn a_reader_reads_the_squares() {
        // Small and close to the limit.
        for n in [1, 6] {
            let account = imap();
            let accounts: Vec<AccountSettings> = (0..n)
                .map(|i| {
                    let mut account = account.clone();
                    account.email = format!("person{i}@company{i}.example.org");
                    account
                })
                .collect();
            let refs: Vec<&AccountSettings> = accounts.iter().collect();
            let Code::Ready { text, squares } = Code::new(&refs, ThemeChoice::Light, 60) else {
                panic!("no code");
            };
            const CELL: usize = 4;
            let side = (squares.width + 2 * BORDER) * CELL;
            let mut pixels = vec![255u8; side * side];
            for (x, y, len) in squares.runs() {
                for row in 0..CELL {
                    let from = ((y + BORDER) * CELL + row) * side + (x + BORDER) * CELL;
                    pixels[from..from + len * CELL].fill(0);
                }
            }
            let mut image = rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| {
                pixels[y * side + x]
            });
            let grids = image.detect_grids();
            assert_eq!(grids.len(), 1);
            let (meta, read) = grids[0].decode().expect("decoded");
            assert_eq!(read, text);
            // The format bits for error correction M.
            assert_eq!(meta.ecc_level, 0);
        }
    }
}
