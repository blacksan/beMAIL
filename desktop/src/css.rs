//! The CSS a mail may keep. Both `<style>` blocks and `style` attributes are parsed and
//! written out again from an allow list, so nothing that fetches or covers the app's own
//! content survives: no `url()`, no `@import`, no `@font-face`, no fixed positions.
//! On the way they take the app's colours and font, if there is a theme.

use bemail_engine::colour::HtmlTheme;
use bemail_engine::fit::{WIDE, WIDE_CELL, is_plain, pixels};
use cssparser::{Delimiter, ParseError, Parser, ToCss, Token};

/// Exact names, or a prefix ending in `-`.
const PROPERTIES: &[&str] = &[
    "align-content",
    "align-items",
    "align-self",
    "background",
    "background-color",
    "border",
    "border-",
    "box-shadow",
    "box-sizing",
    "caption-side",
    "clear",
    "color",
    "column-gap",
    "direction",
    "display",
    "empty-cells",
    "flex",
    "flex-",
    "float",
    "font",
    "font-",
    "gap",
    "height",
    "justify-content",
    "letter-spacing",
    "line-height",
    "list-style",
    "list-style-",
    "margin",
    "margin-",
    "max-height",
    "max-width",
    "min-height",
    "min-width",
    "opacity",
    "outline",
    "outline-",
    "overflow",
    "overflow-",
    "padding",
    "padding-",
    "position",
    "row-gap",
    "table-layout",
    "text-align",
    "text-decoration",
    "text-decoration-",
    "text-indent",
    "text-overflow",
    "text-shadow",
    "text-transform",
    "vertical-align",
    "visibility",
    "white-space",
    "width",
    "word-break",
    "word-spacing",
    "word-wrap",
    "z-index",
];

/// Functions that only compute a value.
const FUNCTIONS: &[&str] = &["rgb", "rgba", "hsl", "hsla", "calc", "min", "max", "clamp"];

/// How deeply blocks may nest before the rest is dropped.
const DEPTH: usize = 12;

fn allowed_property(name: &str) -> bool {
    PROPERTIES
        .iter()
        .any(|p| *p == name || (p.ends_with('-') && name.starts_with(p)))
}

type Parsed<T> = Result<T, ParseError<()>>;

/// Writes the tokens out again. Fails on anything not expected in a value or selector.
fn tokens(parser: &mut Parser<'_>, out: &mut String, selector: bool, depth: usize) -> Parsed<()> {
    if depth > DEPTH {
        return Err(ParseError::custom(()));
    }
    loop {
        let token = match parser.next_including_whitespace() {
            Ok(token) => token.clone(),
            Err(_) => return Ok(()),
        };
        let close = match &token {
            Token::WhiteSpace(_) => {
                out.push(' ');
                continue;
            }
            Token::Ident(_)
            | Token::Number { .. }
            | Token::Percentage { .. }
            | Token::Dimension { .. }
            | Token::Hash(_)
            | Token::IDHash(_)
            | Token::Comma
            | Token::Colon
            | Token::IncludeMatch
            | Token::DashMatch
            | Token::PrefixMatch
            | Token::SuffixMatch
            | Token::SubstringMatch => None,
            Token::Delim(c) if *c != '\\' && *c != '<' && *c != '@' => None,
            Token::QuotedString(s) if !s.contains(['<', '\n', '\r']) => None,
            Token::Function(name)
                if selector || FUNCTIONS.contains(&name.to_ascii_lowercase().as_str()) =>
            {
                Some(')')
            }
            Token::ParenthesisBlock => Some(')'),
            Token::SquareBracketBlock if selector => Some(']'),
            _ => return Err(ParseError::custom(())),
        };
        // `ToCss` escapes identifiers and strings again.
        let _ = token.to_css(out);
        if let Some(close) = close {
            parser.parse_nested_block(|inner| tokens(inner, out, selector, depth + 1))?;
            out.push(close);
        }
    }
}

