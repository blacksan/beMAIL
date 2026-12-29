//! What the readers on all systems agree on when they fit a mail's sizes and fonts.

/// Wider than this, a fixed width was meant for a desktop.
pub const WIDE: f64 = 300.0;
/// A cell's own width holds its table open, so several of these are too wide together.
pub const WIDE_CELL: f64 = 150.0;

/// A width in pixels, with or without its unit.
pub fn pixels(width: &str) -> Option<f64> {
    let text = width.trim().trim_end_matches("!important").trim_end();
    let number = text.strip_suffix("px").unwrap_or(text).trim();
    number.parse().ok().filter(|w: &f64| w.is_finite())
}

pub fn is_cell(element: &str) -> bool {
    matches!(element, "td" | "th")
}

/// Whether a font is an ordinary one without serifs, which the app's own can stand in for.
pub fn is_plain(family: &str) -> bool {
    let family = family.to_ascii_lowercase().replace("sans-serif", "");
    // Many lists of ordinary fonts end with those for emoji.
    let mut letters = family
        .split(',')
        .filter(|f| !f.contains("emoji") && !f.contains("symbol"))
        .peekable();
    letters.peek().is_some()
        && letters.all(|family| {
            ![
                "serif",
                "mono",
                "courier",
                "consolas",
                "menlo",
                "georgia",
                "times",
                "garamond",
                "cambria",
                "palatino",
                "wingdings",
                "webdings",
                "cursive",
                "fantasy",
                "inherit",
            ]
            .iter()
            .any(|f| family.contains(f))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ordinary_fonts_are_plain() {
        for font in [
            "Arial, sans-serif",
            "'Calibri'",
            "Helvetica Neue,Verdana",
            "-apple-system, 'Segoe UI', Arial, sans-serif, 'Apple Color Emoji', 'Segoe UI Symbol'",
        ] {
            assert!(is_plain(font), "{font}");
        }
        for font in [
            "Georgia, serif",
            "'Courier New', monospace",
            "Wingdings",
            "Symbol",
            "Noto Color Emoji",
            "inherit",
        ] {
            assert!(!is_plain(font), "{font}");
        }
    }

    #[test]
    fn widths_in_pixels() {
        for (text, width) in [
            ("600", Some(600.)),
            (" 600px !important", Some(600.)),
            ("100%", None),
            ("auto", None),
            ("inf", None),
        ] {
            assert_eq!(pixels(text), width, "{text}");
        }
    }
}
