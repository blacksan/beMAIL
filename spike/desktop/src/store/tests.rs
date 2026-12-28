use std::path::PathBuf;

use super::*;

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn store(name: &str, count: usize) -> (Temp, Store) {
    let path = std::env::temp_dir().join(format!("bemail-test-{name}-{}.db", std::process::id()));
    let options = Seed {
        count,
        beacon: "http://tracker.example.com",
    };
    seed(&path, &options).unwrap();
    let store = Store::open(&path).unwrap();
    (Temp(path), store)
}

fn view(scope: Scope, chip: Chip, search: &str) -> ViewQuery {
    ViewQuery {
        scope,
        chip,
        search: search.into(),
        oldest_first: false,
    }
}

#[test]
fn seeds_the_requested_count_with_mock_mail_first() {
    let (_t, store) = store("count", 500);
    assert_eq!(store.total().unwrap(), 500);
    let ids = store.ids(&ViewQuery::default()).unwrap();
    let rows = store.rows(&ids[..3]).unwrap();
    assert_eq!(rows[0].sender, "Achieng Otieno");
    assert_eq!(rows[1].subject, "Budget review moved to Thursday");
    assert_eq!(rows[2].sender, "Harbour Books");
}

#[test]
fn seed_is_deterministic() {
    let (_a, first) = store("det-a", 300);
    let (_b, second) = store("det-b", 300);
    let subjects = |s: &Store| {
        let ids = s.ids(&ViewQuery::default()).unwrap();
        let rows = s.rows(&ids).unwrap();
        rows.into_iter().map(|r| r.subject).collect::<Vec<_>>()
    };
    assert_eq!(subjects(&first), subjects(&second));
}

#[test]
fn pages_keep_the_order_of_the_ids() {
    let (_t, store) = store("pages", 400);
    let ids = store.ids(&ViewQuery::default()).unwrap();
    assert!(ids.windows(2).all(|w| w[0] > w[1]));
    let page: Vec<i64> = store
        .rows(&ids[100..200])
        .unwrap()
        .iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(page, ids[100..200]);
    let oldest = store
        .ids(&ViewQuery {
            oldest_first: true,
            ..ViewQuery::default()
        })
        .unwrap();
    assert_eq!(oldest.first(), ids.last());
}

#[test]
fn chips_and_scopes_filter() {
    let (_t, store) = store("filter", 600);
    let count = |q: &ViewQuery| store.ids(q).unwrap().len();
    assert_eq!(count(&view(Scope::AllInboxes, Chip::Unread, "")), 2);
    assert_eq!(count(&view(Scope::Drafts, Chip::All, "")), 1);
    for (chip, account) in [(Chip::Personal, 0), (Chip::Work, 1)] {
        let ids = store.ids(&view(Scope::AllInboxes, chip, "")).unwrap();
        assert!(!ids.is_empty());
        assert!(
            ids.iter()
                .all(|id| store.message(*id).unwrap().unwrap().account == account)
        );
    }
    assert!(
        count(&view(Scope::AllMail(1), Chip::All, ""))
            > count(&view(Scope::Inbox(1), Chip::All, ""))
    );
}

#[test]
fn search_matches_prefixes_and_ignores_query_syntax() {
    let (_t, store) = store("search", 600);
    let find = |text: &str| {
        store
            .ids(&view(Scope::AllInboxes, Chip::All, text))
            .unwrap()
    };
    let venue = find("venue photo");
    assert_eq!(
        store.message(venue[0]).unwrap().unwrap().row.sender,
        "Achieng Otieno"
    );
    // Diacritics are folded, and FTS operators in user text are not interpreted.
    assert!(!find("tomas").is_empty());
    assert!(find("zzzqqq").is_empty());
    find("\"unbalanced AND NEAR( *");
    assert_eq!(find("   ").len(), find("").len());
}

#[test]
fn reading_and_moving_update_counts() {
    let (_t, store) = store("counts", 100);
    let ids = store.ids(&ViewQuery::default()).unwrap();
    assert_eq!(store.counts().unwrap().unread_inboxes, 2);
    store.mark_read(ids[0]).unwrap();
    assert_eq!(store.counts().unwrap().unread_inboxes, 1);
    store.move_to(ids[0], "trash").unwrap();
    assert!(!store.ids(&ViewQuery::default()).unwrap().contains(&ids[0]));
}
