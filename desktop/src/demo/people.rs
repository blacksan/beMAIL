//! Whom the demo suggests: everyone in its mail, and a made-up directory on the servers.

use std::collections::BTreeMap;
use std::time::Duration;

use bemail_engine::*;

use super::DemoService;
use crate::suggest;

/// As if a server had been asked.
const DIRECTORY_TAKES: Duration = Duration::from_millis(350);

const DIRECTORY: [(&str, &str); 12] = [
    ("Amani Baraka", "amani"),
    ("Aisha Mohamed", "aisha"),
    ("Brian Ochieng", "brian"),
    ("Damaris Wairimu", "damaris"),
    ("Daudi Kimani", "daudi"),
    ("Grace Wekesa", "grace"),
    ("Joseph Mutua", "joseph"),
    ("Leah Chebet", "leah"),
    ("Salim Noor", "salim"),
    ("Sandra Atieno", "sandra"),
    ("Sara Lindqvist", "sara"),
    ("Tabitha Moraa", "tabitha"),
];

impl DemoService {
    /// Addresses that begin with `typed` first, then names with a word that does; within
    /// each, those seen most often first.
    pub(super) fn people_in_mail(&self, typed: &str, limit: usize) -> Vec<Address> {
        let mut seen: BTreeMap<String, (usize, Address)> = BTreeMap::new();
        {
            let state = self.state();
            for stored in state.messages.values() {
                let message = &stored.message;
                for person in message
                    .to
                    .iter()
                    .chain(&message.cc)
                    .chain([&message.row.from])
                {
                    seen.entry(person.email.to_lowercase())
                        .or_insert_with(|| (0, person.clone()))
                        .0 += 1;
                }
            }
            for account in &state.accounts {
                seen.remove(&account.settings.email.to_lowercase());
            }
        }
        let mut found: Vec<(bool, usize, Address)> = seen
            .into_values()
            .filter_map(|(times, person)| {
                let by_address =
                    suggest::emphasis(&person.email, typed).is_some_and(|r| r.start == 0);
                (by_address || suggest::emphasis(&person.name, typed).is_some())
                    .then_some((by_address, times, person))
            })
            .collect();
        found.sort_by_key(|(by_address, times, _)| std::cmp::Reverse((*by_address, *times)));
        found
            .into_iter()
            .map(|(_, _, person)| person)
            .take(limit)
            .collect()
    }

    /// Each account's server knows the same people under addresses of its own; the POP3
    /// server has no directory.
    pub(super) fn people_on_server(&self, account: AccountId, typed: &str) -> Result<Vec<Address>> {
        let settings = {
            #[allow(unused_mut)]
            let mut state = self.state();
            #[cfg(test)]
            state.asked.push((account, typed.into()));
            state.account(account)?.settings.clone()
        };
        if settings.kind == AccountKind::Pop3 || typed.chars().count() < 2 {
            return Ok(Vec::new());
        }
        self.network();
        std::thread::sleep(DIRECTORY_TAKES);
        if self.options.offline {
            return Err(Error::Connect {
                host: settings.incoming.host,
                reason: "no answer".into(),
            });
        }
        let place = settings.name.to_lowercase();
        Ok(DIRECTORY
            .iter()
            .map(|(name, local)| Address {
                name: (*name).into(),
                email: format!("{local}@{place}.example.com"),
            })
            .filter(|person| suggest::matches(person, typed))
            .collect())
    }

    /// What the servers' directories were asked, oldest first.
    #[cfg(test)]
    pub fn asked(&self) -> Vec<(AccountId, String)> {
        self.state().asked.clone()
    }
}
