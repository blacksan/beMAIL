//! HTML mail: sanitising and the content security policy.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ammonia::{Builder, UrlRelative};

use crate::RenderedHtml;
use crate::colour::{HtmlTheme, Role, split};

fn csp(allow_remote: bool) -> String {
    let images = if allow_remote {
        "data: cid: https:"
    } else {
        "data: cid:"
    };
    format!("default-src 'none'; img-src {images}; style-src 'unsafe-inline'; font-src data:")
}

/// True for CSS that can fetch something (or hides what it is with escapes).
fn css_can_fetch(style: &str) -> bool {
    let style = style.to_ascii_lowercase();
    let without_data = style.replace("url(data:", "").replace("url('data:", "");
    without_data.contains("url(") || style.contains("image-set") || style.contains('\\')
}

/// Ties the returned value's lifetime to the input, which closures cannot say.
fn attribute_rule<F>(rule: F) -> F
where
    F: for<'u> Fn(&str, &str, &'u str) -> Option<Cow<'u, str>> + Send + Sync + 'static,
{
    rule
}

/// Wider than this, a fixed width was meant for a desktop.
const WIDE: f64 = 300.0;
/// A cell's own width holds its table open, so several of these are too wide together.
const WIDE_CELL: f64 = 150.0;

fn pixels(width: &str) -> Option<f64> {
    let text = width.trim().trim_end_matches("!important").trim_end();
    text.strip_suffix("px").unwrap_or(text).trim().parse().ok()
}

fn is_cell(element: &str) -> bool {
    matches!(element, "td" | "th")
}

/// A `width` attribute that lets the mail shrink to the screen; `None` drops it.
fn fluid_width<'a>(element: &str, value: &'a str) -> Option<&'a str> {
    match pixels(value) {
        Some(w) if is_cell(element) && w > WIDE_CELL => None,
        Some(w) if w > WIDE => Some("100%"),
        _ => Some(value),
    }
}

/// Whether a font is an ordinary one without serifs, which the app's own can stand in for.
fn is_plain(family: &str) -> bool {
    let family = family.to_ascii_lowercase().replace("sans-serif", "");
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
        "symbol",
        "wingdings",
        "webdings",
        "cursive",
        "fantasy",
        "inherit",
        "emoji",
    ]
    .iter()
    .any(|f| family.contains(f))
}

/// The same for a `style`: what was fixed becomes the most it may be. With `own_font`,
/// ordinary fonts give way to the app's.
fn fluid_style(element: &str, style: &str, own_font: bool) -> String {
    let mut out = Vec::new();
    for declaration in split(style, ';') {
        let (name, value) = declaration.split_once(':').unwrap_or((declaration, ""));
        let width = pixels(&value.to_ascii_lowercase());
        match (name.trim().to_ascii_lowercase().as_str(), width) {
            ("width", Some(w)) if is_cell(element) && w > WIDE_CELL => {}
            ("width", Some(w)) if element != "img" && w > WIDE => {
                out.push(format!("width:100%;max-width:{w}px;box-sizing:border-box"))
            }
            ("min-width", Some(w)) if w > WIDE_CELL => {}
            ("font-family", _) if own_font && is_plain(value) => {}
            _ => out.push(declaration.to_owned()),
        }
    }
    out.join(";")
}

