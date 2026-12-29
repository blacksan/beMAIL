//! Whom to offer while a recipient is typed. The numbers, delays and rules are those of
//! Android's `ComposeViewModel.kt`; the window's side is `ui/compose/suggestions.rs`.

use std::ops::Range;
use std::time::Duration;

use bemail_engine::Address;
use unicode_normalization::{UnicodeNormalization as _, char::is_combining_mark};

/// How many are looked up in the mail. Those there is no room for still count as known.
pub const LOOKED_UP: usize = 50;
const MAX_FROM_MAIL: usize = 5;
/// Those only the server knows come after, so that they push out nobody from the user's mail.
const MAX_FROM_DIRECTORY: usize = 3;
pub const DELAY: Duration = Duration::from_millis(80);
/// Longer, as the server is asked.
pub const DIRECTORY_DELAY: Duration = Duration::from_millis(220);

/// Without accents and case, as the engine compares.
fn plain(text: &str) -> String {
    text.nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect()
}

/// Where in `text` a word begins with `typed`.
pub fn emphasis(text: &str, typed: &str) -> Option<Range<usize>> {
    let wanted = plain(typed);
    if wanted.is_empty() {
        return None;
    }
    let mut inside_word = false;
    for (start, c) in text.char_indices() {
        if is_combining_mark(c) {
            continue;
        }
        let begins = !inside_word;
        inside_word = c.is_alphanumeric();
        let rest = &text[start..];
        if !begins || !plain(rest).starts_with(&wanted) {
            continue;
        }
        let end = rest
            .char_indices()
            .find(|(at, c)| !is_combining_mark(*c) && plain(&rest[..*at]).len() >= wanted.len())
            .map_or(text.len(), |(at, _)| start + at);
        return Some(start..end);
    }
    None
}

/// Whether a word of the name or the address begins with `typed`.
pub fn matches(person: &Address, typed: &str) -> bool {
    [&person.name, &person.email]
        .into_iter()
        .any(|text| emphasis(text, typed).is_some())
}

/// Those from the mail, then those only the directory knows; nobody twice and nobody who
/// is `added` already.
pub fn choose<'a>(
    mail: &[Address],
    directory: &[Address],
    added: impl Iterator<Item = &'a Address>,
) -> Vec<Address> {
    let mut left_out: std::collections::HashSet<String> =
        added.map(|a| a.email.to_lowercase()).collect();
    let mut fresh = |list: &[Address]| -> Vec<Address> {
        list.iter()
            .filter(|a| crate::mail::valid_email(&a.email))
            .filter(|a| left_out.insert(a.email.to_lowercase()))
            .cloned()
            .collect()
    };
    let mut people = fresh(mail);
    people.truncate(MAX_FROM_MAIL);
    people.extend(fresh(directory).into_iter().take(MAX_FROM_DIRECTORY));
    people
}

/// Written to the end, so Enter means this address and not a suggestion.
fn is_complete(typed: &str) -> bool {
    crate::mail::valid_email(typed)
        && typed
            .rsplit_once('@')
            .is_some_and(|(_, domain)| domain.contains('.'))
}

/// The list under a field.
pub struct Offer {
    pub people: Vec<Address>,
    pub typed: String,
    /// Picked with the arrow keys.
    picked: Option<usize>,
}

impl Offer {
    pub fn new(typed: &str, people: Vec<Address>) -> Self {
        Self {
            people,
            typed: typed.into(),
            picked: None,
        }
    }

    /// The one Enter and Tab take: the picked one, else the first, unless a whole address
    /// has been typed.
    pub fn current(&self) -> Option<usize> {
        self.picked
            .or_else(|| (!self.people.is_empty() && !is_complete(&self.typed)).then_some(0))
    }

    /// Up or down, going round at the ends.
    pub fn step(&mut self, down: bool) {
        let Some(last) = self.people.len().checked_sub(1) else {
            return;
        };
        self.picked = Some(match (self.current(), down) {
            (None, true) => 0,
            (None, false) => last,
            (Some(ix), true) => {
                if ix == last {
                    0
                } else {
                    ix + 1
                }
            }
            (Some(ix), false) => ix.checked_sub(1).unwrap_or(last),
        });
    }

