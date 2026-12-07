use gpui::{AnyElement, Context};

use super::ui;
use crate::app::FlareVpnApp;

pub fn render(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();

    let interval_open = app.settings.auto_update;
    let interval_state = app.input("auto_update_interval").clone();
    let interval_focused = app.input_focused(&interval_state);

    let update_interval_toggle = ui::toggle_row(
        app,
        t.subs_tab.update_interval,
        Some(t.subs_tab.update_interval_desc),
        "update_interval",
        cx,
    );
    let force_auto_update_toggle = ui::toggle_row(
        app,
        t.subs_tab.force_auto_update,
        Some(t.subs_tab.force_auto_update_desc),
        "auto_update",
        cx,
    );

    let auto_update_rows = vec![
        update_interval_toggle,
        ui::divider(),
        force_auto_update_toggle,
        ui::collapsible(
            "subs-autoupdate",
            app.expand_gen("subs-autoupdate"),
            app.expand_animating("subs-autoupdate"),
            interval_open,
            vec![
                ui::divider(),
                ui::row(
                    t.subs_tab.update_every_secs,
                    None,
                    ui::input_frame(
                        "auto_update_interval",
                        &interval_state,
                        interval_focused,
                        96.0,
                    ),
                ),
            ],
        ),
    ];

    let timeout_rows = vec![ui::row_with_slider(
        app,
        t.subs_tab.timeout,
        Some(t.subs_tab.timeout_desc),
        "update_timeout",
        1,
        25,
        cx,
    )];

    let ua_state = app.input("user_agent").clone();
    let ua_focused = app.input_focused(&ua_state);

    let ua_rows = vec![ui::row(
        t.subs_tab.user_agent_label,
        None,
        ui::input_frame("user_agent", &ua_state, ua_focused, 320.0),
    )];

    let data_rows = vec![
        ui::toggle_row(
            app,
            t.subs_tab.send_hwid,
            Some(t.subs_tab.send_hwid_desc),
            "send_hwid",
            cx,
        ),
        ui::divider(),
        ui::toggle_row(
            app,
            t.subs_tab.send_os,
            Some(t.subs_tab.send_os_desc),
            "send_os",
            cx,
        ),
        ui::divider(),
        ui::toggle_row(
            app,
            t.subs_tab.send_model,
            Some(t.subs_tab.send_model_desc),
            "send_model",
            cx,
        ),
    ];

    ui::settings_page(
        app.settings_scroll.clone(),
        t.subs_tab.title,
        vec![
            ui::section(t.subs_tab.auto_update, auto_update_rows, None),
            ui::section("", timeout_rows, None),
            ui::section(t.subs_tab.user_agent, ua_rows, None),
            ui::section(t.subs_tab.data_management, data_rows, None),
        ],
    )
}
