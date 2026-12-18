use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString, assets::AllAssets};

const PODPANE_LOGO_SVG: &[u8] = include_bytes!("../../../assets/logo.svg");

pub struct PodpaneAssets;

impl AssetSource for PodpaneAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == "icons/podpane-logo.svg" {
            return Ok(Some(Cow::Borrowed(PODPANE_LOGO_SVG)));
        }
        AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut items = AllAssets.list(path)?;
        if path.is_empty() || "icons/podpane-logo.svg".starts_with(path) {
            items.push(SharedString::from("icons/podpane-logo.svg"));
        }
        Ok(items)
    }
}

pub fn embedded_fonts() -> Vec<Cow<'static, [u8]>> {
    vec![
        Cow::Borrowed(include_bytes!(
            "../../../assets/fonts/PlusJakartaSans-Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../assets/fonts/PlusJakartaSans-Medium.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../assets/fonts/PlusJakartaSans-SemiBold.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../assets/fonts/JetBrainsMonoNerdFont-Regular.ttf"
        )),
        Cow::Borrowed(include_bytes!(
            "../../../assets/fonts/JetBrainsMonoNerdFont-Medium.ttf"
        )),
    ]
}
