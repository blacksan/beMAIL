//! Gives a mail the app's colours. Mails are written for a white page: on a dark one, text
//! that is dark turns light and backgrounds that are light turn dark, each keeping its hue,
//! while what is already fit (light text, dark or strong backgrounds) stays as it is.

use std::borrow::Cow;

/// The colours of the page a mail is shown on, as `0xRRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HtmlTheme {
    pub dark: bool,
    pub background: u32,
    pub text: u32,
    pub muted: u32,
    pub link: u32,
}

/// What a colour is used for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Text,
    Background,
    Border,
}

#[derive(Clone, Copy)]
struct Colour {
    rgb: [f64; 3],
    alpha: f64,
}

impl Colour {
    fn of(rgb: u32) -> Self {
        let part = |shift: u32| f64::from((rgb >> shift) & 0xff) / 255.0;
        Self {
            rgb: [part(16), part(8), part(0)],
            alpha: 1.0,
        }
    }

    fn css(self) -> String {
        let part = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let [r, g, b] = self.rgb.map(part);
        if self.alpha >= 0.999 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("rgba({r},{g},{b},{:.3})", self.alpha.max(0.0))
        }
    }

    /// OKLab: lightness, and the two axes of hue.
    fn lab(self) -> [f64; 3] {
        let [r, g, b] = self.rgb.map(linear);
        let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_994_5 * b).cbrt();
        let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
        let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
        [
            0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
            1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
            0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
        ]
    }

    /// The nearest colour a screen can show, giving up strength rather than hue.
    fn from_lab(lab: [f64; 3], alpha: f64) -> Self {
        let mut strength = 1.0;
        loop {
            let (l, a, b) = (lab[0], lab[1] * strength, lab[2] * strength);
            let x = (l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
            let y = (l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
            let z = (l - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
            let rgb = [
                4.076_741_662_1 * x - 3.307_711_591_3 * y + 0.230_969_929_2 * z,
                -1.268_438_004_6 * x + 2.609_757_401_1 * y - 0.341_319_396_5 * z,
                -0.004_196_086_3 * x - 0.703_418_614_7 * y + 1.707_614_701 * z,
            ];
            if strength <= 0.0 || rgb.iter().all(|v| (-0.001..=1.001).contains(v)) {
                return Self {
                    rgb: rgb.map(|v| {
                        let v = v.clamp(0.0, 1.0);
                        if v <= 0.003_130_8 {
                            v * 12.92
                        } else {
                            1.055 * v.powf(1.0 / 2.4) - 0.055
                        }
                    }),
                    alpha,
                };
            }
            strength -= 0.05;
        }
    }
}

/// As WCAG has it: 1 (the same) to 21 (black on white).
fn contrast(a: Colour, b: Colour) -> f64 {
    let light = |c: Colour| {
        let [r, g, b] = c.rgb.map(linear);
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

fn linear(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

impl HtmlTheme {
    /// `None`: leave it.
    fn fit(&self, colour: Colour, role: Role) -> Option<Colour> {
        if colour.alpha < 0.02 {
            return None;
        }
        let [l, a, b] = colour.lab();
        let grey = a.hypot(b) < 0.03;
        let page = Colour::of(self.background);
        if role == Role::Background && grey && l > 0.965 {
            // White, which was the page.
            return Some(Colour {
                alpha: colour.alpha,
                ..page
            });
        }
        if !self.dark {
            return None;
        }
        let ink = Colour::of(self.text).lab()[0];
        let floor = page.lab()[0];
        let light = match role {
            Role::Text if grey && l < 0.35 => {
                return Some(Colour {
                    alpha: colour.alpha,
                    ..Colour::of(self.text)
                });
            }
            Role::Text if l >= 0.75 => return None,
            Role::Text => ink + (0.75 - ink) * (l / 0.75),
            Role::Background if l > 0.6 => {
                // A tint ends just above the page, a strong colour as strong as text allows.
                let near = floor + 0.05;
                let strong = (a.hypot(b) / 0.15).max((0.965 - l) / 0.365);
                near + (0.46 - near).max(0.0) * strong.clamp(0.0, 1.0)
            }
            // Strong enough for the light text it will carry.
            Role::Background if l < 0.5 || contrast(colour, Colour::of(self.text)) > 3.5 => {
                return None;
            }
            Role::Background => 0.5,
            Role::Border if l > 0.55 => (floor + 0.14).max(1.15 - l * 0.8),
            Role::Border => l.max(floor + 0.2),
        };
        Some(Colour::from_lab([light, a, b], colour.alpha))
    }

    /// One value of a `bgcolor` or `color` attribute.
    pub fn attribute<'a>(&self, value: &'a str, role: Role) -> Cow<'a, str> {
        let text = value.trim();
        let colour = parse(text).or_else(|| {
            // Old mails leave the "#" out.
            (text.len() == 6).then(|| parse(&format!("#{text}")))?
        });
        match colour.and_then(|c| self.fit(c, role)) {
            Some(c) => Cow::Owned(c.css()),
            None => Cow::Borrowed(value),
        }
    }

    /// A `style` attribute with its colours fitted.
    pub fn style<'a>(&self, style: &'a str) -> Cow<'a, str> {
        let mut out = String::with_capacity(style.len() + 16);
        for (i, declaration) in split(style, ';').into_iter().enumerate() {
            if i > 0 {
                out.push(';');
            }
            match declaration.split_once(':') {
                Some((name, value)) => {
                    out.push_str(name);
                    out.push(':');
                    out.push_str(&self.declared(name, value));
                }
                None => out.push_str(declaration),
            }
        }
        Cow::Owned(out)
    }

    /// The value of one declaration, its colours fitted to what `property` paints.
    pub fn declared<'a>(&self, property: &str, value: &'a str) -> Cow<'a, str> {
        let Some(role) = role_of(&property.trim().to_ascii_lowercase()) else {
            return Cow::Borrowed(value);
        };
        let mut out = String::with_capacity(value.len());
        self.value(value, role, &mut out);
        Cow::Owned(out)
    }

    fn value(&self, value: &str, role: Role, out: &mut String) {
        let mut rest = value;
        while let Some(first) = rest.chars().next() {
            let word = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
            let mut length = first.len_utf8();
            if first == '"' || first == '\'' {
                length = rest[1..].find(first).map_or(rest.len(), |end| end + 2);
            } else if first == '#' || word(first) {
                length = 1 + rest[1..].find(|c| !word(c)).unwrap_or(rest.len() - 1);
                let name = rest[..length].to_ascii_lowercase();
                if rest[length..].starts_with('(')
                    && ["url", "rgb", "rgba", "hsl", "hsla"].contains(&name.as_str())
                {
                    length = rest.find(')').map_or(rest.len(), |end| end + 1);
                }
                if let Some(fitted) = parse(&rest[..length]).and_then(|c| self.fit(c, role)) {
                    out.push_str(&fitted.css());
                    rest = &rest[length..];
                    continue;
                }
            }
            out.push_str(&rest[..length]);
            rest = &rest[length..];
        }
    }
}

