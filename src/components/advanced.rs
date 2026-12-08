use gpui::{div, prelude::*, px, rgb, AnyElement, Context, FontWeight};

use super::ui;
use crate::app::{FlareVpnApp, SettingsMenuId};
use crate::dns;
use crate::theme as colors;

pub fn render(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();

    let fragmentation_open = app.settings.fragmentation_enabled;
    let fragmentation_toggle = ui::toggle_row(
        app,
        t.adv_tab.fragmentation,
        None,
        "fragmentation_enabled",
        cx,
    );
    let fragmentation_extra = vec![
        ui::divider(),
        ui::dropdown_row(
            app,
            t.adv_tab.fallback,
            None,
            SettingsMenuId::FragmentationFallback,
            cx,
        ),
        ui::divider(),
        ui::number_row(app, t.adv_tab.timeout, None, "fragmentation_timeout"),
    ];
    let fragmentation_rows = vec![
        fragmentation_toggle,
        ui::collapsible(
            "adv-fragmentation",
            app.expand_gen("adv-fragmentation"),
            app.expand_animating("adv-fragmentation"),
            fragmentation_open,
            fragmentation_extra,
        ),
    ];

    let mux_open = app.settings.mux_enabled;
    let mux_toggle = ui::toggle_row(app, t.adv_tab.mux, None, "mux_enabled", cx);
    let mux_extra = vec![
        ui::divider(),
        ui::dropdown_row(app, t.adv_tab.method, None, SettingsMenuId::MuxProtocol, cx),
        ui::divider(),
        ui::number_row(app, t.adv_tab.concurrency, None, "mux_concurrency"),
        ui::divider(),
        ui::dropdown_row(
            app,
            t.adv_tab.add_padding,
            None,
            SettingsMenuId::MuxPadding,
            cx,
        ),
    ];
    let mux_rows = vec![
        mux_toggle,
        ui::collapsible(
            "adv-mux",
            app.expand_gen("adv-mux"),
            app.expand_animating("adv-mux"),
            mux_open,
            mux_extra,
        ),
    ];

    let custom_dns_visible = app.settings.remote_dns == "custom";
    let mut dns_rows = vec![ui::dropdown_row(
        app,
        t.adv_tab.remote_dns,
        None,
        SettingsMenuId::RemoteDns,
        cx,
    )];

    if custom_dns_visible {
        dns_rows.push(ui::divider());
        dns_rows.push(custom_dns_row(app));
    } else if app.settings.remote_dns != "auto" {
        dns_rows.push(ui::divider());
        dns_rows.push(ui::dropdown_row(
            app,
            t.adv_tab.encryption,
            None,
            SettingsMenuId::RemoteDnsType,
            cx,
        ));
    }

    dns_rows.push(ui::divider());
    dns_rows.push(ui::toggle_row(
        app,
        t.adv_tab.strictly_tun,
        None,
        "remote_dns_strictly_tun",
        cx,
    ));

    let race_open = app.settings.parallel_dns_enabled;
    let race_toggle = ui::toggle_row(app, t.adv_tab.dns_race, None, "parallel_dns_enabled", cx);
    let mut race_extra = vec![
        ui::divider(),
        ui::dropdown_row(
            app,
            t.adv_tab.secondary_dns,
            None,
            SettingsMenuId::SecondaryRemoteDns,
            cx,
        ),
    ];
    if app.settings.secondary_remote_dns == "custom" {
        race_extra.push(ui::divider());
        race_extra.push(secondary_dns_row(app));
    } else {
        race_extra.push(ui::divider());
        race_extra.push(ui::dropdown_row(
            app,
            t.adv_tab.encryption,
            None,
            SettingsMenuId::SecondaryRemoteDnsType,
            cx,
        ));
    }
    let race_rows = vec![
        race_toggle,
        ui::collapsible(
            "adv-dns-race",
            app.expand_gen("adv-dns-race"),
            app.expand_animating("adv-dns-race"),
            race_open,
            race_extra,
        ),
    ];

    let stack_desc = match app.settings.network_stack.as_str() {
        "system" => t.adv_tab.stack_desc_system,
        "gvisor" => t.adv_tab.stack_desc_gvisor,
        _ => t.adv_tab.stack_desc_mixed,
    };

    let spoof_open = app.settings.tls_spoof_enabled;
    let spoof_toggle = ui::toggle_row(app, t.adv_tab.tls_spoof, None, "tls_spoof_enabled", cx);
    let spoof_extra = vec![
        ui::divider(),
        spoof_domain_row(app),
        ui::divider(),
        ui::dropdown_row(
            app,
            t.adv_tab.tls_spoof_method,
            None,
            SettingsMenuId::TlsSpoofMethod,
            cx,
        ),
    ];
    let spoof_rows = vec![
        spoof_toggle,
        ui::collapsible(
            "adv-tls-spoof",
            app.expand_gen("adv-tls-spoof"),
            app.expand_animating("adv-tls-spoof"),
            spoof_open,
            spoof_extra,
        ),
    ];

    ui::settings_page(
        app.settings_scroll.clone(),
        t.advanced,
        vec![
            ui::section(
                t.adv_tab.fragmentation_title,
                fragmentation_rows,
                Some(t.adv_tab.fragmentation_desc),
            ),
            ui::section(t.adv_tab.mux_title, mux_rows, Some(t.adv_tab.mux_desc)),
            ui::section(
                t.adv_tab.tls_spoof_title,
                spoof_rows,
                Some(t.adv_tab.tls_spoof_desc),
            ),
            ui::section(
                t.adv_tab.fingerprint_title,
                vec![ui::dropdown_row(
                    app,
                    t.adv_tab.tls_fingerprint,
                    None,
                    SettingsMenuId::TlsFingerprint,
                    cx,
                )],
                Some(t.adv_tab.fingerprint_desc),
            ),
            ui::section(t.adv_tab.remote_dns_title, dns_rows, None),
            ui::section(
                t.adv_tab.dns_race_title,
                race_rows,
                Some(t.adv_tab.dns_race_desc),
            ),
            ui::section(
                t.adv_tab.dns_cache_title,
                vec![ui::toggle_row(
                    app,
                    t.adv_tab.optimistic_cache,
                    None,
                    "dns_optimistic",
                    cx,
                )],
                Some(t.adv_tab.optimistic_cache_desc),
            ),
            ui::section(
                t.adv_tab.fake_ip_title,
                vec![ui::toggle_row(
                    app,
                    t.adv_tab.enable_fake_ip,
                    None,
                    "fake_ip_enabled",
                    cx,
                )],
                Some(t.adv_tab.fake_ip_desc),
            ),
            ui::section(
                t.adv_tab.chain_title,
                vec![ui::toggle_row(
                    app,
                    t.adv_tab.reset_chain,
                    None,
                    "reset_chain_on_disconnect",
                    cx,
                )],
                Some(t.adv_tab.chain_desc),
            ),
            ui::section(
                t.adv_tab.mtu_title,
                vec![mtu_row(app, cx)],
                Some(t.adv_tab.mtu_desc),
            ),
            ui::section(
                t.adv_tab.stack_title,
                vec![ui::dropdown_row(
                    app,
                    t.adv_tab.stack_use,
                    None,
                    SettingsMenuId::NetworkStack,
                    cx,
                )],
                Some(stack_desc),
            ),
        ],
    )
}

