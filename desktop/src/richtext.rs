//! The formatting of the compose editor: bold, italic, underline and bulleted lines over
//! plain text, and the HTML that goes out.

use std::ops::Range;

use crate::html::escape;

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const UNDERLINE: u8 = 4;

/// A line that starts with this is a list item.
pub const BULLET: &str = "• ";

/// The text and one style byte for each byte of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RichText {
    text: String,
    styles: Vec<u8>,
    /// Chosen with nothing selected, for what is typed next at that place.
    pending: Option<(usize, u8)>,
}

impl RichText {
    pub fn plain(text: &str) -> Self {
        Self {
            text: text.to_string(),
            styles: vec![0; text.len()],
            pending: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_formatted(&self) -> bool {
        self.styles.iter().any(|s| *s != 0) || self.text.lines().any(|l| l.starts_with(BULLET))
    }

    /// The editor's text changed to `text`, with the caret now at `caret`. New characters
    /// take the chosen style, or else the style of the character before them.
    pub fn edit(&mut self, text: &str, caret: usize) {
        if text == self.text {
            return;
        }
        let (old, new) = (self.text.as_bytes(), text.as_bytes());
        // The changed span ends at the caret, which disambiguates repeated characters.
        let longest = old.len().min(new.len());
        let mut tail = old
            .iter()
            .rev()
            .zip(new.iter().rev())
            .take(longest)
            .take_while(|(a, b)| a == b)
            .count()
            .min(new.len().saturating_sub(caret));
        let mut head = old
            .iter()
            .zip(new)
            .take(longest - tail)
            .take_while(|(a, b)| a == b)
            .count();
        while !text.is_char_boundary(head) || !self.text.is_char_boundary(head) {
            head -= 1;
        }
        while !text.is_char_boundary(new.len() - tail)
            || !self.text.is_char_boundary(old.len() - tail)
        {
            tail -= 1;
        }
        let inherited = head.checked_sub(1).map_or(0, |ix| self.styles[ix]);
        let style = self
            .pending
            .take()
            .filter(|(at, _)| *at == head)
            .map_or(inherited, |(_, style)| style);
        let inserted = new.len() - tail - head;
        self.styles
            .splice(head..old.len() - tail, std::iter::repeat_n(style, inserted));
        self.text = text.to_string();
    }

    fn style_at_caret(&self, caret: usize) -> u8 {
        self.pending
            .filter(|(at, _)| *at == caret)
            .map(|(_, style)| style)
            .unwrap_or_else(|| {
                caret
                    .checked_sub(1)
                    .and_then(|ix| self.styles.get(ix).copied())
                    .unwrap_or(0)
            })
    }

    /// Whether the toolbar button for `flag` is lit.
    pub fn has(&self, selection: &Range<usize>, flag: u8) -> bool {
        if selection.is_empty() {
            self.style_at_caret(selection.start) & flag != 0
        } else {
            self.styles[self.clamp(selection)]
                .iter()
                .all(|s| s & flag != 0)
        }
    }

    fn clamp(&self, range: &Range<usize>) -> Range<usize> {
        range.start.min(self.styles.len())..range.end.min(self.styles.len())
    }

    pub fn toggle(&mut self, selection: &Range<usize>, flag: u8) {
        if selection.is_empty() {
            let style = self.style_at_caret(selection.start) ^ flag;
            self.pending = Some((selection.start, style));
            return;
        }
        let on = self.has(selection, flag);
        let range = self.clamp(selection);
        for style in &mut self.styles[range] {
            if on {
                *style &= !flag;
            } else {
                *style |= flag;
            }
        }
    }

    /// Adds or removes the bullet on every line the selection touches. Returns the new
    /// selection.
    pub fn toggle_list(&mut self, selection: &Range<usize>) -> Range<usize> {
        let range = self.clamp(selection);
        let first = self.text[..range.start].rfind('\n').map_or(0, |ix| ix + 1);
        let mut starts = vec![first];
        starts.extend(
            self.text[first..range.end]
                .match_indices('\n')
                .map(|(ix, _)| first + ix + 1),
        );
        let remove = starts.iter().all(|at| self.text[*at..].starts_with(BULLET));
        let (mut start, mut end) = (range.start, range.end);
        // From the last line, so earlier positions stay put.
        for at in starts.into_iter().rev() {
            if remove {
                self.text.replace_range(at..at + BULLET.len(), "");
                self.styles.drain(at..at + BULLET.len());
                let pull = |p: usize| {
                    if p > at {
                        p.saturating_sub(BULLET.len()).max(at)
                    } else {
                        p
                    }
                };
                (start, end) = (pull(start), pull(end));
            } else if !self.text[at..].starts_with(BULLET) {
                self.text.insert_str(at, BULLET);
                self.styles
                    .splice(at..at, std::iter::repeat_n(0, BULLET.len()));
                let push = |p: usize| if p >= at { p + BULLET.len() } else { p };
                (start, end) = (push(start), push(end));
            }
        }
        start..end
    }

    /// Styled runs, for drawing the editor.
    pub fn runs(&self) -> Vec<(Range<usize>, u8)> {
        let mut runs: Vec<(Range<usize>, u8)> = Vec::new();
        for (ix, style) in self.styles.iter().enumerate() {
            match runs.last_mut() {
                Some((range, last)) if last == style && range.end == ix => range.end = ix + 1,
                _ if *style != 0 => runs.push((ix..ix + 1, *style)),
                _ => {}
            }
        }
        runs
    }

    fn inline_html(&self, range: Range<usize>) -> String {
        let mut out = String::new();
        let mut from = range.start;
        while from < range.end {
            let style = self.styles[from];
            let mut to = from + 1;
            while to < range.end && self.styles[to] == style {
                to += 1;
            }
            let tags = [(BOLD, "strong"), (ITALIC, "em"), (UNDERLINE, "u")];
            for (flag, tag) in tags {
                if style & flag != 0 {
                    out.push_str(&format!("<{tag}>"));
                }
            }
            out.push_str(&escape(&self.text[from..to]));
            for (flag, tag) in tags.iter().rev() {
                if style & flag != 0 {
                    out.push_str(&format!("</{tag}>"));
                }
            }
            from = to;
        }
        out
    }

    /// The HTML body. All text is escaped.
    pub fn html(&self) -> String {
        let mut out = String::new();
        let mut in_list = false;
        let mut at = 0;
        for line in self.text.split('\n') {
            let end = at + line.len();
            if line.starts_with(BULLET) {
                if !in_list {
                    out.push_str("<ul>");
                    in_list = true;
                }
                out.push_str("<li>");
                out.push_str(&self.inline_html(at + BULLET.len()..end));
                out.push_str("</li>");
            } else {
                if in_list {
                    out.push_str("</ul>");
                    in_list = false;
                }
                out.push_str("<div>");
                if line.is_empty() {
                    out.push_str("<br>");
                } else {
                    out.push_str(&self.inline_html(at..end));
                }
                out.push_str("</div>");
            }
            at = end + 1;
        }
        if in_list {
            out.push_str("</ul>");
        }
        out
    }

    /// Reads back the HTML [`Self::html`] writes, for reopening a saved draft. Stops at the
    /// quoted original.
    pub fn from_html(html: &str) -> Self {
        let mut out = Self::default();
        let mut style = 0;
        let mut rest = html;
        let mut lines = 0;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('<') {
                let Some((tag, tail)) = after.split_once('>') else {
                    break;
                };
                match tag {
                    "div" | "li" => {
                        if lines > 0 {
                            out.push("\n", 0);
                        }
                        lines += 1;
                        if tag == "li" {
                            out.push(BULLET, 0);
                        }
                    }
                    "strong" => style |= BOLD,
                    "/strong" => style &= !BOLD,
                    "em" => style |= ITALIC,
                    "/em" => style &= !ITALIC,
                    "u" => style |= UNDERLINE,
                    "/u" => style &= !UNDERLINE,
                    // Only the quote and the space before it use these.
                    "p" | "blockquote" => break,
                    _ => {}
                }
                rest = tail;
            } else {
                let end = rest.find('<').unwrap_or(rest.len());
                out.push(&unescape(&rest[..end]), style);
                rest = &rest[end..];
            }
        }
        out
    }

    fn push(&mut self, text: &str, style: u8) {
        self.text.push_str(text);
        self.styles.extend(std::iter::repeat_n(style, text.len()));
    }
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_keeps_the_style_of_the_text_before() {
        let mut text = RichText::plain("ab cd");
        text.toggle(&(0..2), BOLD);
        text.edit("abX cd", 3);
        assert_eq!(text.html(), "<div><strong>abX</strong> cd</div>");
        text.edit("X cd", 0);
        assert_eq!(text.runs(), vec![(0..1, BOLD)]);
    }

    #[test]
    fn a_style_chosen_at_the_caret_applies_to_new_text() {
        let mut text = RichText::plain("a");
        text.toggle(&(1..1), ITALIC);
        assert!(text.has(&(1..1), ITALIC));
        text.edit("ab", 2);
        text.edit("abc", 3);
        assert_eq!(text.html(), "<div>a<em>bc</em></div>");
    }

    #[test]
    fn repeated_characters_are_placed_by_the_caret() {
        let mut text = RichText::plain("aa");
        text.toggle(&(0..1), BOLD);
        // A letter typed between the bold one and the plain one.
        text.edit("aaa", 2);
        assert_eq!(text.runs(), vec![(0..2, BOLD)]);
    }

    #[test]
    fn lists_and_escaping() {
        let mut text = RichText::plain("Bring <this> & that\ntea\ncake\nbye");
        let selection = text.toggle_list(&(20..28));
        assert_eq!(text.text(), "Bring <this> & that\n• tea\n• cake\nbye");
        assert_eq!(&text.text()[selection.clone()], "tea\n• cake");
        assert_eq!(
            text.html(),
            "<div>Bring &lt;this&gt; &amp; that</div><ul><li>tea</li><li>cake</li></ul><div>bye</div>"
        );
        text.toggle_list(&selection);
        assert_eq!(text.text(), "Bring <this> & that\ntea\ncake\nbye");
        assert!(!text.is_formatted());
    }

    #[test]
    fn saved_html_reads_back() {
        let mut text = RichText::plain("é <b> & x\n\n• one\nend");
        text.toggle(&(0..2), BOLD);
        text.toggle(&(0..6), UNDERLINE);
        let html = format!(
            "{}<p>On x, y wrote:</p><blockquote>q</blockquote>",
            text.html()
        );
        let back = RichText::from_html(&html);
        assert_eq!(back.text(), text.text());
        assert_eq!(back.runs(), text.runs());
    }
}
