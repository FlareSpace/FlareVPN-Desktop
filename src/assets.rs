use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, SharedString};

pub struct Assets;

macro_rules! asset {
    ($path:literal) => {
        ($path, include_bytes!(concat!("../assets/", $path)))
    };
}

const ASSETS: &[(&str, &[u8])] = &[
    asset!("icons/app.png"),
    asset!("icons/advanced.svg"),
    asset!("icons/arrow-left.svg"),
    asset!("icons/basic.svg"),
    asset!("icons/check.svg"),
    asset!("icons/chevron-down.svg"),
    asset!("icons/close.svg"),
    asset!("icons/cloud.svg"),
    asset!("icons/language.svg"),
    asset!("icons/link.svg"),
    asset!("icons/management.svg"),
    asset!("icons/personalization.svg"),
    asset!("icons/ping.svg"),
    asset!("icons/routing.svg"),
    asset!("icons/subscriptions.svg"),
    asset!("icons/zap.svg"),
    asset!("obsidian/capsule-compact.svg"),
    asset!("obsidian/capsule-lit-compact.svg"),
    asset!("obsidian/capsule-lit.svg"),
    asset!("obsidian/capsule.svg"),
    asset!("obsidian/chev.svg"),
    asset!("obsidian/chrome.svg"),
    asset!("obsidian/clipboard.svg"),
    asset!("obsidian/clock.svg"),
    asset!("obsidian/close.svg"),
    asset!("obsidian/disc-idle.svg"),
    asset!("obsidian/disc-lit.svg"),
    asset!("obsidian/disc-pending.svg"),
    asset!("obsidian/download.svg"),
    asset!("obsidian/edit.svg"),
    asset!("obsidian/facets.svg"),
    asset!("obsidian/gauge.svg"),
    asset!("obsidian/info.svg"),
    asset!("obsidian/log.svg"),
    asset!("obsidian/logo.svg"),
    asset!("obsidian/maximize.svg"),
    asset!("obsidian/minimize.svg"),
    asset!("obsidian/more.svg"),
    asset!("obsidian/plug.svg"),
    asset!("obsidian/plus.svg"),
    asset!("obsidian/power.svg"),
    asset!("obsidian/reflection.svg"),
    asset!("obsidian/refresh.svg"),
    asset!("obsidian/restore.svg"),
    asset!("obsidian/route.svg"),
    asset!("obsidian/search.svg"),
    asset!("obsidian/settings.svg"),
    asset!("obsidian/telegram.svg"),
    asset!("obsidian/tunnel.svg"),
    asset!("obsidian/upload.svg"),
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ASSETS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ASSETS
            .iter()
            .filter_map(|(name, _)| {
                let (directory, file) = name.split_once('/')?;
                (directory == path).then(|| file.into())
            })
            .collect())
    }
}
