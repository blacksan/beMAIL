//! Building replies and forwards, quoting, addresses, `mailto:` links and file names.

use bemail_engine::{Address, ComposeKind, Draft, Message};

use crate::richtext::RichText;

pub fn prefixed(prefix: &str, subject: &str) -> String {
    let has = |p: &str| {
        subject
            .get(..p.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(p))
    };
    if has(prefix) || (prefix == "Fwd:" && has("Fw:")) {
        subject.to_string()
    } else {
        format!("{prefix} {subject}")
    }
}

fn same(a: &Address, b: &Address) -> bool {
    a.email.eq_ignore_ascii_case(&b.email)
}

/// Who a reply goes to, and who is copied for "reply all".
pub fn reply_recipients(message: &Message, own: &str, all: bool) -> (Vec<Address>, Vec<Address>) {
    let from = &message.row.from;
    let sent_by_me = from.email.eq_ignore_ascii_case(own);
    let mut to = if sent_by_me {
        message.to.clone()
    } else if message.reply_to.is_empty() {
        vec![from.clone()]
    } else {
        message.reply_to.clone()
    };
    if !all {
        return (to, Vec::new());
    }
    let mine = |a: &Address| a.email.eq_ignore_ascii_case(own);
    if !sent_by_me {
        for extra in &message.to {
            if !mine(extra) && !to.iter().any(|a| same(a, extra)) {
                to.push(extra.clone());
            }
        }
    }
    let mut cc: Vec<Address> = Vec::new();
    for extra in &message.cc {
        if !mine(extra) && !to.iter().chain(&cc).any(|a| same(a, extra)) {
            cc.push(extra.clone());
        }
    }
    (to, cc)
}

/// The quoted original, as it goes out under the new text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quote {
    /// "On 28 Dec 2026 at 17:42, Achieng Otieno wrote:"
    pub header: String,
    pub text: String,
}

pub const FORWARD_MARK: &str = "---------- Forwarded message ----------";

impl Quote {
    pub fn reply(message: &Message, when: &str) -> Self {
        Self {
            header: format!(
                "On {when}, {} wrote:",
                crate::format::name(&message.row.from)
            ),
            text: message.text.trim_end().to_string(),
        }
    }

    pub fn forward(message: &Message, when: &str) -> Self {
        let list =
            |addresses: &[Address]| addresses.iter().map(display).collect::<Vec<_>>().join(", ");
        Self {
            header: format!(
                "{FORWARD_MARK}\nFrom: {}\nDate: {when}\nSubject: {}\nTo: {}",
                display(&message.row.from),
                message.row.subject,
                list(&message.to),
            ),
            text: message.text.trim_end().to_string(),
        }
    }

    fn forwarded(&self) -> bool {
        self.header.starts_with(FORWARD_MARK)
    }

    pub fn plain(&self) -> String {
        if self.forwarded() {
            format!("{}\n\n{}", self.header, self.text)
        } else {
            let quoted: Vec<String> = self
                .text
                .lines()
                .map(|line| {
                    if line.is_empty() {
                        ">".into()
                    } else {
                        format!("> {line}")
                    }
                })
                .collect();
            format!("{}\n{}", self.header, quoted.join("\n"))
        }
    }

    pub fn html(&self) -> String {
        use crate::html::escape;
        let lines = |text: &str| escape(text).replace('\n', "<br>");
        if self.forwarded() {
            format!(
                "<p>{}<br><br>{}</p>",
                lines(&self.header),
                lines(&self.text)
            )
        } else {
            format!(
                "<p>{}</p><blockquote>{}</blockquote>",
                lines(&self.header),
                lines(&self.text)
            )
        }
    }
}

