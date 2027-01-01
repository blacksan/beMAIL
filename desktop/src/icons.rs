//! SVG assets, embedded in the binary. The duotone set comes from `design/icons.py` (see
//! the spike's generator); the line icons from `assets/gen_icons.py`.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Hsla, Image, ImageFormat, SharedString, Styled, Svg, px, svg};

macro_rules! assets {
    ($($name:literal),* $(,)?) => {
        const FILES: &[(&str, &[u8])] = &[$((
            concat!("icons/", $name, ".svg"),
            include_bytes!(concat!("../assets/icons/", $name, ".svg")),
        )),*];
    };
}

assets!(
    "mail",
    "inbox",
    "star",
    "star-solid",
    "draft",
    "outbox",
    "archive",
    "folder",
    "device",
    "compose",
    "settings",
    "sync",
    "reply",
    "forward",
    "spam",
    "trash",
    "send",
    "clip",
    "options",
    "accounts",
    "calendar",
    "add",
    "check",
    "lock",
    "cloud",
    "case",
    "downloads",
    "globe",
    "history",
    "about",
    "qr",
    "line-search",
    "line-filter",
    "win-min",
    "win-max",
    "win-close",
    "caption-min",
    "caption-max",
    "caption-close",
    "line-back",
    "line-chevron",
    "line-down",
    "line-x",
    "line-check",
    "line-eye",
    "line-eye-off",
    "line-list",
    "line-more",
    "mark",
);

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}

/// A single-colour (or duotone, through alpha) icon.
pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    let path = format!("icons/{name}.svg");
    // A wrong name draws nothing at all, which is easily missed.
    debug_assert!(FILES.iter().any(|(n, _)| *n == path), "no icon {name}");
    svg()
        .path(path)
        .size(px(size))
        .flex_none()
        .text_color(color)
}

fn bytes(name: &str) -> Vec<u8> {
    let path = format!("icons/{name}.svg");
    FILES
        .iter()
        .find(|(n, _)| *n == path)
        .map(|(_, b)| b.to_vec())
        .unwrap_or_default()
}

fn art(name: &str) -> std::sync::Arc<Image> {
    std::sync::Arc::new(Image::from_bytes(ImageFormat::Svg, bytes(name)))
}

/// The logo, in full colour.
pub fn mark() -> std::sync::Arc<Image> {
    art("mark")
}
