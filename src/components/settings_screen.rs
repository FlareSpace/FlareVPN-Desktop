use gpui::{div, prelude::*, px, rgb, rgba, svg, AnyElement, Context};

use crate::app::{FlareVpnApp, Tab};
use crate::i18n::Translations;
use crate::theme as colors;

use super::obsidian::{button, gradient};

const GROUPS: &[&[Tab]] = &[
    &[Tab::Basic, Tab::Advanced, Tab::Routing],
    &[Tab::Ping, Tab::Subscriptions],
    &[Tab::Personalization, Tab::Language],
    &[Tab::Management],
];

pub fn render(app: &mut FlareVpnApp, compact: bool, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .bg(gradient(155., 0x201e24ff, 0x151519ff))
        .child(
            div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .when(compact, |body| body.flex_col())
                .child(nav_panel(app, compact, cx))
                .child(app.render_settings_content(cx)),
        )
        .into_any_element()
}

fn nav_panel(app: &FlareVpnApp, compact: bool, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();

    div()
        .id("settings-navigation")
        .flex()
        .flex_none()
        .gap(px(6.))
        .bg(gradient(155., 0x201e24ff, 0x19181dff))
        .border_color(colors::BORDER)
        .when(compact, |nav| {
            nav.border_b_1()
                .px(px(10.))
                .py(px(8.))
                .flex_wrap()
                .child(back_button(t, true, cx))
                .children(
                    [
                        Tab::Basic,
                        Tab::Ping,
                        Tab::Subscriptions,
                        Tab::Advanced,
                        Tab::Routing,
                        Tab::Personalization,
                        Tab::Language,
                        Tab::Management,
                    ]
                    .into_iter()
                    .map(|tab| nav_item(tab, app.active_tab, t, cx)),
                )
        })
        .when(!compact, |nav| {
            nav.flex_col()
                .w(px(186.))
                .gap(px(8.))
                .border_r_1()
                .p(px(12.))
                .overflow_y_scroll()
                .child(back_button(t, false, cx))
                .child(div().flex_none().h(px(1.)).w_full().bg(colors::BORDER))
                .children(
                    GROUPS
                        .iter()
                        .zip([t.vpn_settings, t.app_settings, t.appearance, t.flare_vpn])
                        .map(|(tabs, label)| {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.))
                                .flex_none()
                                .child(
                                    div()
                                        .pt(px(10.))
                                        .pl(px(9.))
                                        .text_size(px(11.))
                                        .text_color(rgb(colors::TEXT_SECONDARY))
                                        .child(label),
                                )
                                .children(
                                    tabs.iter().map(|tab| nav_item(*tab, app.active_tab, t, cx)),
                                )
                        }),
                )
        })
        .into_any_element()
}

fn back_button(
    t: &'static Translations,
    compact: bool,
    cx: &mut Context<FlareVpnApp>,
) -> impl IntoElement {
    button("settings-back")
        .debug_selector(|| "settings-back".into())
        .group("settings-back")
        .flex()
        .items_center()
        .gap(px(7.))
        .h(px(34.))
        .px(px(9.))
        .rounded(px(7.))
        .text_size(px(12.5))
        .line_height(px(16.))
        .text_color(rgb(colors::TEXT_SECONDARY))
        .hover(|style| style.bg(rgba(0xffffff0b)).text_color(rgb(colors::accent())))
        .on_click(cx.listener(|app, _, window, cx| app.close_settings(window, cx)))
        .child(
            svg()
                .path("icons/arrow-left.svg")
                .size(px(15.))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .group_hover("settings-back", |style| {
                    style.text_color(rgb(colors::accent()))
                }),
        )
        .child(t.back_to_profiles)
        .when(!compact, |row| row.child(div().flex_1()))
        .child(
            div()
                .flex_none()
                .px(px(5.))
                .py(px(1.))
                .rounded(px(4.))
                .border_1()
                .border_color(rgba(0xffffff14))
                .text_size(px(10.))
                .line_height(px(12.))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .child("Esc"),
        )
}

fn nav_item(
    tab: Tab,
    active: Tab,
    t: &'static Translations,
    cx: &mut Context<FlareVpnApp>,
) -> impl IntoElement {
    let selected = tab == active;
    let color = if selected {
        colors::accent()
    } else {
        colors::TEXT_SECONDARY
    };

    button(("settings-tab", tab as u64))
        .debug_selector(|| format!("settings-tab-{tab:?}"))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .h(px(34.))
        .px(px(9.))
        .rounded(px(7.))
        .border_1()
        .border_color(rgba(if selected {
            colors::accent_alpha(0x40)
        } else {
            0x00000000
        }))
        .text_color(rgb(if selected {
            colors::accent()
        } else {
            colors::TEXT_PRIMARY
        }))
        .whitespace_nowrap()
        .aria_toggled(if selected {
            gpui::Toggled::True
        } else {
            gpui::Toggled::False
        })
        .when(selected, |row| {
            row.bg(gradient(
                110.,
                colors::accent_alpha(0x2e),
                colors::accent_alpha(0x12),
            ))
        })
        .when(!selected, |row| {
            row.hover(|style| style.bg(rgba(0xffffff0b)))
        })
        .on_click(cx.listener(move |app, _, window, cx| {
            app.home_focus.focus(window, cx);
            app.set_tab(tab, cx);
        }))
        .child(svg().path(tab.icon()).size(px(15.)).text_color(rgb(color)))
        .child(tab.label(t))
}