const IMPORTANT: &str = "!important";

/// The flag at the end of a value, as it is to be written after another one.
fn flag(value: &str) -> &'static str {
    let end = value.trim_end().to_ascii_lowercase();
    match end.strip_suffix("important") {
        Some(rest) if rest.trim_end().ends_with('!') => IMPORTANT,
        _ => "",
    }
}

fn unflagged(value: &str) -> &str {
    if flag(value).is_empty() {
        value
    } else {
        value.rsplit_once('!').map_or(value, |(value, _)| value)
    }
}

/// `value` with the app's font in place of an ordinary one.
fn with_own_font(value: &str) -> Option<String> {
    is_plain(unflagged(value)).then(|| format!("{}, sans-serif{}", crate::FONT, flag(value)))
}

/// Where the family starts in the value of `font`: after the size.
fn family_in_font(value: &str) -> Option<usize> {
    const SIZES: &[&str] = &[
        "xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "smaller",
        "larger",
    ];
    let mut at = 0;
    for word in value.split_inclusive(' ') {
        at += word.len();
        let size = word.trim().split('/').next().unwrap_or_default();
        let measured = size.starts_with(|c: char| c.is_ascii_digit() || c == '.')
            && size.ends_with(|c: char| c.is_ascii_alphabetic() || c == '%');
        if measured || SIZES.contains(&size.to_ascii_lowercase().as_str()) {
            return Some(at);
        }
    }
    None
}

/// A value in the app's colours and font.
fn themed(name: &str, value: &str, theme: &HtmlTheme) -> String {
    match name {
        "font-family" => with_own_font(value),
        "font" => family_in_font(value).and_then(|at| {
            let (size, family) = value.split_at(at);
            Some(format!("{size}{}", with_own_font(family)?))
        }),
        _ => Some(theme.declared(name, value).into_owned()),
    }
    .unwrap_or_else(|| value.to_string())
}

type Declaration = (String, String);

fn declaration(parser: &mut Parser<'_>, theme: Option<&HtmlTheme>) -> Parsed<Declaration> {
    let name = parser.expect_ident()?.to_ascii_lowercase();
    parser.expect_colon()?;
    if !allowed_property(&name) {
        return Err(ParseError::custom(()));
    }
    let mut value = String::new();
    tokens(parser, &mut value, false, 0)?;
    let value = value.trim();
    let lower = value.to_ascii_lowercase();
    let pinned =
        name == "position" && !["static", "relative", "absolute"].contains(&lower.as_str());
    if value.is_empty() || pinned {
        return Err(ParseError::custom(()));
    }
    let value = theme.map_or_else(|| value.to_string(), |t| themed(&name, value, t));
    Ok((name, value))
}

fn declaration_list(parser: &mut Parser<'_>, theme: Option<&HtmlTheme>) -> Vec<Declaration> {
    let mut kept = Vec::new();
    while !parser.is_exhausted() {
        let one = parser.parse_until_before(Delimiter::Semicolon, |p| declaration(p, theme));
        if let Ok(one) = one {
            kept.push(one);
        }
        // The semicolon, if there is one.
        let _ = parser.next();
    }
    kept
}

/// A length in pixels; a number without its unit means nothing in CSS.
fn length(value: &str) -> Option<f64> {
    let value = unflagged(value).trim().to_ascii_lowercase();
    pixels(&value).filter(|_| value.ends_with("px"))
}

fn write(declarations: &[Declaration]) -> String {
    let one = |(name, value): &Declaration| format!("{name}:{value}");
    declarations.iter().map(one).collect::<Vec<_>>().join(";")
}

