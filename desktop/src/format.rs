//! Dates, sizes and names as the lists show them.

use bemail_engine::{Address, Timestamp};
use jiff::tz::TimeZone;
use jiff::{Timestamp as Instant, Zoned};

pub fn now() -> Timestamp {
    Instant::now().as_second()
}

fn zoned(at: Timestamp, zone: &TimeZone) -> Zoned {
    Instant::from_second(at)
        .unwrap_or(Instant::UNIX_EPOCH)
        .to_zoned(zone.clone())
}

/// The short time in a list row: the clock today, the weekday this week, else the date.
pub fn list_time(at: Timestamp, now: Timestamp, zone: &TimeZone) -> String {
    let (at, now) = (zoned(at, zone), zoned(now, zone));
    let days = (now.date().since(at.date())).map_or(0, |span| span.get_days());
    let format = match days {
        0 => "%H:%M",
        1..=6 => "%a",
        _ if at.year() == now.year() => "%-d %b",
        _ => "%-d %b %Y",
    };
    at.strftime(format).to_string()
}

/// The date above an open message.
pub fn long_time(at: Timestamp, now: Timestamp, zone: &TimeZone) -> String {
    let (at, now) = (zoned(at, zone), zoned(now, zone));
    if at.date() == now.date() {
        at.strftime("Today, %H:%M").to_string()
    } else if at.year() == now.year() {
        at.strftime("%-d %b, %H:%M").to_string()
    } else {
        at.strftime("%-d %b %Y, %H:%M").to_string()
    }
}

pub fn clock(at: Timestamp, zone: &TimeZone) -> String {
    zoned(at, zone).strftime("%H:%M").to_string()
}

pub fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.),
    }
}

/// The name to show for an address.
pub fn name(address: &Address) -> &str {
    if address.name.trim().is_empty() {
        &address.email
    } else {
        address.name.trim()
    }
}

pub fn initials(address: &Address) -> String {
    name(address)
        .split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// A stable avatar colour for an address.
pub fn colour(address: &Address) -> u32 {
    const COLOURS: [u32; 8] = [
        0x5B3FA8, 0x14606B, 0x8A2D3B, 0x3E5A2A, 0x2B3A67, 0x4A2E1F, 0x5C2450, 0x1F3B57,
    ];
    // The made-up people of the demo wear the colours of the design.
    if let Some(colour) = crate::demo::colour(address) {
        return colour;
    }
    let mut hash = address.email.bytes().fold(2_166_136_261u32, |h, b| {
        (h ^ u32::from(b.to_ascii_lowercase())).wrapping_mul(16_777_619)
    });
    // Mixed once more: similar addresses otherwise land on the same few colours.
    hash = (hash ^ (hash >> 16)).wrapping_mul(0x85eb_ca6b);
    hash = (hash ^ (hash >> 13)).wrapping_mul(0xc2b2_ae35);
    hash ^= hash >> 16;
    COLOURS[hash as usize % COLOURS.len()]
}

/// "to you, Wanjiru Kamau and Leila Hassan"
pub fn recipients(to: &[Address], cc: &[Address], own: &[String]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for address in to.iter().chain(cc) {
        if own.iter().any(|o| o.eq_ignore_ascii_case(&address.email)) {
            names.insert(0, "you");
        } else {
            names.push(name(address));
        }
    }
    match names.as_slice() {
        [] => String::new(),
        [one] => format!("to {one}"),
        [first @ .., last] if first.len() <= 3 => format!("to {} and {last}", first.join(", ")),
        more => format!("to {} and {} others", more[..3].join(", "), more.len() - 3),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(name: &str, email: &str) -> Address {
        Address {
            name: name.into(),
            email: email.into(),
        }
    }

    #[test]
    fn list_times_get_coarser_with_age() {
        let zone = TimeZone::UTC;
        // Monday 28 December 2026, 19:00 UTC.
        let now = 1_798_484_400;
        assert_eq!(list_time(now - 3600, now, &zone), "18:00");
        assert_eq!(list_time(now - 86_400, now, &zone), "Sun");
        assert_eq!(list_time(now - 20 * 86_400, now, &zone), "8 Dec");
        assert_eq!(list_time(now - 400 * 86_400, now, &zone), "23 Nov 2025");
    }

    #[test]
    fn names_initials_and_recipients() {
        let tomas = address("Tomás Rivera", "t@example.com");
        assert_eq!(initials(&tomas), "TR");
        assert_eq!(initials(&address("", "zed@example.com")), "Z");
        let me = address("", "me@example.com");
        assert_eq!(
            recipients(&[tomas.clone(), me], &[], &["ME@example.com".into()]),
            "to you and Tomás Rivera"
        );
        assert_eq!(size(38 * 1024), "38 KB");
        assert_eq!(size(1_258_291), "1.2 MB");
    }
}
