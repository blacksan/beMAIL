//! Reading received mail.

use mail_parser::{MessageParser, MessagePart, PartKind};

use crate::api::{Address, Timestamp};

/// What the list, threading and search need, from the headers alone or the whole message.
#[derive(Default)]
pub(crate) struct Parsed {
    pub message_id: String,
    pub references: Vec<String>,
    pub subject: String,
    pub from: Address,
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    /// Only mail the user sent says this.
    pub bcc: Vec<Address>,
    pub reply_to: Vec<Address>,
    pub date: Option<Timestamp>,
    pub text: String,
    pub html: Option<String>,
    pub attachments: Vec<ParsedAttachment>,
}

pub(crate) struct ParsedAttachment {
    pub part: u32,
    pub name: String,
    pub mime_type: String,
    pub size: u64,
}

/// Removes line breaks and other controls, which have no place in one-line fields.
pub(crate) fn one_line(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_owned()
}

fn addresses(list: Option<mail_parser::AddressList<'_>>) -> Vec<Address> {
    let Some(list) = list else { return Vec::new() };
    list.mailboxes()
        .take(500)
        .map(|m| Address {
            name: one_line(m.name().unwrap_or_default()),
            email: one_line(m.address().unwrap_or_default()),
        })
        .filter(|a| !a.name.is_empty() || !a.email.is_empty())
        .collect()
}

fn mime_type(part: &MessagePart<'_>) -> String {
    match part.content_type() {
        Some(t) => one_line(&format!(
            "{}/{}",
            t.ctype(),
            t.subtype().unwrap_or("octet-stream")
        ))
        .to_ascii_lowercase(),
        None => "application/octet-stream".into(),
    }
}

/// A file name that cannot climb out of the folder it is saved to.
fn file_name(part: &MessagePart<'_>, number: usize) -> String {
    let name = one_line(part.attachment_name().unwrap_or_default());
    let name: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim_start_matches('.')
        .chars()
        .take(150)
        .collect();
    if name.is_empty() {
        let ext = if mime_type(part) == "message/rfc822" {
            "eml"
        } else {
            "bin"
        };
        format!("attachment-{number}.{ext}")
    } else {
        name
    }
}

/// Never fails: mail that cannot be understood still gets a row.
pub(crate) fn parse(raw: &[u8]) -> Parsed {
    let Some(message) = MessageParser::default().parse(raw) else {
        return Parsed {
            text: String::from_utf8_lossy(raw).chars().take(100_000).collect(),
            ..Parsed::default()
        };
    };
    let mut references: Vec<String> = Vec::new();
    for list in [message.references(), message.in_reply_to()]
        .into_iter()
        .flatten()
    {
        for id in list.iter() {
            let id = one_line(id);
            if !id.is_empty() && !references.contains(&id) {
                references.push(id);
            }
        }
    }
    if references.len() > 50 {
        references.drain(1..references.len() - 49);
    }
    let text = message
        .text_bodies()
        .collect::<Vec<_>>()
        .join("\n")
        .replace('\0', "");
    let html: Vec<String> = message
        .html_body()
        .filter(|p| matches!(p.kind(), PartKind::Html))
        .filter_map(|p| p.text().map(|t| t.into_owned()))
        .collect();
    let html = (!html.is_empty()).then(|| html.join("\n"));
    let attachments = message
        .attachments()
        // Pictures shown inside the HTML are not listed.
        .filter(|p| {
            !matches!((p.content_id(), &html), (Some(id), Some(h))
                if h.contains(&format!("cid:{}", id.trim_matches(['<', '>']))))
        })
        .enumerate()
        .map(|(i, p)| ParsedAttachment {
            part: p.id(),
            name: file_name(&p, i + 1),
            mime_type: mime_type(&p),
            size: p.decoded().len() as u64,
        })
        .collect();
    let date = message.date().map(|d| d.to_timestamp());
    Parsed {
        message_id: one_line(message.message_id().unwrap_or_default()),
        references,
        subject: one_line(message.subject().unwrap_or_default()),
        from: addresses(message.from())
            .into_iter()
            .next()
            .unwrap_or_default(),
        to: addresses(message.to()),
        cc: addresses(message.cc()),
        bcc: addresses(message.bcc()),
        reply_to: addresses(message.reply_to()),
        date,
        text,
        html,
        attachments,
    }
}

/// The bytes of one attachment, by the part number [`parse`] reported.
pub(crate) fn attachment_bytes(raw: &[u8], part: u32) -> Option<Vec<u8>> {
    let message = MessageParser::default().parse(raw)?;
    let found = message.parts().find(|p| p.id() == part)?;
    Some(found.decoded().into_owned())
}

/// The first line or two of a message for the list.
pub(crate) fn preview(text: &str) -> String {
    let mut out = String::new();
    let mut count = 0;
    for line in text.lines().filter(|l| !l.trim_start().starts_with('>')) {
        for word in line.split_whitespace() {
            if !out.is_empty() {
                out.push(' ');
                count += 1;
            }
            for c in word.chars().filter(|c| !c.is_control()) {
                out.push(c);
                count += 1;
                if count >= 160 {
                    return out;
                }
            }
        }
    }
    out
}

/// The subject without reply and forward prefixes, and whether it had any.
pub(crate) fn base_subject(subject: &str) -> (String, bool) {
    let mut rest = subject.trim();
    let mut reply = false;
    'strip: loop {
        for prefix in ["re:", "fwd:", "fw:", "aw:", "sv:", "wg:"] {
            if let Some(head) = rest.get(..prefix.len())
                && head.eq_ignore_ascii_case(prefix)
            {
                rest = rest[prefix.len()..].trim_start();
                reply = true;
                continue 'strip;
            }
        }
        break;
    }
    (rest.to_lowercase(), reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subjects() {
        assert_eq!(base_subject("Re: FWD:  Lunch "), ("lunch".into(), true));
        assert_eq!(base_subject("Regards"), ("regards".into(), false));
        assert_eq!(base_subject("é"), ("é".into(), false));
    }

    #[test]
    fn malformed_mail_does_not_panic() {
        for raw in [
            &b""[..],
            b"\0\0\0\xff\xfe",
            b"Subject: =?utf-8?B?####?=\r\n\r\nbody",
            b"Content-Type: multipart/mixed; boundary=x\r\n\r\n--x\r\nContent-Type: multipart/mixed; boundary=x\r\n\r\n--x\r\n",
            b"Content-Type: text/plain; charset=nonsense\r\n\r\n\xc3\x28",
            b"From: <<<>>>\r\nDate: yesterday\r\n",
        ] {
            let p = parse(raw);
            let _ = preview(&p.text);
        }
        let mut deep = Vec::new();
        for i in 0..2000 {
            deep.extend_from_slice(
                format!("Content-Type: multipart/mixed; boundary=b{i}\r\n\r\n--b{i}\r\n")
                    .as_bytes(),
            );
        }
        parse(&deep);
    }

    #[test]
    fn charsets_attachments_and_hostile_names() {
        let p = parse(
            b"Subject: =?iso-8859-1?Q?Gr=FC=DFe?=\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n\
--b\r\nContent-Type: text/html\r\n\r\n<p>Hello <b>there</b></p>\r\n\
--b\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"../../etc/passwd\"\r\n\r\nx\r\n--b--\r\n",
        );
        assert_eq!(p.subject, "Gr\u{fc}\u{df}e");
        assert!(p.text.contains("Hello there"), "{}", p.text);
        assert!(p.html.is_some());
        assert_eq!(p.attachments[0].name, "passwd");
    }
}
