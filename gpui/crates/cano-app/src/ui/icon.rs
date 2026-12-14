//! Icons: the extracted Iconify SVGs (see `gpui/tools/gen-icons.mjs`) served two ways —
//! `icon()` paints an `Svg` from the embedded bytes directly (currentColor tinted to the given colour,
//! multi-colour icons keep their own fills), and the `EmbeddedAssets` asset source serves the same bytes
//! by path for `img()` (the app logo PNG).

use std::borrow::Cow;

use gpui::prelude::*;
use gpui::{AssetSource, Hsla, SharedString, Svg, px, svg};

use crate::icons::ICONS;

/// Looks up embedded bytes by asset path (`lucide/plus.svg`, `cano.png`, …).
fn bytes_for(path: &str) -> Option<&'static [u8]> {
    ICONS
        .iter()
        .find(|(rel, _)| *rel == path)
        .map(|(_, bytes)| *bytes)
}

/// Asset source registered at startup: serves `icons/<path>` from the embedded set.
pub struct EmbeddedAssets;

impl AssetSource for EmbeddedAssets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        let rel = path.strip_prefix("icons/");
        Ok(rel.and_then(bytes_for).map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
        let prefix = path.strip_prefix("icons/").unwrap_or(path);
        Ok(ICONS
            .iter()
            .map(|(rel, _)| *rel)
            .filter(|rel| rel.starts_with(prefix))
            .map(|rel| SharedString::from(format!("icons/{rel}")))
            .collect())
    }
}

/// An icon by its renderer name (`lucide/plus`, `codicon/cloud-download`, …) at `size` px, tinted `color`.
/// Unknown names render nothing (the caller asked for an icon the extraction did not include — fix `gen-icons`).
pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    let rel = format!("{name}.svg");
    if bytes_for(&rel).is_none() {
        log::warn!(target: "app", "missing icon {name} (run gpui/tools/gen-icons.mjs)");
        return svg().size(px(size)).text_color(color);
    }
    // Path-based (through the asset source) rather than data(): the renderer sizes path SVGs from the
    // element's style box, while data() SVGs at zero intrinsic size (no width/height attrs) painted nothing.
    svg().path(format!("icons/{rel}")).size(px(size)).text_color(color)
}

/// The app logo (empty state, sidebar brand) as an `img` element path for `gpui::img("icons/cano.png")`.
pub const LOGO_PATH: &str = "icons/cano.png";
