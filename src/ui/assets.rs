use std::borrow::Cow;

use anyhow::Result;
use gpui_kit::{App, AssetSource, SharedString};

use super::icons;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(name) = path
            .strip_prefix("icons/")
            .and_then(|p| p.strip_suffix(".svg"))
        {
            return Ok(icons::icon_bytes(name).map(Cow::Borrowed));
        }
        Ok(None)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut out = Vec::new();
        if path.starts_with("icons") {
            for name in [
                "home",
                "add",
                "collections",
                "build",
                "tune",
                "warning",
                "settings",
                "download",
                "downloading",
                "history",
                "account-circle",
                "cloud-download",
                "cloud-sync",
                "delete-outline",
                "delete-forever",
                "folder",
                "folder-open",
                "refresh",
                "play-arrow",
                "pause",
                "stop",
                "check",
                "close",
                "chevron-left",
                "chevron-right",
                "expand-more",
                "expand-less",
                "fa-search",
                "menu",
                "more-horiz",
                "open-in-new",
                "save",
                "undo",
                "edit",
                "info-outlined",
                "cancel",
                "label",
                "extension",
                "terminal",
                "bar-chart",
                "description",
                "content-copy",
                "lock",
                "visibility",
                "visibility-off",
                "update",
                "star",
                "shopping-bag",
                "travel-explore",
                "sports-esports",
                "logout",
            ] {
                out.push(SharedString::from(format!("icons/{name}.svg")));
            }
        }
        Ok(out)
    }
}

pub fn load_fonts(cx: &mut App) {
    let fonts: Vec<Cow<'static, [u8]>> = vec![
        Cow::Borrowed(include_bytes!("../../assets/fonts/Cabin-400.ttf") as &[u8]),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Cabin-600.ttf") as &[u8]),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Rubik-400.ttf") as &[u8]),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Rubik-600.ttf") as &[u8]),
        Cow::Borrowed(include_bytes!("../../assets/fonts/NotoSansMono-400.ttf") as &[u8]),
        Cow::Borrowed(include_bytes!("../../assets/fonts/NotoSansMono-600.ttf") as &[u8]),
    ];
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        eprintln!("loading fonts: {err:#}");
    }
}