/// Splits a saved draft's text back into what was written and the quoted original.
pub fn split_quote(text: &str) -> (&str, Option<Quote>) {
    let mut from = 0;
    while let Some(found) = text[from..].find("\n\n") {
        let at = from + found;
        let rest = &text[at + 2..];
        if rest.starts_with(FORWARD_MARK)
            && let Some((header, body)) = rest.split_once("\n\n")
        {
            let quote = Quote {
                header: header.into(),
                text: body.into(),
            };
            return (&text[..at], Some(quote));
        }
        if let Some((header, body)) = rest.split_once('\n')
            && header.starts_with("On ")
            && header.ends_with(" wrote:")
            && body.lines().all(|line| line.starts_with('>'))
        {
            let body: Vec<&str> = body
                .lines()
                .map(|line| line.strip_prefix("> ").unwrap_or(&line[1..]))
                .collect();
            let quote = Quote {
                header: header.into(),
                text: body.join("\n"),
            };
            return (&text[..at], Some(quote));
        }
        from = at + 1;
    }
    (text, None)
}

/// Puts the quoted original under what has been written.
pub fn with_quote(mut draft: Draft, quote: &Quote) -> Draft {
    draft.text = format!("{}\n\n{}", draft.text, quote.plain());
    draft
}

/// The text and, if any formatting was used, the HTML that the editor sends.
pub fn outgoing(body: &RichText, quote: Option<&Quote>) -> (String, Option<String>) {
    let mut text = body.text().trim_end().to_string();
    let mut html = body.is_formatted().then(|| body.html());
    if let Some(quote) = quote {
        text = format!("{text}\n\n{}", quote.plain());
        if let Some(html) = &mut html {
            html.push_str(&quote.html());
        }
    }
    (text, html)
}

/// The reverse, for reopening a draft.
pub fn incoming(text: &str, html: Option<&str>) -> (RichText, Option<Quote>) {
    let (plain, quote) = split_quote(text);
    let body = match html {
        Some(html) => RichText::from_html(html),
        None => RichText::plain(plain),
    };
    (body, quote)
}

/// A new draft answering `message`. `typed` is what was already in the quick reply bar.
pub fn reply_draft(message: &Message, own: &str, all: bool, typed: &str) -> Draft {
    let (to, cc) = reply_recipients(message, own, all);
    Draft {
        id: None,
        account: message.row.account,
        kind: if all {
            ComposeKind::ReplyAll
        } else {
            ComposeKind::Reply
        },
        source: Some(message.row.id),
        to,
        cc,
        bcc: Vec::new(),
        subject: prefixed("Re:", &message.row.subject),
        text: typed.to_string(),
        html: None,
        attachments: Vec::new(),
    }
}

/// The draft the quick reply bar sends: the typed text above the quoted original.
pub fn quick_reply(message: &Message, own: &str, typed: &str, when: &str) -> Draft {
    let draft = reply_draft(message, own, false, typed.trim());
    with_quote(draft, &Quote::reply(message, when))
}

pub fn forward_draft(message: &Message) -> Draft {
    Draft {
        id: None,
        account: message.row.account,
        kind: ComposeKind::Forward,
        source: Some(message.row.id),
        to: Vec::new(),
        cc: Vec::new(),
        bcc: Vec::new(),
        subject: prefixed("Fwd:", &message.row.subject),
        text: String::new(),
        html: None,
        attachments: Vec::new(),
    }
}

pub fn blank_draft(account: i64) -> Draft {
    Draft {
        id: None,
        account,
        kind: ComposeKind::New,
        source: None,
        to: Vec::new(),
        cc: Vec::new(),
        bcc: Vec::new(),
        subject: String::new(),
        text: String::new(),
        html: None,
        attachments: Vec::new(),
    }
}

/// Nothing worth keeping.
pub fn is_blank(draft: &Draft) -> bool {
    draft.to.is_empty()
        && draft.cc.is_empty()
        && draft.bcc.is_empty()
        && draft.subject.trim().is_empty()
        && draft.text.trim().is_empty()
        && draft.attachments.is_empty()
}

pub fn display(address: &Address) -> String {
    if address.name.trim().is_empty() {
        address.email.clone()
    } else {
        format!("{} <{}>", address.name.trim(), address.email)
    }
}

