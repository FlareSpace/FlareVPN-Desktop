use gpui::{AnyElement, Context};

use super::ui;
use crate::app::{FlareVpnApp, SettingsMenuId};

pub fn render(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();

    ui::settings_page(
        app.settings_scroll.clone(),
        t.language,
        vec![ui::section(
            "",
            vec![ui::dropdown_row(
                app,
                t.language_tab.application_language,
                None,
                SettingsMenuId::Language,
                cx,
            )],
            None,
        )],
    )
}
