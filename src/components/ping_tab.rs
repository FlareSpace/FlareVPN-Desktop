use gpui::{div, prelude::*, px, rgb, svg, AnyElement, Context, CursorStyle, FontWeight};

use super::ui;
use crate::app::{FlareVpnApp, SettingsMenuId};
use crate::settings::PingType;
use crate::theme as colors;

pub fn render(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();

    let type_desc = match app.settings.ping_type {
        PingType::Proxy => t.ping_tab.proxy_desc,
        PingType::Tcp => t.ping_tab.tcp_desc,
        PingType::Icmp => t.ping_tab.icmp_desc,
    };

    let url_state = app.input("ping_test_url");
    let url_focused = app.input_focused(url_state);

    let url_block = div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .px(px(16.0))
        .py(px(12.0))
        .child(ui::input_frame(
            "ping_test_url",
            url_state,
            url_focused,
            420.0,
        ))
        .child(
            div()
                .text_size(px(11.0))
                .line_height(px(14.5))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .opacity(0.9)
                .child(t.ping_tab.test_url_desc),
        )
        .into_any_element();

    ui::settings_page(
        app.settings_scroll.clone(),
        t.ping_tab.title,
        vec![
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(17.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(t.ping_tab.ping_type),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap(px(7.0))
                        .child(ping_type_card(
                            app,
                            PingType::Proxy,
                            t.ping_tab.via_proxy,
                            "icons/cloud.svg",
                            cx,
                        ))
                        .child(ping_type_card(
                            app,
                            PingType::Tcp,
                            "TCP",
                            "icons/link.svg",
                            cx,
                        ))
                        .child(ping_type_card(
                            app,
                            PingType::Icmp,
                            "ICMP",
                            "icons/zap.svg",
                            cx,
                        )),
                )
                .child(
                    div()
                        .px(px(2.0))
                        .text_size(px(12.0))
                        .line_height(px(16.0))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(type_desc),
                )
                .into_any_element(),
            ui::section(t.ping_tab.test_url, vec![url_block], None),
            ui::section(
                t.ping_tab.display,
                vec![ui::dropdown_row(
                    app,
                    t.ping_tab.style,
                    None,
                    SettingsMenuId::PingStyle,
                    cx,
                )],
                None,
            ),
            ui::section(
                t.ping_tab.sorting,
                vec![ui::toggle_row(
                    app,
                    t.ping_tab.sort_reachable,
                    None,
                    "ping_sort_reachable",
                    cx,
                )],
                Some(t.ping_tab.sort_reachable_desc),
            ),
            ui::section(
                "",
                vec![ui::row_with_slider(
                    app,
                    t.ping_tab.timeout,
                    None,
                    "ping_timeout",
                    1,
                    20,
                    cx,
                )],
                None,
            ),
        ],
    )
}

fn ping_type_card(
    app: &mut FlareVpnApp,
    value: PingType,
    label: &'static str,
    icon: &'static str,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let selected = app.settings.ping_type == value;

    super::obsidian::button(("ping-type-card", value as u64))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .flex_1()
        .min_w(px(0.))
        .py(px(16.0))
        .rounded(px(12.0))
        .cursor(CursorStyle::PointingHand)
        .when(selected, |element| {
            element
                .bg(gpui::rgba(colors::accent_alpha(0x26)))
                .border_1()
                .border_color(rgb(colors::accent()))
        })
        .when(!selected, |element| {
            element
                .bg(rgb(colors::BG_CARD))
                .border_1()
                .border_color(colors::BORDER)
                .hover(|style| {
                    style
                        .bg(rgb(colors::BG_CARD_HOVER))
                        .border_color(gpui::rgba(0xffffff2e))
                })
        })
        .on_click(cx.listener(move |app, _, _, cx| {
            if app.settings.ping_type != value {
                app.update_ping_type(value, cx);
            }
        }))
        .child(svg().path(icon).size(px(22.0)).text_color(rgb(if selected {
            colors::accent()
        } else {
            colors::TEXT_SECONDARY
        })))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .text_center()
                .text_size(px(13.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(if selected {
                    colors::TEXT_PRIMARY
                } else {
                    colors::TEXT_SECONDARY
                }))
                .child(label),
        )
        .into_any_element()
}