pub fn valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.rsplit_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.is_empty()
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !email
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "<>,;\"".contains(c))
}

/// Reads "Name <a@b>, c@d" into addresses. The second value is what could not be read.
pub fn parse_addresses(input: &str) -> (Vec<Address>, Vec<String>) {
    let mut parts = Vec::new();
    let (mut current, mut quoted) = (String::new(), false);
    for c in input.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' | ';' | '\n' if !quoted => parts.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    parts.push(current);
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for part in parts {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (name, email) = match part.strip_suffix('>').and_then(|p| p.rsplit_once('<')) {
            Some((name, email)) => (name.trim(), email.trim()),
            None => ("", part),
        };
        if valid_email(email) {
            good.push(Address {
                name: name.into(),
                email: email.into(),
            });
        } else {
            bad.push(part.to_string());
        }
    }
    (good, bad)
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut ix = 0;
    while ix < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[ix] == b'%'
            && let (Some(&hi), Some(&lo)) = (bytes.get(ix + 1), bytes.get(ix + 2))
            && let (Some(hi), Some(lo)) = (hex(hi), hex(lo))
        {
            out.push((hi * 16 + lo) as u8);
            ix += 3;
        } else {
            out.push(bytes[ix]);
            ix += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A draft from a `mailto:` link. Only to, cc, bcc, subject and body are honoured, never
/// attachments.
pub fn mailto(url: &str, account: i64) -> Option<Draft> {
    let rest = url
        .get(..7)
        .filter(|scheme| scheme.eq_ignore_ascii_case("mailto:"))
        .and_then(|_| url.get(7..))?;
    let (to, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut draft = blank_draft(account);
    // Header values must not carry line breaks.
    let one_line = |v: &str| percent_decode(v).replace(['\r', '\n'], " ");
    draft.to = parse_addresses(&one_line(to)).0;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        match key.to_ascii_lowercase().as_str() {
            "to" => draft.to.extend(parse_addresses(&one_line(value)).0),
            "cc" => draft.cc = parse_addresses(&one_line(value)).0,
            "bcc" => draft.bcc = parse_addresses(&one_line(value)).0,
            "subject" => draft.subject = one_line(value),
            "body" => draft.text = percent_decode(value).replace("\r\n", "\n"),
            _ => {}
        }
    }
    Some(draft)
}

/// A file name that stays inside the folder it is written to. Attachment names come from
/// the sender.
pub fn safe_file_name(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cleaned: String = last
        .chars()
        .filter(|c| !c.is_control() && !"<>:\"|?*\u{202e}\u{202d}\u{2066}\u{2067}".contains(*c))
        .take(120)
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim().to_string();
    let stem = cleaned
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    if cleaned.is_empty() {
        "attachment".into()
    } else if device {
        format!("_{cleaned}")
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use bemail_engine::MessageRow;

    use super::*;

    fn address(email: &str) -> Address {
        Address {
            name: String::new(),
            email: email.into(),
        }
    }

    fn message() -> Message {
        Message {
            row: MessageRow {
                id: 7,
                account: 2,
                from: Address {
                    name: "Achieng Otieno".into(),
                    email: "achieng@example.com".into(),
                },
                subject: "Venue".into(),
                preview: String::new(),
                date: 0,
                unread: false,
                starred: false,
                has_attachments: false,
            },
            folder: 1,
            to: vec![address("me@example.com"), address("leila@example.com")],
            cc: vec![address("sam@example.com")],
            reply_to: Vec::new(),
            text: "Hi,\n\nSee <you>.\n".into(),
            html: None,
            attachments: Vec::new(),
        }
    }

    #[test]
    fn quick_reply_text_carries_over_to_the_editor() {
        let draft = reply_draft(&message(), "me@example.com", false, "half typed");
        assert_eq!(draft.text, "half typed");
        assert_eq!(draft.subject, "Re: Venue");
        assert_eq!(draft.to[0].email, "achieng@example.com");
        assert_eq!((draft.source, draft.account), (Some(7), 2));
        assert!(draft.cc.is_empty());
    }

    #[test]
    fn reply_all_leaves_out_myself() {
        let (to, cc) = reply_recipients(&message(), "ME@example.com", true);
        let emails = |a: &[Address]| a.iter().map(|a| a.email.clone()).collect::<Vec<_>>();
        assert_eq!(emails(&to), ["achieng@example.com", "leila@example.com"]);
        assert_eq!(emails(&cc), ["sam@example.com"]);
    }

    #[test]
    fn quick_reply_quotes_and_the_quote_splits_off_again() {
        let draft = quick_reply(&message(), "me@example.com", " Yes. ", "28 Dec at 17:42");
        assert_eq!(
            draft.text,
            "Yes.\n\nOn 28 Dec at 17:42, Achieng Otieno wrote:\n> Hi,\n>\n> See <you>."
        );
        let (body, quote) = split_quote(&draft.text);
        assert_eq!(body, "Yes.");
        let quote = quote.expect("quote");
        assert_eq!(quote.text, "Hi,\n\nSee <you>.");
        assert!(quote.html().contains("See &lt;you&gt;."));
        let forward = Quote::forward(&message(), "today").plain();
        let text = format!("Have a look\n\n{forward}");
        let (body, quote) = split_quote(&text);
        assert_eq!(body, "Have a look");
        assert_eq!(quote.expect("forward").plain(), forward);
        assert_eq!(split_quote("a\n\nb").1, None);
    }

    #[test]
    fn editor_output_escapes_and_reads_back() {
        let mut body = RichText::plain("a <b> & c");
        let quote = Quote::reply(&message(), "today");
        let (text, html) = outgoing(&body, Some(&quote));
        assert_eq!(html, None);
        assert!(text.starts_with("a <b> & c\n\nOn today"));
        body.toggle(&(0..1), crate::richtext::BOLD);
        let (text, html) = outgoing(&body, Some(&quote));
        let html = html.expect("formatted");
        assert!(html.starts_with("<div><strong>a</strong> &lt;b&gt; &amp; c</div>"));
        assert!(html.contains("<blockquote>") && !html.contains("<you>"));
        let (back, quoted) = incoming(&text, Some(&html));
        assert_eq!(back.text(), body.text());
        assert_eq!(back.runs(), body.runs());
        assert_eq!(quoted, Some(quote));
    }

    #[test]
    fn prefixes_are_not_doubled() {
        assert_eq!(prefixed("Re:", "RE: x"), "RE: x");
        assert_eq!(prefixed("Fwd:", "fw: x"), "fw: x");
        assert_eq!(prefixed("Re:", "é"), "Re: é");
    }

    #[test]
    fn address_lists() {
        let (good, bad) =
            parse_addresses("\"Kamau, W\" <w@example.com>; a@example.com, nonsense, x@@.");
        assert_eq!(good.len(), 2);
        assert_eq!(good[0].name, "Kamau, W");
        assert_eq!(bad.len(), 2);
    }

    #[test]
    fn mailto_links() {
        let draft = mailto(
            "MAILTO:a@example.com?subject=Hello%20there%0d%0aBcc:%20x@example.com&body=One%0D%0ATwo&attach=/etc/passwd",
            1,
        )
        .expect("mailto");
        assert_eq!(draft.to[0].email, "a@example.com");
        assert!(!draft.subject.contains('\n'));
        assert!(draft.bcc.is_empty());
        assert!(draft.attachments.is_empty());
        assert_eq!(draft.text, "One\nTwo");
        assert!(mailto("https://example.com", 1).is_none());
    }

    #[test]
    fn attachment_names_stay_in_their_folder() {
        assert_eq!(safe_file_name("../../.bashrc"), "bashrc");
        assert_eq!(safe_file_name("C:\\x\\a?.pdf"), "a.pdf");
        assert_eq!(safe_file_name(".."), "attachment");
        assert_eq!(safe_file_name("nul.txt"), "_nul.txt");
    }
}
