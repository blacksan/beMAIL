//! Colours from `design/mock_gen.py` (DARK and LIGHT).

use gpui_kit::{App, BoxShadow, Hsla, Rgba, point, px, rgb, rgba};

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub bg: Hsla,
    pub s1: Hsla,
    pub bar: Hsla,
    pub tonal: Hsla,
    pub ink: Hsla,
    pub mut_: Hsla,
    pub pri: Hsla,
    pub onpri: Hsla,
    pub sel: Hsla,
    pub onsel: Hsla,
    pub out: Hsla,
    pub line: Hsla,
    pub acc: Hsla,
    pub good: Hsla,
    pub err: Hsla,
    pub fab: Hsla,
    pub onfab: Hsla,
}

pub fn hex(value: u32) -> Hsla {
    rgb(value).into()
}

fn hexa(value: u32) -> Hsla {
    Rgba::into(rgba(value))
}

impl Theme {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                bg: hex(0x0B0E1A),
                s1: hex(0x12172A),
                bar: hex(0x1D2440),
                tonal: hex(0x232B4A),
                ink: hex(0xE9EBF5),
                mut_: hex(0x9AA2BE),
                pri: hex(0x8FA2FF),
                onpri: hex(0x0B1452),
                sel: hex(0x8FA2FF),
                onsel: hex(0x0B1452),
                out: hexa(0x9AA8D829),
                line: hex(0x6A7290),
                acc: hex(0xF4B43A),
                good: hex(0x5BD69B),
                err: hex(0xFF8A7A),
                fab: hex(0x8FA2FF),
                onfab: hex(0x0B1452),
            }
        } else {
            Self {
                dark,
                bg: hex(0xF3F4F9),
                s1: hex(0xFFFFFF),
                bar: hex(0xFFFFFF),
                tonal: hex(0xE6E8F2),
                ink: hex(0x151A2E),
                mut_: hex(0x555B72),
                pri: hex(0x3F51B5),
                onpri: hex(0xFFFFFF),
                sel: hex(0x151A2E),
                onsel: hex(0xFFFFFF),
                out: hexa(0x151A2E14),
                line: hex(0x747A92),
                acc: hex(0x8A5A00),
                good: hex(0x187346),
                err: hex(0xB3261E),
                fab: hex(0xDDE1FF),
                onfab: hex(0x001257),
            }
        }
    }

    /// The soft shadow under floating pills.
    pub fn lift(&self) -> Vec<BoxShadow> {
        let (color, blur, y) = if self.dark {
            (0x00000073, 30., 12.)
        } else {
            (0x151A2E24, 28., 10.)
        };
        vec![BoxShadow {
            color: hexa(color),
            offset: point(px(0.), px(y)),
            blur_radius: px(blur),
            spread_radius: px(0.),
            inset: false,
        }]
    }

    /// Passes the palette on to the gpui-component text fields.
    pub fn apply_to_components(&self, cx: &mut App) {
        use gpui_kit::component::{Theme as Components, ThemeMode};
        let mode = if self.dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        Components::change(mode, None, cx);
        let theme = Components::global_mut(cx);
        theme.font_family = crate::FONT.into();
        theme.colors.foreground = self.ink;
        theme.colors.muted_foreground = self.mut_;
        theme.colors.background = self.s1;
        theme.colors.caret = self.pri;
        theme.colors.selection = self.pri.opacity(0.35);
        theme.colors.input = self.line;
        theme.colors.ring = self.pri;
        cx.refresh_windows();
    }
}