fn spoof_domain_row(app: &FlareVpnApp) -> AnyElement {
    let t = app.strings();
    let state = app.input("tls_spoof_domain");
    let focused = app.input_focused(state);
    ui::row(
        t.adv_tab.tls_spoof_domain,
        None,
        ui::input_frame("tls_spoof_domain", state, focused, 220.0),
    )
}

fn custom_dns_row(app: &FlareVpnApp) -> AnyElement {
    let t = app.strings();
    let address = app.settings.custom_remote_dns.clone();
    let parsed = dns::parse_custom_dns_address(&address, true);

    let badge = if address.trim().is_empty() {
        None
    } else {
        Some(match parsed.server_port {
            Some(port) => format!("{}: {}:{port}", parsed.type_label(), parsed.server),
            None => format!("{}: {}", parsed.type_label(), parsed.server),
        })
    };

    dns_input_row(
        app,
        t.adv_tab.custom_dns_label,
        Some(t.adv_tab.custom_dns_hint),
        "custom_remote_dns",
        badge,
    )
}

fn secondary_dns_row(app: &FlareVpnApp) -> AnyElement {
    let t = app.strings();
    let address = app.settings.secondary_custom_remote_dns.clone();
    let parsed = dns::parse_custom_dns_address(&address, true);

    let badge = if address.trim().is_empty() {
        None
    } else {
        Some(match parsed.server_port {
            Some(port) => format!("{}: {}:{port}", parsed.type_label(), parsed.server),
            None => format!("{}: {}", parsed.type_label(), parsed.server),
        })
    };

    dns_input_row(
        app,
        t.adv_tab.custom_dns_label,
        Some(t.adv_tab.custom_dns_hint),
        "secondary_custom_remote_dns",
        badge,
    )
}

