//! HTML mail: sanitising, the content security policy, and the plain-text fallback.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use ammonia::{Builder, UrlRelative};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bemail_engine::colour::{HtmlTheme, Role};
use bemail_engine::fit::{WIDE, WIDE_CELL, is_cell, is_plain, pixels};
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};

use crate::css;

pub struct Prepared {
    /// A complete document ready for the web view.
    pub document: String,
    /// Remote content was present and has been left out.
    pub blocked_remote: bool,
}

pub fn csp(allow_remote: bool) -> String {
    let images = if allow_remote {
        "data: cid: https:"
    } else {
        "data: cid:"
    };
    format!("default-src 'none'; img-src {images}; style-src 'unsafe-inline'; font-src data:")
}

/// Collects the text of the `<style>` elements, which the cleaner drops.
#[derive(Default)]
struct Styles {
    inside: Cell<bool>,
    text: RefCell<String>,
}

impl TokenSink for Styles {
    type Handle = ();

    fn process_token(&self, token: Token, _: u64) -> TokenSinkResult<()> {
        match token {
            Token::TagToken(tag) => {
                let start = tag.kind == TagKind::StartTag;
                let elsewhere = tag.attrs.iter().any(|a| {
                    let media = a.value.to_ascii_lowercase();
                    &*a.name.local == "media"
                        && (media.trim() == "print"
                            || media.contains("prefers-color-scheme") && media.contains("dark"))
                });
                self.inside
                    .set(start && &*tag.name == "style" && !elsewhere);
                if start {
                    // As a browser would, so that "<style>" inside these is not taken.
                    return match &*tag.name {
                        "style" | "iframe" | "xmp" | "noembed" | "noframes" | "noscript" => {
                            TokenSinkResult::RawData(RawKind::Rawtext)
                        }
                        "title" | "textarea" => TokenSinkResult::RawData(RawKind::Rcdata),
                        "script" => TokenSinkResult::RawData(RawKind::ScriptData),
                        _ => TokenSinkResult::Continue,
                    };
                }
            }
            Token::CharacterTokens(chars) if self.inside.get() => {
                self.text.borrow_mut().push_str(&chars);
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

/// The sanitised contents of all `<style>` blocks.
fn style_blocks(html: &str, theme: Option<&HtmlTheme>) -> String {
    let tokenizer = Tokenizer::new(Styles::default(), TokenizerOpts::default());
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from_slice(html));
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    let text = tokenizer.sink.text.borrow();
    css::stylesheet(&text, theme)
}

/// Ties the returned value's lifetime to the input, which closures cannot say.
fn attribute_rule<F>(rule: F) -> F
where
    F: for<'u> Fn(&str, &str, &'u str) -> Option<Cow<'u, str>> + Send + Sync + 'static,
{
    rule
}

/// A mail that names more different widths than this keeps the others fixed.
const MOST_WIDTHS: usize = 40;

/// The fixed widths outside `<style>` blocks, from which come the rules for a reader too
/// narrow for them. A wide enough reader shows the mail exactly as it was built.
#[derive(Default)]
struct Widths {
    /// As text, the way they were written out again: of tables, cells and pictures.
    tables: BTreeSet<String>,
    cells: BTreeSet<String>,
    pictures: BTreeSet<String>,
    /// The same in `style` attributes, where every other element counts with the tables.
    styled: BTreeSet<String>,
    styled_cells: BTreeSet<String>,
    styled_pictures: BTreeSet<String>,
    least: BTreeSet<String>,
    /// The width the mail needs.
    needs: f64,
}

impl Widths {
    /// Takes note of a width and says whether it will give way.
    fn add(&mut self, element: &str, property: &str, styled: bool, width: f64) -> bool {
        let cell = is_cell(element);
        let (set, limit) = match (property, styled) {
            ("min-width", _) => (&mut self.least, WIDE_CELL),
            (_, false) if element == "img" => (&mut self.pictures, WIDE_CELL),
            (_, false) if cell => (&mut self.cells, WIDE_CELL),
            (_, false) => (&mut self.tables, WIDE),
            (_, true) if element == "img" => (&mut self.styled_pictures, WIDE_CELL),
            (_, true) if cell => (&mut self.styled_cells, WIDE_CELL),
            (_, true) => (&mut self.styled, WIDE),
        };
        let name = width.to_string();
        if width <= limit || (set.len() >= MOST_WIDTHS && !set.contains(&name)) {
            return false;
        }
        set.insert(name);
        // Hardly a cell is alone in its row.
        self.needs = self.needs.max(if cell { width * 2. } else { width });
        true
    }

    fn rules(&self) -> String {
        if self.needs == 0. {
            return String::new();
        }
        // `:where` counts for nothing, as the attribute itself does, so that the mail's own
        // rules win.
        let mut out = format!(
            "@media (max-width:{}px){{:where(img){{max-width:100%}}",
            self.needs + css::AROUND
        );
        for w in &self.tables {
            let _ = write!(
                out,
                ":where(table[width=\"{w}\"]){{width:100%;max-width:{w}px}}"
            );
        }
        for w in &self.cells {
            let _ = write!(out, ":where([width=\"{w}\"]):where(td,th){{width:auto}}");
        }
        for w in &self.pictures {
            let _ = write!(out, ":where(img[width=\"{w}\"]){{height:auto}}");
        }
        let named = |elements: &str, property: &str, w: &str| {
            format!(
                ":is({elements}):is([style^=\"{property}:{w}px\"],[style*=\";{property}:{w}px\"])"
            )
        };
        for w in &self.styled {
            let _ = write!(
                out,
                "{}{{width:100%!important;max-width:{w}px!important;box-sizing:border-box!important}}",
                named(":not(td,th,img)", "width", w)
            );
        }
        for w in &self.styled_cells {
            let _ = write!(
                out,
                "{}{{width:auto!important}}",
                named("td,th", "width", w)
            );
        }
        for w in &self.styled_pictures {
            let _ = write!(out, "{}{{height:auto!important}}", named("img", "width", w));
        }
        for w in &self.least {
            let _ = write!(
                out,
                "{}{{min-width:0!important}}",
                named("*", "min-width", w)
            );
        }
        out.push('}');
        out
    }
}

struct Clean {
    body: String,
    /// The rules that let the body shrink.
    shrink: String,
    blocked_remote: bool,
}

/// Removes everything active, and remote content unless `allow_remote`.
fn sanitise(html: &str, allow_remote: bool, theme: Option<HtmlTheme>) -> Clean {
    let blocked = Arc::new(AtomicBool::new(false));
    let seen = blocked.clone();
    let widths = Arc::new(Mutex::new(Widths::default()));
    let found = widths.clone();
    let fixed = move |element: &str, property: &str, styled: bool, width: f64| {
        let mut found = found.lock().unwrap_or_else(PoisonError::into_inner);
        found.add(element, property, styled, width)
    };
    let filter = attribute_rule(move |element, attribute, value| {
        let lower = value.trim().to_ascii_lowercase();
        match attribute {
            "style" => {
                let kept = css::declarations(value, theme.as_ref(), |property, width| {
                    fixed(element, property, true, width)
                });
                return (!kept.is_empty()).then_some(Cow::Owned(kept));
            }
            "face" if theme.is_some() && is_plain(value) => {
                return Some(Cow::Borrowed(crate::FONT));
            }
            "width" => {
                if let Some(width) = pixels(&lower)
                    && fixed(element, "width", false, width)
                {
                    // Written the way the rule for it names it.
                    return Some(Cow::Owned(width.to_string()));
                }
            }
            "bgcolor" | "color" => {
                let role = if attribute == "color" {
                    Role::Text
                } else {
                    Role::Background
                };
                return Some(theme.map_or(Cow::Borrowed(value), |t| t.attribute(value, role)));
            }
            "src" => {
                let inline = lower.starts_with("data:image/") || lower.starts_with("cid:");
                let https = lower.starts_with("https:");
                if element != "img" || !(inline || (https && allow_remote)) {
                    seen.fetch_or(!inline, Ordering::Relaxed);
                    return None;
                }
            }
            "href" if lower.starts_with("data:") || lower.starts_with("cid:") => return None,
            _ => {}
        }
        Some(Cow::Borrowed(value))
    });

    let mut tag_attributes: HashMap<&str, HashSet<&str>> = HashMap::new();
    let table = [
        "width",
        "height",
        "cellpadding",
        "cellspacing",
        "border",
        "bgcolor",
        "align",
        "valign",
        "colspan",
        "rowspan",
    ];
    for tag in ["table", "tbody", "thead", "tr", "td", "th"] {
        tag_attributes.insert(tag, table.into_iter().collect());
    }
    tag_attributes.insert("img", ["src", "alt", "width", "height"].into());
    tag_attributes.insert("a", ["href"].into());
    tag_attributes.insert("font", ["color", "size", "face"].into());

    let mut builder = Builder::default();
    builder
        .add_tags(["font", "center"])
        // Its text is not part of the mail.
        .add_clean_content_tags(["title"])
        .add_generic_attributes(["style", "align", "class", "id", "dir"])
        .tag_attributes(tag_attributes)
        .url_schemes(["http", "https", "mailto", "data", "cid"].into())
        // Relative and protocol-relative URLs have no meaning in mail.
        .url_relative(UrlRelative::Deny)
        .attribute_filter(filter);
    // `url_relative(Deny)` drops relative sources before the filter sees them.
    if !allow_remote && (html.contains("src=\"//") || html.contains("src='//")) {
        blocked.store(true, Ordering::Relaxed);
    }
    let body = builder.clean(html).to_string();
    let shrink = widths
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .rules();
    Clean {
        body,
        shrink,
        blocked_remote: blocked.load(Ordering::Relaxed),
    }
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The app's font for the page, which can load nothing. The browser makes the weights in
/// between and the italics.
static OWN_FONT: LazyLock<String> = LazyLock::new(|| {
    let faces: [(u32, &[u8]); 2] = [
        (400, include_bytes!("../assets/fonts/Outfit-Regular.ttf")),
        (700, include_bytes!("../assets/fonts/Outfit-Bold.ttf")),
    ];
    faces
        .iter()
        .map(|(weight, data)| {
            format!(
                "@font-face{{font-family:{};font-weight:{weight};src:url(data:font/ttf;base64,{})}}",
                crate::FONT,
                STANDARD.encode(data)
            )
        })
        .collect()
});

/// WebView2 takes no page over 2 MB, so a mail near that goes without the app's font.
const FONT_LIMIT: usize = 1_500_000;

/// The page's own look: the theme's colours, or without one a white sheet.
fn look(theme: Option<HtmlTheme>) -> String {
    let Some(t) = theme else {
        return "html{background:#fff;color:#1b1b1f;color-scheme:light;font:15px/1.5 sans-serif}\
                body{margin:14px}"
            .into();
    };
    format!(
        "html{{background:#{:06x};color:#{:06x};color-scheme:{};font:15px/1.5 {},sans-serif}}\
         body{{margin:0}}a{{color:#{:06x}}}\
         hr{{border:0;border-top:1px solid #{:06x}80}}\
         blockquote{{margin-left:0;padding-left:12px;border-left:2px solid #{4:06x}80}}",
        t.background & 0xff_ffff,
        t.text & 0xff_ffff,
        if t.dark { "dark" } else { "light" },
        crate::FONT,
        t.link & 0xff_ffff,
        t.muted & 0xff_ffff,
    )
}

fn document(
    title: &str,
    style: &str,
    body: &str,
    allow_remote: bool,
    theme: Option<HtmlTheme>,
) -> String {
    let font = if theme.is_some() && style.len() + body.len() < FONT_LIMIT {
        OWN_FONT.as_str()
    } else {
        ""
    };
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{}\">\
         <meta name=\"referrer\" content=\"no-referrer\">\
         <title>{}</title>\
         <style>{font}{}\
         :where(img:not([width]):not([height])){{max-width:calc(100vw - 40px)}}</style>\
         <style>{style}</style>\
         </head><body>{body}</body></html>",
        csp(allow_remote),
        escape(title),
        look(theme),
    )
}

/// The page for a mail: in the app's colours with a `theme`, as it was written without.
pub fn prepare(html: &str, title: &str, allow_remote: bool, theme: Option<HtmlTheme>) -> Prepared {
    let clean = sanitise(html, allow_remote, theme);
    // The rules for the attributes first: the mail's own count for more.
    let style = clean.shrink + &style_blocks(html, theme.as_ref());
    Prepared {
        document: document(title, &style, &clean.body, allow_remote, theme),
        blocked_remote: clean.blocked_remote,
    }
}

/// The raw mail behind the CSP only. Used by the smoke test to check that second
/// layer on its own; the app never shows this.
pub fn unsanitised_for_test(html: &str, title: &str) -> String {
    document(title, "", html, false, None)
}

/// Readable plain text, for search, previews and the no-web-view fallback.
pub fn to_text(html: &str) -> String {
    let mut marked = html.to_string();
    for tag in [
        "</p>", "</div>", "</tr>", "</h1>", "</h2>", "</h3>", "</li>", "</table>", "<br>", "<br/>",
        "<br />",
    ] {
        marked = marked.replace(tag, &format!("\n{tag}"));
    }
    marked = marked.replace("</td>", " </td>");
    let text = Builder::empty()
        .clean_content_tags(["script", "style", "title", "iframe", "noscript"].into())
        .clean(&marked)
        .to_string();
    let text = text
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&");
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() || lines.last().is_some_and(|l| !l.is_empty()) {
            lines.push(line);
        }
    }
    lines.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: HtmlTheme = HtmlTheme {
        dark: true,
        background: 0x12172a,
        text: 0xe9ebf5,
        muted: 0x9aa2be,
        link: 0x8fa2ff,
    };

    fn clean(html: &str) -> String {
        sanitise(html, false, None).body
    }

    /// The page without the app's font, to read in a failed test.
    fn page(html: &str, theme: Option<HtmlTheme>) -> String {
        prepare(html, "t", false, theme)
            .document
            .replace(OWN_FONT.as_str(), "")
    }

    #[test]
    fn a_themed_mail_keeps_no_white_sheet() {
        let html = "<style>.box{background:#fff;color:#222}</style>\
                    <table bgcolor=\"#ffffff\"><tr><td style=\"background:#fff;color:#222\">\
                    <font color=\"black\" face=\"Arial\">x</font></td></tr></table>\
                    <div class=\"box\">y</div>";
        let out = page(html, Some(DARK));
        for bad in ["#fff", "#222", "black", "Arial"] {
            assert!(!out.contains(bad), "{bad} in {out}");
        }
        for good in [
            "html{background:#12172a;color:#e9ebf5;color-scheme:dark;",
            "a{color:#8fa2ff}",
            "bgcolor=\"#12172a\"",
            "face=\"Outfit\"",
            ".box{background:#12172a;color:#e9ebf5}",
        ] {
            assert!(out.contains(good), "{good} not in {out}");
        }
        let original = page(html, None);
        assert!(original.contains("html{background:#fff;color:#1b1b1f;color-scheme:light;"));
        assert!(original.contains(".box{background:#fff;color:#222}"));
        assert!(!original.contains("Outfit"));
    }

    #[test]
    fn a_light_page_only_takes_the_cards_white() {
        let light = HtmlTheme {
            dark: false,
            background: 0xfdfdff,
            text: 0x151a2e,
            muted: 0x555b72,
            link: 0x3f51b5,
        };
        let html =
            "<p style=\"background:#fff;color:#777\">x</p><p style=\"background:#eef\">y</p>";
        let out = page(html, Some(light));
        assert!(out.contains("background:#fdfdff;color:#777"), "{out}");
        assert!(out.contains("background:#eef"), "{out}");
    }

    #[test]
    fn the_apps_font_comes_with_the_page_unless_that_is_huge() {
        let small = prepare("<p>x</p>", "t", false, Some(DARK)).document;
        assert!(small.contains("src:url(data:font/ttf;base64,"));
        assert!(
            !prepare("<p>x</p>", "t", false, None)
                .document
                .contains("@font-face")
        );
        let huge = format!("<p>{}</p>", "x".repeat(FONT_LIMIT));
        assert!(
            !prepare(&huge, "t", false, Some(DARK))
                .document
                .contains("@font-face")
        );
    }

    #[test]
    fn the_pages_title_is_not_shown() {
        let out = clean("<html><head><title>Not the mail</title></head><body>x</body></html>");
        assert_eq!(out, "x");
    }

    #[test]
    fn a_mail_built_for_a_fixed_width_can_shrink() {
        let html = "<table width=\" 640 \" style=\"width: 640px !important;color:red\"><tr>\
             <td width=\"400\" style=\"min-width:320px;width: 400px\">a</td><td width=\"20\">b</td>\
             <td width=\"50%\">c</td></tr></table><img width=\"600\" src=\"data:image/png;base64,AA\">";
        let out = sanitise(html, false, None);
        // As it was built, for a reader that is wide enough.
        for good in [
            "<table width=\"640\" style=\"width:640px;color:red\">",
            "<td width=\"400\" style=\"min-width:320px;width:400px\">",
            "<td width=\"20\">",
            "<td width=\"50%\">",
            "<img width=\"600\"",
        ] {
            assert!(out.body.contains(good), "{good} not in {}", out.body);
        }
        // The two cells of 400 want 800.
        for good in [
            "@media (max-width:860px){",
            ":where(table[width=\"640\"]){width:100%;max-width:640px}",
            ":where([width=\"400\"]):where(td,th){width:auto}",
            "[style^=\"width:640px\"],[style*=\";width:640px\"]){width:100%!important;",
            "[style*=\";min-width:320px\"]){min-width:0!important}",
            ":where(img[width=\"600\"]){height:auto}",
        ] {
            assert!(out.shrink.contains(good), "{good} not in {}", out.shrink);
        }
        assert_eq!(sanitise("<table width=200>", false, None).shrink, "");
        assert_eq!(sanitise("<table width=inf>", false, None).shrink, "");
    }

    #[test]
    fn strips_scripts_and_handlers() {
        let out = clean(
            "<p onclick=\"a()\">hi</p><script>alert(1)</script><img src=\"data:image/png;base64,AA\" onerror=\"x()\">",
        );
        assert!(out.contains("<p>hi</p>"));
        for bad in ["script", "alert", "onclick", "onerror"] {
            assert!(!out.contains(bad), "{bad} in {out}");
        }
    }

    #[test]
    fn strips_frames_forms_and_refresh() {
        let out = clean(
            "<iframe src=\"https://e.test/f\"></iframe><form action=\"https://e.test\"><input name=p><button>Go</button></form>\
             <meta http-equiv=\"refresh\" content=\"0;url=https://e.test\"><object data=x></object><base href=\"https://e.test\"><link rel=preload href=\"https://e.test/a\">",
        );
        for bad in [
            "<iframe", "<form", "<input", "<button", "<meta", "<object", "<base", "<link", "e.test",
        ] {
            assert!(!out.contains(bad), "{bad} in {out}");
        }
    }

    #[test]
    fn strips_script_urls() {
        let out = clean(
            "<a href=\"javascript:alert(1)\">a</a><a href=\" JaVaScRiPt:alert(1)\">b</a><a href=\"data:text/html,x\">c</a><a href=\"https://example.com\">d</a>",
        );
        assert!(!out.to_lowercase().contains("javascript"));
        assert!(!out.contains("data:text"));
        assert!(out.contains("https://example.com"));
    }

    #[test]
    fn keeps_inline_styles_and_embedded_images() {
        let html = "<table width=\"600\" bgcolor=\"#fff\"><tr><td style=\"color:#333;padding:4px\"><img src=\"data:image/png;base64,AAAA\"></td></tr></table>";
        let Clean {
            body: out,
            blocked_remote: blocked,
            ..
        } = sanitise(html, false, None);
        assert!(!blocked);
        for good in ["width=\"600\"", "bgcolor", "padding:4px", "data:image/png"] {
            assert!(out.contains(good), "{good} missing from {out}");
        }
    }

    #[test]
    fn remote_images_are_blocked_until_allowed() {
        let html = "<img src=\"https://example.com/a.png\"><div style=\"background:url(https://example.com/b.png)\">x</div>";
        let Clean {
            body: out,
            blocked_remote: blocked,
            ..
        } = sanitise(html, false, None);
        assert!(blocked);
        assert!(!out.contains("example.com"), "{out}");
        let Clean {
            body: out,
            blocked_remote: blocked,
            ..
        } = sanitise(html, true, None);
        assert!(!blocked);
        assert!(out.contains("a.png"));
        // CSS never fetches, shown or not.
        assert!(!out.contains("b.png"));
        // Plain http stays blocked even after "Show".
        assert!(
            !sanitise("<img src=\"http://example.com/a.png\">", true, None)
                .body
                .contains("a.png")
        );
    }

    #[test]
    fn style_blocks_are_cleaned_and_kept() {
        let html = "<html><head><style>.a{color:red}@import url(https://example.com/x.css);</style></head>\
            <body><script>var s = \"<style>b{color:blue}</style>\"</script><p class=\"a\">x</p>\
            <style media=print>i{color:green}</style></body></html>";
        let out = prepare(html, "t", false, None).document;
        assert!(out.contains("<style>.a{color:red}</style>"), "{out}");
        assert!(out.contains("<p class=\"a\">x</p>"));
        for bad in ["example.com", "blue", "green", "<script"] {
            assert!(!out.contains(bad), "{bad} in {out}");
        }
    }

    #[test]
    fn csp_blocks_everything_by_default() {
        assert_eq!(
            csp(false),
            "default-src 'none'; img-src data: cid:; style-src 'unsafe-inline'; font-src data:"
        );
        assert!(
            prepare("<p>x</p>", "<t>", false, None)
                .document
                .contains(&csp(false))
        );
        assert!(csp(true).contains("img-src data: cid: https:"));
    }

    #[test]
    fn text_fallback_is_readable() {
        let text = to_text(
            "<style>p{}</style><h1>Title</h1><p>One &amp; two</p><script>bad()</script><table><tr><td>A</td><td>B</td></tr></table>",
        );
        assert_eq!(text, "Title\nOne & two\nA B");
    }
}