/// The declarations of a `style` attribute that may stay. Each width in pixels is handed
/// to `fixed` with its property; if that says it has to give way in a narrow reader, it is
/// written plainly, so that a selector can find it.
pub fn declarations(
    css: &str,
    theme: Option<&HtmlTheme>,
    mut fixed: impl FnMut(&str, f64) -> bool,
) -> String {
    let mut kept = declaration_list(&mut Parser::new(css), theme);
    for (name, value) in &mut kept {
        if matches!(name.as_str(), "width" | "min-width")
            && let Some(width) = length(value)
            && fixed(name, width)
        {
            // Without its flag, or the rule for a narrow reader could not win.
            *value = format!("{width}px");
        }
    }
    write(&kept)
}

/// Room for what lies around a mail's fixed width, such as the padding of its page.
pub const AROUND: f64 = 60.;

/// The rule that follows one with a fixed width: in a reader narrower than that, the width
/// becomes the most it may be. As strong as the rule itself.
fn shrink(selector: &str, declarations: &[Declaration]) -> Option<String> {
    let mut widest = 0f64;
    let mut out = Vec::new();
    for (name, value) in declarations {
        let Some(width) = length(value) else {
            continue;
        };
        let flag = flag(value);
        match name.as_str() {
            "width" if width > WIDE => {
                out.push(format!("width:100%{flag};box-sizing:border-box{flag}"));
                if !declarations.iter().any(|(name, _)| name == "max-width") {
                    out.push(format!("max-width:{width}px{flag}"));
                }
            }
            "min-width" if width > WIDE_CELL => out.push(format!("min-width:0{flag}")),
            _ => continue,
        }
        widest = widest.max(width);
    }
    (!out.is_empty()).then(|| {
        format!(
            "@media (max-width:{}px){{{selector}{{{}}}}}",
            widest + AROUND,
            out.join(";")
        )
    })
}

/// A media query that asks whether the system is dark, answered: mails are written for a
/// light page, and the theme makes that dark where it is wanted. `None` if it asks for
/// nothing but a dark one.
fn without_scheme(query: &str) -> Option<String> {
    let mut rest = query.to_ascii_lowercase();
    if !rest.contains("prefers-color-scheme") {
        return Some(query.to_string());
    }
    let mut out = String::new();
    let mut dark = false;
    while let Some(at) = rest.find("prefers-color-scheme") {
        let (Some(open), Some(close)) = (rest[..at].rfind('('), rest[at..].find(')')) else {
            return None;
        };
        let asks_dark = rest[at..at + close].contains("dark");
        dark |= asks_dark;
        out.push_str(&rest[..open]);
        // Never and always true.
        out.push_str(if asks_dark {
            "(max-width:0)"
        } else {
            "(min-width:0)"
        });
        rest.drain(..at + close + 1);
    }
    out.push_str(&rest);
    let simple = !out.contains(',') && !out.split(' ').any(|word| word == "not" || word == "or");
    (!(dark && simple)).then_some(out)
}

fn rules(parser: &mut Parser<'_>, theme: Option<&HtmlTheme>, out: &mut String, depth: usize) {
    if depth > DEPTH {
        return;
    }
    loop {
        parser.skip_whitespace();
        let start = parser.state();
        let token = match parser.next() {
            Ok(token) => token.clone(),
            Err(_) => return,
        };
        match token {
            Token::CDO | Token::CDC | Token::Semicolon => {}
            Token::AtKeyword(name) => {
                let media = name.eq_ignore_ascii_case("media");
                let mut prelude = String::new();
                let read = parser
                    .parse_until_before(Delimiter::CurlyBracketBlock | Delimiter::Semicolon, |p| {
                        tokens(p, &mut prelude, false, 0)
                    });
                // The block or semicolon that ends the rule.
                match parser.next() {
                    Ok(Token::CurlyBracketBlock) if media && read.is_ok() => {
                        let mut inner = String::new();
                        let _ = parser.parse_nested_block(|p| {
                            rules(p, theme, &mut inner, depth + 1);
                            Ok::<_, ParseError<()>>(())
                        });
                        if let Some(query) = without_scheme(prelude.trim())
                            && !inner.is_empty()
                        {
                            out.push_str(&format!("@media {query}{{{inner}}}"));
                        }
                    }
                    Ok(_) => {}
                    Err(_) => return,
                }
            }
            _ => {
                parser.reset(&start);
                let mut selector = String::new();
                let read = parser.parse_until_before(Delimiter::CurlyBracketBlock, |p| {
                    tokens(p, &mut selector, true, 0)
                });
                if !matches!(parser.next(), Ok(Token::CurlyBracketBlock)) {
                    return;
                }
                let body = parser
                    .parse_nested_block(|p| Ok::<_, ParseError<()>>(declaration_list(p, theme)))
                    .unwrap_or_default();
                let selector = selector.trim();
                if read.is_ok() && !body.is_empty() && !selector.is_empty() {
                    out.push_str(&format!("{selector}{{{}}}", write(&body)));
                    out.extend(shrink(selector, &body));
                }
            }
        }
    }
}