fn dns_input_row(
    app: &FlareVpnApp,
    label: &'static str,
    hint: Option<&'static str>,
    key: &'static str,
    badge: Option<String>,
) -> AnyElement {
    let mut header = div()
        .flex()
        .flex_wrap()
        .min_w(px(0.))
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(13.5))
                .line_height(px(17.0))
                .text_color(rgb(colors::TEXT_PRIMARY))
                .child(label),
        );

    if let Some(badge) = badge {
        header = header.child(
            div()
                .px(px(8.0))
                .py(px(3.0))
                .rounded(px(6.0))
                .bg(gpui::rgba(colors::accent_alpha(0x26)))
                .text_size(px(10.5))
                .line_height(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(colors::accent()))
                .max_w_full()
                .overflow_hidden()
                .child(div().truncate().child(badge)),
        );
    }

    let state = app.input(key);
    let focused = app.input_focused(state);

    let mut row = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .px(px(16.0))
        .py(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(header),
        )
        .child(ui::input_frame(key, state, focused, 320.0));
    if let Some(hint) = hint {
        row = row.child(ui::hint(hint));
    }
    row.into_any_element()
}

fn mtu_row(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let auto = app.settings.mtu_auto;
    let state = app.input("mtu_value");
    let focused = app.input_focused(state);

    let badge = super::obsidian::button("mtu-auto-badge")
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(6.0))
        .text_size(px(10.5))
        .line_height(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor(gpui::CursorStyle::PointingHand)
        .when(auto, |element| {
            element
                .bg(gpui::rgba(colors::accent_alpha(0x26)))
                .text_color(rgb(colors::accent()))
        })
        .when(!auto, |element| {
            element
                .bg(gpui::rgba(0xffffff14))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .hover(|style| style.text_color(rgb(colors::TEXT_PRIMARY)))
        })
        .on_click(cx.listener(|app, _, _, cx| {
            app.update_setting_flag("mtu_auto", !app.settings.mtu_auto, cx);
        }))
        .child(t.common.auto);

    let input = if auto {
        div()
            .w(px(110.))
            .h(px(34.))
            .px(px(10.))
            .flex()
            .items_center()
            .justify_end()
            .rounded(px(8.))
            .border_1()
            .border_color(colors::BORDER)
            .bg(rgb(colors::BG_PRIMARY))
            .text_color(rgb(colors::TEXT_SECONDARY))
            .child(app.settings.mtu_value.to_string())
            .into_any_element()
    } else {
        ui::input_frame("mtu_value", state, focused, 110.)
    };

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .min_h(px(44.0))
        .px(px(16.0))
        .py(px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(13.5))
                        .line_height(px(17.0))
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(t.adv_tab.mtu),
                )
                .child(badge),
        )
        .child(input)
        .into_any_element()
}