fn role_of(property: &str) -> Option<Role> {
    match property {
        "color" | "-webkit-text-fill-color" | "text-decoration" | "text-decoration-color" => {
            Some(Role::Text)
        }
        // A white shadow under dark text would blur the light text it turns into.
        "background" | "background-color" | "background-image" | "text-shadow" | "box-shadow" => {
            Some(Role::Background)
        }
        p if p.starts_with("border") || p.starts_with("outline") => Some(Role::Border),
        _ => None,
    }
}

/// Splits at `by`, but not inside quotes or brackets.
pub fn split(text: &str, by: char) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut depth, mut quote) = (0, 0u32, None);
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            (None, _) if c == by && depth == 0 => {
                out.push(&text[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&text[start..]);
    out
}

fn parse(text: &str) -> Option<Colour> {
    let text = text.trim().to_ascii_lowercase();
    if let Some(hex) = text.strip_prefix('#') {
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let long: String = match hex.len() {
            3 | 4 => hex.chars().flat_map(|c| [c, c]).collect(),
            6 | 8 => hex.to_owned(),
            _ => return None,
        };
        let mut colour = Colour::of(u32::from_str_radix(&long[..6], 16).ok()?);
        if long.len() == 8 {
            colour.alpha = f64::from(u8::from_str_radix(&long[6..], 16).ok()?) / 255.0;
        }
        return Some(colour);
    }
    if let Some((name, arguments)) = text.split_once('(') {
        let parts: Vec<&str> = arguments
            .strip_suffix(')')?
            .split([',', ' ', '/'])
            .filter(|p| !p.is_empty())
            .collect();
        if !(3..=4).contains(&parts.len()) {
            return None;
        }
        let number = |text: &str, whole: f64| -> Option<f64> {
            match text.strip_suffix('%') {
                Some(p) => Some(p.parse::<f64>().ok()? / 100.0),
                None => Some(text.trim_end_matches("deg").parse::<f64>().ok()? / whole),
            }
        };
        let alpha = match parts.get(3) {
            Some(a) => number(a, 1.0)?,
            None => 1.0,
        };
        let rgb = match name {
            "rgb" | "rgba" => [
                number(parts[0], 255.0)?,
                number(parts[1], 255.0)?,
                number(parts[2], 255.0)?,
            ],
            "hsl" | "hsla" => {
                let h = number(parts[0], 360.0)?.rem_euclid(1.0) * 12.0;
                let (s, l) = (number(parts[1], 100.0)?, number(parts[2], 100.0)?);
                let a = s * l.min(1.0 - l);
                [0.0, 8.0, 4.0].map(|n: f64| {
                    let k = (n + h) % 12.0;
                    l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
                })
            }
            _ => return None,
        };
        return rgb.iter().all(|v| v.is_finite()).then_some(Colour {
            rgb: rgb.map(|v| v.clamp(0.0, 1.0)),
            alpha: alpha.clamp(0.0, 1.0),
        });
    }
    NAMES
        .binary_search_by_key(&text.as_str(), |n| n.0)
        .ok()
        .map(|i| Colour::of(NAMES[i].1))
}

/// Sorted.
#[rustfmt::skip]
const NAMES: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff), ("antiquewhite", 0xfaebd7), ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4), ("azure", 0xf0ffff), ("beige", 0xf5f5dc), ("bisque", 0xffe4c4),
    ("black", 0x000000), ("blanchedalmond", 0xffebcd), ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2), ("brown", 0xa52a2a), ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0), ("chartreuse", 0x7fff00), ("chocolate", 0xd2691e),
    ("coral", 0xff7f50), ("cornflowerblue", 0x6495ed), ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c), ("cyan", 0x00ffff), ("darkblue", 0x00008b), ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b), ("darkgray", 0xa9a9a9), ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9), ("darkkhaki", 0xbdb76b), ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f), ("darkorange", 0xff8c00), ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000), ("darksalmon", 0xe9967a), ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b), ("darkslategray", 0x2f4f4f), ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1), ("darkviolet", 0x9400d3), ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff), ("dimgray", 0x696969), ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff), ("firebrick", 0xb22222), ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22), ("fuchsia", 0xff00ff), ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff), ("gold", 0xffd700), ("goldenrod", 0xdaa520), ("gray", 0x808080),
    ("green", 0x008000), ("greenyellow", 0xadff2f), ("grey", 0x808080), ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4), ("indianred", 0xcd5c5c), ("indigo", 0x4b0082), ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c), ("lavender", 0xe6e6fa), ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00), ("lemonchiffon", 0xfffacd), ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080), ("lightcyan", 0xe0ffff), ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3), ("lightgreen", 0x90ee90), ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1), ("lightsalmon", 0xffa07a), ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa), ("lightslategray", 0x778899), ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de), ("lightyellow", 0xffffe0), ("lime", 0x00ff00),
    ("limegreen", 0x32cd32), ("linen", 0xfaf0e6), ("magenta", 0xff00ff), ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa), ("mediumblue", 0x0000cd), ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db), ("mediumseagreen", 0x3cb371), ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a), ("mediumturquoise", 0x48d1cc), ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970), ("mintcream", 0xf5fffa), ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5), ("navajowhite", 0xffdead), ("navy", 0x000080), ("oldlace", 0xfdf5e6),
    ("olive", 0x808000), ("olivedrab", 0x6b8e23), ("orange", 0xffa500), ("orangered", 0xff4500),
    ("orchid", 0xda70d6), ("palegoldenrod", 0xeee8aa), ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee), ("palevioletred", 0xdb7093), ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9), ("peru", 0xcd853f), ("pink", 0xffc0cb), ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6), ("purple", 0x800080), ("rebeccapurple", 0x663399),
    ("red", 0xff0000), ("rosybrown", 0xbc8f8f), ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513), ("salmon", 0xfa8072), ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57), ("seashell", 0xfff5ee), ("sienna", 0xa0522d), ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb), ("slateblue", 0x6a5acd), ("slategray", 0x708090),
    ("slategrey", 0x708090), ("snow", 0xfffafa), ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4), ("tan", 0xd2b48c), ("teal", 0x008080), ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347), ("turquoise", 0x40e0d0), ("violet", 0xee82ee), ("wheat", 0xf5deb3),
    ("white", 0xffffff), ("whitesmoke", 0xf5f5f5), ("window", 0xffffff), ("windowtext", 0x000000),
    ("yellow", 0xffff00), ("yellowgreen", 0x9acd32),
];

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: HtmlTheme = HtmlTheme {
        dark: true,
        background: 0x12172a,
        text: 0xe6e8f4,
        muted: 0xa5abc4,
        link: 0x8fa2ff,
    };
    const LIGHT: HtmlTheme = HtmlTheme {
        dark: false,
        background: 0xffffff,
        text: 0x14182a,
        muted: 0x555b74,
        link: 0x3f51b5,
    };

    #[test]
    fn names_are_sorted() {
        assert!(NAMES.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn a_white_page_with_dark_text_takes_the_theme() {
        assert_eq!(
            DARK.style("background-color:#ffffff; color: #000 !important;font-size:14px"),
            "background-color:#12172a; color: #e6e8f4 !important;font-size:14px"
        );
        assert_eq!(DARK.style("background:white"), "background:#12172a");
        assert_eq!(DARK.attribute("FFFFFF", Role::Background), "#12172a");
        assert_eq!(DARK.attribute("windowtext", Role::Text), "#e6e8f4");
    }

    #[test]
    fn shadows_do_not_glow() {
        assert_eq!(
            DARK.style("text-shadow:0 1px 0 #fff;box-shadow:0 1px 2px rgba(0,0,0,.3)"),
            "text-shadow:0 1px 0 #12172a;box-shadow:0 1px 2px rgba(0,0,0,.3)"
        );
    }

    #[test]
    fn what_fits_and_what_is_no_colour_stays() {
        for style in [
            "color:#fff;background:#1a73e8",
            "background:transparent",
            "color:inherit",
            "background:url(data:image/png;base64,red#fff)",
            "font-family:'black',\"white\";width:100px",
            "color:rgba(0,0,0,0)",
            "color",
            ";;",
            "",
            "color:rgb(",
            "background:\"x",
            "color:\u{e9}#",
        ] {
            assert_eq!(DARK.style(style), style);
        }
        for style in ["color:#333", "background:#eef", "border:1px solid #ccc"] {
            assert_eq!(LIGHT.style(style), style);
        }
        assert_eq!(LIGHT.style("background:#fff"), "background:#ffffff");
    }

    #[test]
    fn any_text_can_be_read_on_any_page_it_could_before() {
        let colours = || {
            (0..=0xfffu32).step_by(7).map(|i| {
                let part = |at: u32| (((i >> at) & 15) * 17) << (at * 2);
                Colour::of(part(8) | part(4) | part(0))
            })
        };
        let page = Colour::of(DARK.background);
        for text in colours() {
            let new = DARK.fit(text, Role::Text).unwrap_or(text);
            assert!(contrast(new, page) > 4.5, "{} -> {}", text.css(), new.css());
            for back in colours().step_by(5) {
                if contrast(text, back) < 4.5 {
                    continue;
                }
                let under = DARK.fit(back, Role::Background).unwrap_or(back);
                assert!(
                    contrast(new, under) > 3.0,
                    "{} on {} became {} on {}",
                    text.css(),
                    back.css(),
                    new.css(),
                    under.css()
                );
            }
        }
    }

    #[test]
    fn borders_do_not_glare() {
        let page = Colour::of(DARK.background);
        for border in ["#fff", "#ddd", "#000", "#888"] {
            let new = DARK.fit(parse(border).unwrap(), Role::Border).unwrap();
            let c = contrast(new, page);
            assert!((1.2..6.0).contains(&c), "{border} -> {} {c}", new.css());
        }
    }
}