/// A `<style>` block reduced to what may stay.
pub fn stylesheet(css: &str, theme: Option<&HtmlTheme>) -> String {
    let mut out = String::new();
    rules(&mut Parser::new(css), theme, &mut out, 0);
    // The result goes inside a <style> element, which only `</` can close.
    if out.contains('<') {
        out.clear();
    }
    out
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

    fn sheet(css: &str) -> String {
        stylesheet(css, None)
    }

    fn inline(css: &str) -> String {
        declarations(css, None, |_, _| true)
    }

    #[test]
    fn style_blocks_take_the_theme_and_keep_their_strength() {
        let css = "body, .page { background: #FFFFFF; color: #222 !important }
            #x .card > td { background-color: white !important; border: 1px solid #ddd; width: 50% }
            .button { background: #1a73e8; color: #fff }
            @media (max-width: 480px) { .page { color: black; padding: 4px !important } }";
        let out = stylesheet(css, Some(&DARK));
        for good in [
            "body, .page{background:#12172a;color:#e9ebf5 !important}",
            "#x .card > td{background-color:#12172a !important;border:1px solid #",
            ".button{background:#1a73e8;color:#fff}",
            "@media (max-width: 480px){.page{color:#e9ebf5;padding:4px !important}}",
        ] {
            assert!(out.contains(good), "{good} not in {out}");
        }
        assert!(!out.contains("#ddd"), "{out}");
        assert!(sheet(css).contains("body, .page{background:#FFFFFF;color:#222 !important}"));
    }

    #[test]
    fn ordinary_fonts_become_the_apps() {
        for (css, wanted) in [
            (
                "font-family: Arial, Helvetica !important",
                "font-family:Outfit, sans-serif!important",
            ),
            ("font-family: Georgia, serif", "font-family:Georgia, serif"),
            ("font-family: inherit", "font-family:inherit"),
            (
                "font: bold 13px/1.4 'Segoe UI', sans-serif",
                "font:bold 13px/1.4 Outfit, sans-serif",
            ),
            (
                "font: 700 small Verdana",
                "font:700 small Outfit, sans-serif",
            ),
            (
                "font: 12px 'Courier New', monospace",
                "font:12px \"Courier New\", monospace",
            ),
            ("font: inherit", "font:inherit"),
        ] {
            assert_eq!(declarations(css, Some(&DARK), |_, _| true), wanted);
        }
        assert_eq!(inline("font-family: Arial"), "font-family:Arial");
    }

    #[test]
    fn a_senders_dark_rules_do_not_get_in_the_way() {
        for css in [
            "@media (prefers-color-scheme: dark) { a { color: red } }",
            "@media screen and (Prefers-Color-Scheme:DARK) { a { color: red } }",
            "@media screen { @media (prefers-color-scheme: dark) { a { color: red } } }",
        ] {
            assert_eq!(sheet(css), "", "{css}");
        }
        for (css, query) in [
            ("@media (prefers-color-scheme: light)", "(min-width:0)"),
            (
                "@media not (prefers-color-scheme: dark)",
                "not (max-width:0)",
            ),
            (
                "@media print, (prefers-color-scheme: dark)",
                "print, (max-width:0)",
            ),
        ] {
            assert_eq!(
                sheet(&format!("{css} {{ a {{ color: red }} }}")),
                format!("@media {query}{{a{{color:red}}}}")
            );
        }
    }

    #[test]
    fn fixed_widths_give_way_in_a_narrow_reader_only() {
        assert_eq!(
            sheet(".a { width: 640px !important; color: red }"),
            ".a{width:640px !important;color:red}\
             @media (max-width:700px){.a{width:100%!important;box-sizing:border-box!important;\
             max-width:640px!important}}"
        );
        assert_eq!(sheet(".a { width: 200px }"), ".a{width:200px}");
        assert_eq!(sheet(".a { max-width: 640px }"), ".a{max-width:640px}");
        let mut found = Vec::new();
        let css = "WIDTH: 600PX !important; min-width:20px !important; width: 700";
        let out = declarations(css, None, |name, w| {
            found.push((name.to_string(), w));
            w > 100.
        });
        assert_eq!(out, "width:600px;min-width:20px !important;width:700");
        assert_eq!(
            found,
            [("width".to_string(), 600.), ("min-width".to_string(), 20.)]
        );
    }

    #[test]
    fn ordinary_styles_stay() {
        assert_eq!(
            inline("color: #333; padding:4px 8px ;font-family: 'Segoe UI', sans-serif !important"),
            "color:#333;padding:4px 8px;font-family:\"Segoe UI\", sans-serif !important"
        );
        let out = sheet(
            "<!-- .a > td.b:hover, #x { color: rgb(1, 2, 3); width: calc(100% - 4px) } \
             @media (max-width: 600px) { table { width: 100% !important } } -->",
        );
        assert!(
            out.contains(".a > td.b:hover, #x{color:rgb(1, 2, 3);width:calc(100% - 4px)}"),
            "{out}"
        );
        assert!(
            out.contains("@media (max-width: 600px){table{width:100% !important}}"),
            "{out}"
        );
    }

    #[test]
    fn nothing_that_fetches_survives() {
        for css in [
            "@import url(https://e.test/a.css); @import 'https://e.test/b.css';",
            "@font-face { font-family: x; src: url(https://e.test/f) }",
            "a { background: url(https://e.test/a) }",
            "a { background: url('https://e.test/a') }",
            "a { background: u\\72l(https://e.test/a) }",
            "a { background-image: image-set('https://e.test/a' 1x) }",
            "a { background: var(--x) } a { --x: url(https://e.test) }",
            "a { behavior: url(x.htc); -moz-binding: url(x); cursor: url(x), auto }",
            "li { list-style-image: URL( https://e.test/a ) }",
            "@media screen { a { background: url(https://e.test/a) } }",
        ] {
            let out = sheet(css);
            assert!(
                !out.contains("e.test") && !out.to_lowercase().contains("url"),
                "{css} -> {out}"
            );
        }
    }

    #[test]
    fn no_fixed_positions_or_breaking_out() {
        assert_eq!(
            inline("position:fixed;position:sticky;position:f\\69xed;top:0"),
            ""
        );
        assert_eq!(inline("position: relative"), "position:relative");
        for css in [
            "a::after { content: '</style><script>alert(1)</script>' }",
            "a { font-family: '</style><img src=x>' }",
            "a[title='</style>'] { color: red }",
            "</style><script>x</script> { color: red }",
        ] {
            assert!(!sheet(css).contains('<'), "{css}");
        }
    }

    #[test]
    fn broken_css_does_not_hang_or_panic() {
        for css in [
            "{",
            "a {",
            "@media {",
            "a { color: ",
            "((((((((((((((((((((",
            "\\",
            "a}b{c:d",
        ] {
            let _ = sheet(css);
            let _ = inline(css);
        }
        let deep = "@media x{".repeat(2000);
        let _ = sheet(&deep);
    }
}
