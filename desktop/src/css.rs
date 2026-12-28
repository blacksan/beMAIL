//! The CSS a mail may keep. Both `<style>` blocks and `style` attributes are parsed and
//! written out again from an allow list, so nothing that fetches or covers the app's own
//! content survives: no `url()`, no `@import`, no `@font-face`, no fixed positions.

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

fn declaration(parser: &mut Parser<'_>) -> Parsed<String> {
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
    Ok(format!("{name}:{value}"))
}

fn declaration_list(parser: &mut Parser<'_>) -> String {
    let mut kept = Vec::new();
    while !parser.is_exhausted() {
        let one = parser.parse_until_before(Delimiter::Semicolon, declaration);
        if let Ok(one) = one {
            kept.push(one);
        }
        // The semicolon, if there is one.
        let _ = parser.next();
    }
    kept.join(";")
}

/// The declarations of a `style` attribute that may stay.
pub fn declarations(css: &str) -> String {
    declaration_list(&mut Parser::new(css))
}

fn rules(parser: &mut Parser<'_>, out: &mut String, depth: usize) {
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
                            rules(p, &mut inner, depth + 1);
                            Ok::<_, ParseError<()>>(())
                        });
                        if !inner.is_empty() {
                            out.push_str(&format!("@media {}{{{inner}}}", prelude.trim()));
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
                    .parse_nested_block(|p| Ok::<_, ParseError<()>>(declaration_list(p)))
                    .unwrap_or_default();
                if read.is_ok() && !body.is_empty() && !selector.trim().is_empty() {
                    out.push_str(&format!("{}{{{body}}}", selector.trim()));
                }
            }
        }
    }
}

/// A `<style>` block reduced to what may stay.
pub fn stylesheet(css: &str) -> String {
    let mut out = String::new();
    rules(&mut Parser::new(css), &mut out, 0);
    // The result goes inside a <style> element, which only `</` can close.
    if out.contains('<') {
        out.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_styles_stay() {
        assert_eq!(
            declarations(
                "color: #333; padding:4px 8px ;font-family: 'Segoe UI', sans-serif !important"
            ),
            "color:#333;padding:4px 8px;font-family:\"Segoe UI\", sans-serif !important"
        );
        let out = stylesheet(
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
            let out = stylesheet(css);
            assert!(
                !out.contains("e.test") && !out.to_lowercase().contains("url"),
                "{css} -> {out}"
            );
        }
    }

    #[test]
    fn no_fixed_positions_or_breaking_out() {
        assert_eq!(
            declarations("position:fixed;position:sticky;position:f\\69xed;top:0"),
            ""
        );
        assert_eq!(declarations("position: relative"), "position:relative");
        for css in [
            "a::after { content: '</style><script>alert(1)</script>' }",
            "a { font-family: '</style><img src=x>' }",
            "a[title='</style>'] { color: red }",
            "</style><script>x</script> { color: red }",
        ] {
            assert!(!stylesheet(css).contains('<'), "{css}");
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
            let _ = stylesheet(css);
            let _ = declarations(css);
        }
        let deep = "@media x{".repeat(2000);
        let _ = stylesheet(&deep);
    }
}
