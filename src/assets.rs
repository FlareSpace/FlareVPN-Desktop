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
    asset!("icons/ping-good.svg"),
    asset!("icons/ping-medium.svg"),
    asset!("icons/ping-bad.svg"),
    asset!("icons/routing.svg"),
    asset!("icons/subscriptions.svg"),
    asset!("icons/trash.svg"),
    asset!("icons/zap.svg"),
    asset!("obsidian/capsule-compact.svg"),
    asset!("obsidian/capsule-lit-compact.svg"),
    asset!("obsidian/capsule-lit.svg"),
    asset!("obsidian/capsule.svg"),
    asset!("obsidian/chart.svg"),
    asset!("obsidian/chev.svg"),
    asset!("obsidian/chev-right.svg"),
    asset!("obsidian/chrome.svg"),
    asset!("obsidian/clipboard.svg"),
    asset!("obsidian/clock.svg"),
    asset!("obsidian/close.svg"),
    asset!("obsidian/copy.svg"),
    asset!("obsidian/devices.svg"),
    asset!("obsidian/disc-idle.svg"),
    asset!("obsidian/disc-lit.svg"),
    asset!("obsidian/disc-pending.svg"),
    asset!("obsidian/download.svg"),
    asset!("obsidian/edit.svg"),
    asset!("obsidian/facets.svg"),
    asset!("obsidian/gauge.svg"),
    asset!("obsidian/info.svg"),
    asset!("obsidian/key.svg"),
    asset!("obsidian/layers.svg"),
    asset!("obsidian/link.svg"),
    asset!("obsidian/log.svg"),
    asset!("obsidian/logout.svg"),
    asset!("obsidian/logo.svg"),
    asset!("obsidian/maximize.svg"),
    asset!("obsidian/minimize.svg"),
    asset!("obsidian/more.svg"),
    asset!("obsidian/plug.svg"),
    asset!("obsidian/plus.svg"),
    asset!("obsidian/power.svg"),
    asset!("obsidian/qr.svg"),
    asset!("obsidian/reflection.svg"),
    asset!("obsidian/refresh.svg"),
    asset!("obsidian/restore.svg"),
    asset!("obsidian/route.svg"),
    asset!("obsidian/search.svg"),
    asset!("obsidian/settings.svg"),
    asset!("obsidian/shield.svg"),
    asset!("obsidian/spark.svg"),
    asset!("obsidian/telegram.svg"),
    asset!("obsidian/tunnel.svg"),
    asset!("obsidian/upload.svg"),
    asset!("obsidian/user.svg"),
    asset!("obsidian/wallet.svg"),
    asset!("obsidian/waypoints.svg"),
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(ASSETS
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| {
                if path.starts_with("obsidian/") {
                    Cow::Owned(crate::theme::recolor_svg(bytes))
                } else {
                    Cow::Borrowed(*bytes)
                }
            }))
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
