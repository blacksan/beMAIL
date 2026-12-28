//! Sends the outbox.

use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::api::{AccountKind, AccountSettings, Error, Event, Result};
use crate::compose;
use crate::engine::Inner;
use crate::mime;
use crate::smtp::{self, Envelope, Outcome};
use crate::store::{NewMessage, Placement, QueuedDraft, now};

/// The error of a message that may or may not have been sent.
pub const INTERRUPTED: &str = "The connection was lost just as the message was being sent, so it may or may not have gone. Check before sending it again";
/// A server that keeps saying "later" is given up on after this many tries.
const MAX_REFUSALS: u32 = 20;

/// These providers file what they send by themselves.
fn saves_sent_itself(settings: &AccountSettings) -> bool {
    let host = settings.outgoing.host.to_ascii_lowercase();
    [
        "gmail.com",
        "googlemail.com",
        "office365.com",
        "outlook.com",
    ]
    .iter()
    .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

fn sent_copy(inner: &Inner, q: &QueuedDraft, bytes: &[u8]) -> Result<NewMessage> {
    let copy = compose::with_bcc(bytes, &q.draft.bcc);
    let parsed = mime::parse(&copy);
    let has_attachments = !parsed.attachments.is_empty();
    let raw = inner.store.save_bytes(&copy)?;
    Ok(NewMessage {
        place: Placement {
            account: q.account,
            folder: 0,
            uid: None,
            unread: false,
            starred: false,
            gone: false,
            size: copy.len() as u64,
        },
        parsed,
        has_attachments,
        raw: Some(raw),
    })
}

fn failed(inner: &Inner, q: &QueuedDraft, error: Error, text: &str) -> Result<()> {
    if inner.store.fail_draft(q.id, q.token, text)? {
        inner.emit(Event::SendFailed {
            account: q.account,
            subject: q.draft.subject.clone(),
            error,
        });
        inner.emit(Event::DraftsChanged);
    }
    Ok(())
}

fn send(inner: &Inner, q: &QueuedDraft) -> Result<()> {
    let settings = inner.store.account_settings(q.account)?;
    let prepared = inner.credentials(q.account, &settings).and_then(|c| {
        Ok((
            c,
            compose::recipients(&q.draft)?,
            inner.store.outgoing_bytes(q.id)?,
        ))
    });
    let (creds, recipients, bytes) = match prepared {
        Ok(p) => p,
        Err(e) => return failed(inner, q, e.clone(), &e.to_string()),
    };
    let outcome = smtp::submit(
        &inner.network,
        &settings.outgoing,
        inner.stop.clone(),
        &creds,
        &Envelope {
            from: &settings.email,
            recipients: &recipients,
            data: &bytes,
        },
        &mut || inner.store.begin_data(q.id, q.token),
    );
    match outcome {
        Outcome::Sent => {
            // The message is out: from here on it must never go back into the queue.
            let copy = (settings.kind == AccountKind::Pop3 || !saves_sent_itself(&settings))
                .then(|| sent_copy(inner, q, &bytes))
                .and_then(|c| c.ok())
                .map(|c| (c, settings.kind != AccountKind::Pop3));
            inner.store.draft_sent(q.id, copy)?;
            inner.emit(Event::Sent {
                account: q.account,
                subject: q.draft.subject.clone(),
            });
            inner.emit(Event::DraftsChanged);
            inner.emit(Event::MailChanged {
                account: q.account,
                new: Vec::new(),
            });
            inner.wake(q.account);
        }
        Outcome::Retry(error) => {
            let attempts = q.attempts.saturating_add(1);
            if matches!(error, Error::Server(_)) && attempts >= MAX_REFUSALS {
                return failed(inner, q, error.clone(), &error.to_string());
            }
            let delay = inner
                .options
                .retry_delay
                .saturating_mul(1 << attempts.min(8).saturating_sub(1))
                .min(Duration::from_secs(3600));
            inner.store.retry_draft(
                q.id,
                q.token,
                now() + delay.as_secs().max(1) as i64,
                attempts,
                &error,
            )?;
        }
        Outcome::Failed(error) => return failed(inner, q, error.clone(), &error.to_string()),
        Outcome::Unknown => {
            return failed(inner, q, Error::Server(INTERRUPTED.into()), INTERRUPTED);
        }
        Outcome::Cancelled => {}
    }
    Ok(())
}

pub(crate) fn run(inner: &Inner) {
    let signal = &inner.sender;
    while !inner.stop.load(Ordering::SeqCst) {
        signal.wake.store(false, Ordering::SeqCst);
        let mut pause = Duration::from_secs(60);
        match inner.store.next_queued() {
            Ok(Some(q)) => {
                let wait = q.send_at - now();
                if wait <= 0 {
                    match send(inner, &q) {
                        Ok(()) => continue,
                        Err(_) => log::error!("the outbox could not be processed"),
                    }
                } else {
                    pause = Duration::from_secs(wait.min(60) as u64);
                }
            }
            Ok(None) => {}
            Err(_) => log::error!("the outbox could not be read"),
        }
        signal.wait(pause);
    }
}
