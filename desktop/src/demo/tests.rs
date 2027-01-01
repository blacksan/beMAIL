use bemail_engine::*;

use super::*;

fn demo() -> DemoService {
    DemoService::new(Options {
        bulk: 100,
        ..Options::default()
    })
}

#[test]
fn search_matches_word_starts() {
    let demo = demo();
    let find = |search: &str| {
        demo.list(&Query {
            search: search.into(),
            ..Query::default()
        })
        .map(|ids| ids.len())
    };
    assert!(find("venu").is_ok_and(|n| n >= 1));
    assert_eq!(find("enue"), Ok(0));
}

#[test]
fn a_queued_message_can_be_taken_back() {
    let demo = demo();
    let account = demo.accounts().expect("accounts")[0].id;
    let mut draft = crate::mail::blank_draft(account);
    draft.to = crate::mail::parse_addresses("a@example.com").0;
    let id = demo.send(draft, 60).expect("queued");
    assert_eq!(demo.counts().expect("counts").outbox, 1);
    let outbox = Query {
        scope: Scope::Outbox,
        ..Query::default()
    };
    assert_eq!(demo.list(&outbox).expect("outbox").len(), 1);
    assert_eq!(demo.cancel_send(id), Ok(true));
    assert_eq!(demo.cancel_send(id), Ok(false));
    assert_eq!(demo.counts().expect("counts").outbox, 0);
    assert!(
        demo.drafts()
            .expect("drafts")
            .iter()
            .any(|d| d.id == Some(id))
    );
}

#[test]
fn gmail_is_honestly_unsupported_and_passwords_are_checked() {
    let demo = demo();
    let mut settings = demo.discover("x@example.org").expect("ok").expect("found");
    assert_eq!(
        demo.test_account(&settings, &Secret::new("wrong".into())),
        Err(Error::Refused {
            host: settings.incoming.host.clone(),
            reason: "authentication failed".into(),
        })
    );
    settings.kind = AccountKind::Gmail;
    assert_eq!(
        demo.add_account(settings, Secret::new("x".into())),
        Err(Error::Unsupported("Gmail sign-in"))
    );
}
