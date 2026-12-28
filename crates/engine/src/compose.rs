//! Building outgoing mail.

use std::fs;
use std::path::PathBuf;

use mail_builder::MessageBuilder;
use mail_builder::headers::address::Address as BuilderAddress;
use mail_builder::headers::message_id::MessageId;

use crate::api::{Address, Draft, Error, Result};
use crate::mime::one_line;
use crate::store::{now, random_hex};

/// Addresses go into protocol commands and headers, so only the safe shape is accepted.
pub(crate) fn check_address(field: &'static str, email: &str) -> Result<()> {
    let valid = email.len() <= 254
        && email.is_ascii()
        && !email
            .chars()
            .any(|c| c.is_control() || " <>()[],;:\\\"".contains(c))
        && email
            .split_once('@')
            .is_some_and(|(l, d)| !l.is_empty() && !d.is_empty() && !d.contains('@'));
    if valid {
        Ok(())
    } else {
        Err(Error::Invalid {
            field,
            reason: format!(
                "\"{}\" is not an address beMAIL can send to",
                one_line(email)
            ),
        })
    }
}

/// Everyone the message goes to, once each.
pub(crate) fn recipients(draft: &Draft) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for (field, list) in [("to", &draft.to), ("cc", &draft.cc), ("bcc", &draft.bcc)] {
        for a in list {
            let email = a.email.trim();
            check_address(field, email)?;
            if !out.iter().any(|o| o.eq_ignore_ascii_case(email)) {
                out.push(email.to_owned());
            }
        }
    }
    if out.is_empty() {
        return Err(Error::Invalid {
            field: "to",
            reason: "add at least one recipient".into(),
        });
    }
    Ok(out)
}

fn mime_type(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
    match ext.to_ascii_lowercase().as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "txt" | "log" | "md" => "text/plain",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "zip" => "application/zip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "ics" => "text/calendar",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        _ => "application/octet-stream",
    }
}

fn list(addresses: &[Address]) -> BuilderAddress<'static> {
    BuilderAddress::new_list(
        addresses
            .iter()
            .map(|a| {
                let name = one_line(&a.name);
                BuilderAddress::new_address(
                    (!name.is_empty()).then_some(name),
                    a.email.trim().to_owned(),
                )
            })
            .collect(),
    )
}

pub(crate) struct Built {
    pub bytes: Vec<u8>,
    /// Without the angle brackets.
    pub message_id: String,
}

/// The message as sent. Bcc recipients appear nowhere in it.
pub(crate) fn build(
    sender: &Address,
    draft: &Draft,
    attachments: &[PathBuf],
    in_reply_to: Option<&str>,
    references: &[String],
) -> Result<Built> {
    check_address("email", &sender.email)?;
    let domain = sender.email.rsplit_once('@').map_or("", |(_, d)| d);
    let message_id = format!("{}@{domain}", random_hex());
    let mut builder = MessageBuilder::new()
        .message_id(MessageId::new(message_id.clone()))
        .date(now())
        .from(list(std::slice::from_ref(sender)))
        .subject(one_line(&draft.subject));
    if !draft.to.is_empty() {
        builder = builder.to(list(&draft.to));
    } else if draft.cc.is_empty() {
        builder = builder.to(BuilderAddress::new_group(
            Some("undisclosed-recipients"),
            Vec::new(),
        ));
    }
    if !draft.cc.is_empty() {
        builder = builder.cc(list(&draft.cc));
    }
    if let Some(id) = in_reply_to {
        builder = builder.in_reply_to(MessageId::new(one_line(id)));
    }
    if !references.is_empty() {
        builder = builder.references(MessageId::new_list(references.iter().map(|r| one_line(r))));
    }
    builder = builder.text_body(draft.text.clone());
    if let Some(html) = &draft.html {
        builder = builder.html_body(html.clone());
    }
    for path in attachments {
        let name = path
            .file_name()
            .map(|n| one_line(&n.to_string_lossy()))
            .unwrap_or_else(|| "attachment".into());
        let data = fs::read(path).map_err(|e| Error::Invalid {
            field: "attachments",
            reason: format!("{name}: {e}"),
        })?;
        builder = builder.attachment(mime_type(&name), name, data);
    }
    let bytes = builder
        .write_to_vec()
        .map_err(|e| Error::Storage(e.to_string()))?;
    Ok(Built { bytes, message_id })
}

/// The sender's own copy also records who was blind-copied.
pub(crate) fn with_bcc(bytes: &[u8], bcc: &[Address]) -> Vec<u8> {
    if bcc.is_empty() {
        return bytes.to_vec();
    }
    let addresses: Vec<&str> = bcc.iter().map(|a| a.email.trim()).collect();
    let mut out = format!("Bcc: {}\r\n", addresses.join(",\r\n ")).into_bytes();
    out.extend_from_slice(bytes);
    out
}
