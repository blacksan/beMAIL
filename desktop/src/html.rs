//! HTML mail: sanitising, the content security policy, and the plain-text fallback.

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ammonia::{Builder, UrlRelative};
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
    format!("default-src 'none'; img-src {images}; style-src 'unsafe-inline'")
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
                let print = tag
                    .attrs
                    .iter()
                    .any(|a| &*a.name.local == "media" && a.value.eq_ignore_ascii_case("print"));
                self.inside.set(start && &*tag.name == "style" && !print);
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
pub fn style_blocks(html: &str) -> String {
    let tokenizer = Tokenizer::new(Styles::default(), TokenizerOpts::default());
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from_slice(html));
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    let text = tokenizer.sink.text.borrow();
    css::stylesheet(&text)
}

/// Ties the returned value's lifetime to the input, which closures cannot say.
fn attribute_rule<F>(rule: F) -> F
where
    F: for<'u> Fn(&str, &str, &'u str) -> Option<Cow<'u, str>> + Send + Sync + 'static,
{
    rule
}

/// Removes everything active, and remote content unless `allow_remote`.
pub fn sanitise(html: &str, allow_remote: bool) -> (String, bool) {
    let blocked = Arc::new(AtomicBool::new(false));
    let seen = blocked.clone();
    let filter = attribute_rule(move |element, attribute, value| {
        let lower = value.trim().to_ascii_lowercase();
        match attribute {
            "style" => {
                let kept = css::declarations(value);
                return (!kept.is_empty()).then_some(Cow::Owned(kept));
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
    let clean = builder.clean(html).to_string();
    (clean, blocked.load(Ordering::Relaxed))
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn document(title: &str, style: &str, body: &str, allow_remote: bool) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{}\">\
         <meta name=\"referrer\" content=\"no-referrer\">\
         <title>{}</title>\
         <style>html{{background:#fff;color:#1b1b1f;font:15px/1.5 sans-serif}}body{{margin:14px}}</style>\
         <style>{style}</style>\
         </head><body>{body}</body></html>",
        csp(allow_remote),
        escape(title),
    )
}

pub fn prepare(html: &str, title: &str, allow_remote: bool) -> Prepared {
    let (body, blocked_remote) = sanitise(html, allow_remote);
    Prepared {
        document: document(title, &style_blocks(html), &body, allow_remote),
        blocked_remote,
    }
}

/// The raw mail behind the CSP only. Used by the smoke test to check that second
/// layer on its own; the app never shows this.
pub fn unsanitised_for_test(html: &str, title: &str) -> String {
    document(title, "", html, false)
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

    fn clean(html: &str) -> String {
        sanitise(html, false).0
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
        let (out, blocked) = sanitise(html, false);
        assert!(!blocked);
        for good in ["width=\"600\"", "bgcolor", "padding:4px", "data:image/png"] {
            assert!(out.contains(good), "{good} missing from {out}");
        }
    }

    #[test]
    fn remote_images_are_blocked_until_allowed() {
        let html = "<img src=\"https://example.com/a.png\"><div style=\"background:url(https://example.com/b.png)\">x</div>";
        let (out, blocked) = sanitise(html, false);
        assert!(blocked);
        assert!(!out.contains("example.com"), "{out}");
        let (out, blocked) = sanitise(html, true);
        assert!(!blocked);
        assert!(out.contains("a.png"));
        // CSS never fetches, shown or not.
        assert!(!out.contains("b.png"));
        // Plain http stays blocked even after "Show".
        assert!(
            !sanitise("<img src=\"http://example.com/a.png\">", true)
                .0
                .contains("a.png")
        );
    }

    #[test]
    fn style_blocks_are_cleaned_and_kept() {
        let html = "<html><head><style>.a{color:red}@import url(https://example.com/x.css);</style></head>\
            <body><script>var s = \"<style>b{color:blue}</style>\"</script><p class=\"a\">x</p>\
            <style media=print>i{color:green}</style></body></html>";
        let out = prepare(html, "t", false).document;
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
            "default-src 'none'; img-src data: cid:; style-src 'unsafe-inline'"
        );
        assert!(
            prepare("<p>x</p>", "<t>", false)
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