    /// More was typed: those that no longer fit go at once, before anyone is looked up.
    pub fn narrow(&mut self, typed: &str) {
        self.people.retain(|person| matches(person, typed));
        self.typed = typed.into();
        self.picked = None;
    }

    /// An answer for the same words. What was picked stays picked.
    pub fn replace(&mut self, people: Vec<Address>) {
        let picked = self.picked.and_then(|ix| self.people.get(ix));
        self.picked = picked.and_then(|old| people.iter().position(|p| p.email == old.email));
        self.people = people;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(name: &str, email: &str) -> Address {
        Address {
            name: name.into(),
            email: email.into(),
        }
    }

    fn emails(people: &[Address]) -> Vec<&str> {
        people.iter().map(|p| p.email.as_str()).collect()
    }

    #[test]
    fn five_from_the_mail_then_three_from_the_directory() {
        let mail: Vec<Address> = (1..=8)
            .map(|n| person("", &format!("brian{n}@example.com")))
            .collect();
        let staff = [
            // Known from the mail, though there was no room to show it.
            person("Brian Seven", "BRIAN7@example.com"),
            person("Michael Brian", "michael@office.test"),
            person("Broken", "not an address"),
            person("Brianna", "brianna@office.test"),
            person("Brianna", "Brianna@office.test"),
            person("Bridget", "bridget@office.test"),
            person("Brice", "brice@office.test"),
        ];
        let people = choose(&mail, &staff, [person("", "Brian2@example.com")].iter());
        assert_eq!(
            emails(&people),
            [
                "brian1@example.com",
                "brian3@example.com",
                "brian4@example.com",
                "brian5@example.com",
                "brian6@example.com",
                "michael@office.test",
                "brianna@office.test",
                "bridget@office.test",
            ]
        );
    }

    #[test]
    fn the_typed_part_is_found_at_the_start_of_words() {
        let marked = |text: &'static str, typed: &str| emphasis(text, typed).map(|r| &text[r]);
        assert_eq!(marked("Tomás Rivera", "TOMA"), Some("Tomá"));
        assert_eq!(marked("Tomás Rivera", "tomas r"), Some("Tomás R"));
        assert_eq!(marked("Toma\u{301}s", "toma"), Some("Toma\u{301}"));
        assert_eq!(marked("Tomás Rivera", "riv"), Some("Riv"));
        assert_eq!(marked("Tomás Rivera", "ivera"), None);
        assert_eq!(
            marked("sam@office.test", "office.test"),
            Some("office.test")
        );
        assert_eq!(marked("Sam", ""), None);
        assert!(matches(&person("", "sam@office.test"), "off"));
        assert!(!matches(&person("Sam", "sam@office.test"), "am"));
    }

    #[test]
    fn enter_takes_the_first_unless_an_address_is_complete() {
        let people = vec![person("A", "a@x.test"), person("B", "b@x.test")];
        let mut offer = Offer::new("x", people.clone());
        assert_eq!(offer.current(), Some(0));
        offer.step(true);
        assert_eq!(offer.current(), Some(1));
        offer.step(true);
        assert_eq!(offer.current(), Some(0));
        offer.step(false);
        assert_eq!(offer.current(), Some(1));

        // Still being written.
        assert_eq!(Offer::new("a@x", people.clone()).current(), Some(0));
        let mut whole = Offer::new("a@x.tes", people);
        assert_eq!(whole.current(), None);
        whole.step(false);
        assert_eq!(whole.current(), Some(1));
    }

    #[test]
    fn a_later_answer_keeps_what_was_picked() {
        let (a, b, c) = (
            person("Ann", "ann@x.test"),
            person("Abe", "abe@x.test"),
            person("Ada", "ada@x.test"),
        );
        let mut offer = Offer::new("a", vec![a.clone(), b.clone()]);
        offer.step(true);
        offer.replace(vec![a.clone(), c.clone(), b.clone()]);
        assert_eq!(offer.current(), Some(2));
        offer.replace(vec![a, c]);
        assert_eq!(offer.current(), Some(0));
        offer.narrow("ad");
        assert_eq!(emails(&offer.people), ["ada@x.test"]);
    }
}
