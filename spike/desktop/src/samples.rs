//! The HTML sample mail. Every sender is made up.

pub struct Sample {
    pub sender: &'static str,
    pub colour: u32,
    pub subject: &'static str,
    pub preview: &'static str,
    pub time: &'static str,
    pub account: u8,
    pub html: String,
}

pub const HOSTILE_SUBJECT: &str = "HTML: hostile content test";

/// `beacon` is the base URL the hostile sample tries to reach.
pub fn all(beacon: &str) -> Vec<Sample> {
    vec![
        Sample {
            sender: "Allotment Letter",
            colour: 0x3E5A2A,
            subject: "HTML: seed swap newsletter",
            preview: "The autumn seed swap is on. Bring what you have spare.",
            time: "Sat",
            account: 0,
            html: include_str!("../assets/samples/newsletter.html").into(),
        },
        Sample {
            sender: "Corner Hardware",
            colour: 0x14606B,
            subject: "HTML: receipt 20-1187",
            preview: "Paid by card on 14 December. Total 19.05.",
            time: "Sat",
            account: 0,
            html: include_str!("../assets/samples/receipt.html").into(),
        },
        Sample {
            sender: "Hall Bookings",
            colour: 0x2B3A67,
            subject: "HTML: wide room timetable",
            preview: "Room bookings for the next two weeks.",
            time: "Fri",
            account: 1,
            html: include_str!("../assets/samples/wide.html").into(),
        },
        Sample {
            sender: "Unknown Sender",
            colour: 0x8A2D3B,
            subject: HOSTILE_SUBJECT,
            preview: "Script, tracking pixel, form, iframe and meta refresh.",
            time: "Fri",
            account: 2,
            html: include_str!("../assets/samples/hostile.html").replace("{{BEACON}}", beacon),
        },
    ]
}
