use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

#[derive(rust_embed::RustEmbed)]
#[folder = "assets"]
#[include = "icons/*.svg"]
struct Icons;

pub struct CapsaAssets;

impl AssetSource for CapsaAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match Icons::get(path) {
            Some(file) => Ok(Some(file.data)),
            None => gpui_kit::assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut names: Vec<SharedString> = Icons::iter().filter(|name| name.starts_with(path)).map(|name| SharedString::from(name.to_string())).collect();
        names.extend(gpui_kit::assets::Assets.list(path)?);
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_the_app_uses_loads() {
        for name in [
            "activity",
            "key-round",
            "users-round",
            "user-round",
            "plug",
            "package",
            "trash",
            "pencil",
            "shield-check",
            "shield-alert",
            "circle-alert",
            "refresh-cw",
            "copy",
            "plus",
            "check",
            "x",
            "inbox",
            "settings",
            "capsa-mark",
        ] {
            assert!(CapsaAssets.load(&format!("icons/{name}.svg")).unwrap().is_some(), "{name}");
        }
    }
}