/// Removes everything active, and remote content unless `allow_remote`.
fn sanitise(html: &str, allow_remote: bool, theme: Option<HtmlTheme>) -> (String, bool) {
    let blocked = Arc::new(AtomicBool::new(false));
    let seen = blocked.clone();
    let filter = attribute_rule(move |element, attribute, value| {
        let lower = value.trim().to_ascii_lowercase();
        match attribute {
            "style" if !allow_remote && css_can_fetch(value) => {
                seen.store(true, Ordering::Relaxed);
                return None;
            }
            "style" => {
                let value = fluid_style(element, value, theme.is_some());
                return Some(match theme {
                    Some(t) => Cow::Owned(t.style(&value).into_owned()),
                    None => Cow::Owned(value),
                });
            }
            "face" if theme.is_some() && is_plain(value) => return None,
            "width" if element != "img" => return fluid_width(element, value).map(Cow::Borrowed),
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
        .add_generic_attributes(["style", "align"])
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

/// The page's own look: a white sheet, or the theme's colours without a sheet of its own.
fn look(theme: Option<HtmlTheme>) -> String {
    let Some(t) = theme else {
        return "html{background:#fff;color:#1b1b1f}body{margin:12px}".into();
    };
    format!(
        "html{{background:#{:06x};color:#{:06x};font-family:Outfit,sans-serif}}body{{margin:0}}a{{color:#{:06x}}}\
         hr{{border:0;border-top:1px solid #{:06x}80}}\
         blockquote{{margin-left:0;padding-left:12px;border-left:2px solid #{3:06x}80}}",
        t.background & 0xff_ffff,
        t.text & 0xff_ffff,
        t.link & 0xff_ffff,
        t.muted & 0xff_ffff,
    )
}

fn document(body: &str, allow_remote: bool, theme: Option<HtmlTheme>) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{}\">\
         <meta name=\"referrer\" content=\"no-referrer\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <style>html{{font:16px/1.5 sans-serif;overflow-wrap:break-word}}{}\
         img{{max-width:100%;height:auto}}pre{{white-space:pre-wrap}}</style>\
         </head><body>{body}</body></html>",
        csp(allow_remote),
        look(theme),
    )
}

pub fn render(html: &str, allow_remote: bool, theme: Option<HtmlTheme>) -> RenderedHtml {
    let (body, blocked_remote) = sanitise(html, allow_remote, theme);
    RenderedHtml {
        document: document(&body, allow_remote, theme),
        blocked_remote,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(html: &str) -> String {
        sanitise(html, false, None).0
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
        let (out, blocked) = sanitise(html, false, None);
        assert!(!blocked);
        for good in ["width=\"100%\"", "bgcolor", "padding:4px", "data:image/png"] {
            assert!(out.contains(good), "{good} missing from {out}");
        }
    }

    #[test]
    fn remote_images_are_blocked_until_allowed() {
        let html = "<img src=\"https://example.com/a.png\"><div style=\"background:url(https://example.com/b.png)\">x</div>";
        let (out, blocked) = sanitise(html, false, None);
        assert!(blocked);
        assert!(!out.contains("example.com"), "{out}");
        let (out, blocked) = sanitise(html, true, None);
        assert!(!blocked);
        assert!(out.contains("a.png") && out.contains("b.png"));
        // Plain http stays blocked even after "Show".
        assert!(
            !sanitise("<img src=\"http://example.com/a.png\">", true, None)
                .0
                .contains("a.png")
        );
    }

    #[test]
    fn csp_blocks_everything_by_default() {
        assert_eq!(
            csp(false),
            "default-src 'none'; img-src data: cid:; style-src 'unsafe-inline'; font-src data:"
        );
        assert!(
            render("<p>x</p>", false, None)
                .document
                .contains(&csp(false))
        );
        assert!(csp(true).contains("img-src data: cid: https:"));
    }

    #[test]
    fn a_mail_made_for_a_desktop_can_shrink() {
        let out = clean(
            "<html><head><title>Not the mail</title></head><body>\
             <table width=\"640\" style=\"width:640px !important;color:red\"><tr>\
             <td width=\"400\" style=\"min-width:320px;width: 400px\">a</td><td width=\"20\">b</td>\
             <td width=\"50%\">c</td></tr></table><img width=\"600\" src=\"data:image/png;base64,AA\">",
        );
        for bad in ["Not the mail", "\"400\"", "400px", "min-width", "\"640\""] {
            assert!(!out.contains(bad), "{bad} in {out}");
        }
        for good in [
            "<table width=\"100%\" style=\"width:100%;max-width:640px;box-sizing:border-box;color:red\">",
            "<td width=\"20\">",
            "<td width=\"50%\">",
            "<img width=\"600\"",
        ] {
            assert!(out.contains(good), "{good} not in {out}");
        }
    }

    #[test]
    fn ordinary_fonts_give_way_to_the_apps() {
        for font in ["Arial, sans-serif", "'Calibri'", "Helvetica Neue,Verdana"] {
            assert!(is_plain(font), "{font}");
        }
        for font in ["Georgia, serif", "'Courier New', monospace", "Wingdings"] {
            assert!(!is_plain(font), "{font}");
        }
        let style = "font-family:Arial;color:red";
        assert_eq!(fluid_style("p", style, true), "color:red");
        assert_eq!(fluid_style("p", style, false), style);
    }

    #[test]
    fn a_themed_mail_keeps_no_white_sheet() {
        let theme = HtmlTheme {
            dark: true,
            background: 0x12172a,
            text: 0xe6e8f4,
            muted: 0xa5abc4,
            link: 0x8fa2ff,
        };
        let html = "<table bgcolor=\"#ffffff\"><tr><td style=\"background:#fff;color:#222\">\
                    <font color=\"black\">x</font></td></tr></table>\
                    <div style=\"color:#111;background:url(https://e.test/a.png)\">y</div>";
        let page = render(html, false, Some(theme));
        assert!(page.blocked_remote);
        for bad in ["#fff", "#222", "black", "e.test"] {
            assert!(!page.document.contains(bad), "{bad} in {}", page.document);
        }
        for good in [
            "html{background:#12172a;color:#e6e8f4;",
            "bgcolor=\"#12172a\"",
        ] {
            assert!(
                page.document.contains(good),
                "{good} not in {}",
                page.document
            );
        }
    }
}
