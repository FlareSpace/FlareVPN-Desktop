use std::time::Duration;

use gpui::{
    div, ease_out_quint, prelude::*, px, rgb, rgba, svg, Animation, AnimationExt as _, AnyElement,
    Context, CursorStyle, FontWeight, MouseButton, SharedString,
};

use super::obsidian::{button, glyph, gradient, shadow};
use super::ui;
use crate::app::{FlareVpnApp, HomeDialog, SettingsMenuId, SplitTab, TunnelMode};
use crate::processes::ProcessInfo;
use crate::theme as colors;
use crate::updater::{self, UpdateStatus};

pub fn render(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let basic = t.basic_tab;
    let enabled = app.settings.split_tunneling_enabled;
    let proxy_mode = app.tunnel_mode == TunnelMode::Proxy;

    let toggle = ui::toggle_row(
        app,
        basic.split_title,
        Some(basic.split_desc),
        "split_tunneling_enabled",
        cx,
    );
    let mut details = Vec::new();
    if proxy_mode {
        details.push(info_notice(basic.split_proxy_notice));
        details.push(ui::divider());
    }

    details.push(split_entries_row(app, cx));

    let mut connection_rows = vec![
        ui::toggle_row(
            app,
            basic.autostart_title,
            Some(basic.autostart_desc),
            "autostart",
            cx,
        ),
        ui::toggle_row(
            app,
            basic.auto_connect_title,
            Some(basic.auto_connect_desc),
            "auto_connect",
            cx,
        ),
        ui::toggle_row(
            app,
            basic.auto_reconnect_title,
            Some(basic.auto_reconnect_desc),
            "auto_reconnect",
            cx,
        ),
        ui::toggle_row(
            app,
            basic.kill_switch_title,
            Some(basic.kill_switch_desc),
            "kill_switch",
            cx,
        ),
    ];
    if app.settings.kill_switch && proxy_mode {
        connection_rows.push(info_notice(basic.kill_switch_proxy_notice));
    }
    connection_rows.push(ui::toggle_row(
        app,
        basic.close_to_tray_title,
        Some(basic.close_to_tray_desc),
        "close_to_tray",
        cx,
    ));
    connection_rows.push(ui::toggle_row(
        app,
        basic.expand_subscriptions_title,
        Some(basic.expand_subscriptions_desc),
        "expand_subscriptions_on_start",
        cx,
    ));

    ui::settings_page(
        app.settings_scroll.clone(),
        t.basic,
        vec![
            ui::section(
                "",
                vec![
                    toggle,
                    ui::collapsible(
                        "basic-split",
                        app.expand_gen("basic-split"),
                        app.expand_animating("basic-split"),
                        enabled,
                        details,
                    ),
                ],
                None,
            ),
            updates_section(app, cx),
            ui::section(
                basic.bindings_title,
                vec![
                    ui::dropdown_row(
                        app,
                        basic.binding_ping_title,
                        Some(basic.binding_ping_desc),
                        SettingsMenuId::PingModifier,
                        cx,
                    ),
                    ui::dropdown_row(
                        app,
                        basic.binding_chain_title,
                        Some(basic.binding_chain_desc),
                        SettingsMenuId::ChainModifier,
                        cx,
                    ),
                ],
                None,
            ),
            ui::section(basic.connection_title, connection_rows, None),
            logging_section(app, cx),
        ],
    )
}

fn updates_section(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let u = app.strings().updates;
    let enabled = app.settings.auto_check_updates;
    let busy = matches!(app.update_status, UpdateStatus::Checking);
    let version = updater::current_version();

    let status_text = match &app.update_status {
        UpdateStatus::Idle => format!("v{version}"),
        UpdateStatus::Checking => format!("v{version} · {}", u.checking),
        UpdateStatus::UpToDate => format!("v{version} · {}", u.up_to_date),
        UpdateStatus::Available(release) => {
            format!("v{version} · {} {}", u.found_toast, release.version)
        }
        UpdateStatus::Downloading {
            downloaded, total, ..
        } => {
            let pct = if *total > 0 {
                (*downloaded as f32 / *total as f32 * 100.).round().clamp(0., 100.) as u32
            } else {
                0
            };
            format!("v{version} · {} {pct}%", u.downloading_label)
        }
        UpdateStatus::Verifying { .. } => format!("v{version} · {}", u.verifying_label),
        UpdateStatus::ReadyToInstall { .. } => format!("v{version} · {}", u.ready_label),
        UpdateStatus::Installing { .. } => format!("v{version} · {}", u.installing_label),
        UpdateStatus::Error(err) => format!("v{version} · {err}"),
    };

    let check_button = button("check-updates-button")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(6.0))
        .rounded(px(7.0))
        .bg(rgb(if app.update_status.show_footer_badge() {
            colors::accent()
        } else {
            colors::BG_BUTTON
        }))
        .border_1()
        .border_color(if app.update_status.show_footer_badge() {
            gpui::Hsla::from(rgb(colors::accent()))
        } else {
            colors::BORDER
        })
        .text_size(px(12.0))
        .font_weight(if app.update_status.show_footer_badge() {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(rgb(if app.update_status.show_footer_badge() {
            0x29201c
        } else {
            colors::TEXT_PRIMARY
        }))
        .cursor(if busy {
            CursorStyle::Arrow
        } else {
            CursorStyle::PointingHand
        })
        .when(busy, |el| el.opacity(0.65))
        .when(!busy, |el| {
            let open_dialog = app.update_status.show_footer_badge();
            el.hover(move |style| {
                if open_dialog {
                    style.opacity(0.9)
                } else {
                    style.bg(rgb(colors::BG_BUTTON_HOVER))
                }
            })
            .on_click(cx.listener(move |app, _, window, cx| {
                if app.update_status.show_footer_badge() {
                    app.open_home_dialog(HomeDialog::Update, window, cx);
                } else {
                    app.check_for_updates(true, cx);
                }
            }))
        })
        .child(if app.update_status.show_footer_badge() {
            u.install_now
        } else if busy {
            u.checking
        } else {
            u.check_now
        });

    let rows = vec![
        ui::toggle_row(
            app,
            u.check_title,
            Some(u.check_desc),
            "auto_check_updates",
            cx,
        ),
        ui::collapsible(
            "basic-updates",
            app.expand_gen("basic-updates"),
            app.expand_animating("basic-updates"),
            enabled,
            vec![
                ui::divider(),
                ui::dropdown_row(
                    app,
                    u.frequency_title,
                    Some(u.frequency_desc),
                    SettingsMenuId::UpdateCheckFrequency,
                    cx,
                ),
            ],
        ),
        ui::divider(),
        ui::toggle_row(
            app,
            u.auto_download_title,
            Some(u.auto_download_desc),
            "auto_download_updates",
            cx,
        ),
        ui::divider(),
        ui::toggle_row(
            app,
            u.auto_install_title,
            Some(u.auto_install_desc),
            "auto_install_updates",
            cx,
        ),
        ui::divider(),
        ui::row(u.current_version, Some(&status_text), check_button),
    ];

    ui::section(u.section_title, rows, None)
}

fn info_notice(text: &'static str) -> AnyElement {
    div()
        .px(px(16.0))
        .py(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .py(px(9.0))
                .rounded(px(8.0))
                .bg(rgba(colors::accent_alpha(0x12)))
                .border_1()
                .border_color(rgba(colors::accent_alpha(0x33)))
                .text_size(px(12.0))
                .line_height(px(16.0))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .child(glyph("info", 15.0, colors::accent()))
                .child(text),
        )
        .into_any_element()
}

fn logging_section(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let basic = app.strings().basic_tab;
    let enabled = app.settings.core_log_enabled;
    let rows = vec![
        ui::toggle_row(
            app,
            basic.core_log_title,
            Some(basic.core_log_desc),
            "core_log_enabled",
            cx,
        ),
        ui::collapsible(
            "basic-logging",
            app.expand_gen("basic-logging"),
            app.expand_animating("basic-logging"),
            enabled,
            vec![
                ui::divider(),
                ui::dropdown_row(
                    app,
                    basic.core_log_level_title,
                    None,
                    SettingsMenuId::CoreLogLevel,
                    cx,
                ),
                ui::divider(),
                journal_row(app, cx),
            ],
        ),
    ];
    ui::section(basic.logging_title, rows, None)
}

fn journal_row(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let control = button("open-journal-settings")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(7.0))
        .bg(rgb(colors::BG_BUTTON))
        .border_1()
        .border_color(colors::BORDER)
        .text_size(px(12.0))
        .text_color(rgb(colors::TEXT_PRIMARY))
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.bg(rgb(colors::BG_BUTTON_HOVER)))
        .on_click(
            cx.listener(|app, _, window, cx| app.open_home_dialog(HomeDialog::Journal, window, cx)),
        )
        .child(t.basic_tab.open_journal);
    ui::row(t.home.journal, None, control)
}

fn split_entries_row(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let basic = app.strings().basic_tab;
    let apps = app.settings.split_tunneling_apps.len();
    let domains = app.settings.split_tunneling_domains.len();
    let apps_mode = mode_label(&app.settings.split_tunneling_apps_mode, basic);
    let domains_mode = mode_label(&app.settings.split_tunneling_domains_mode, basic);
    let summary = format!(
        "{}: {} ({}) · {}: {} ({})",
        basic.applications, apps_mode, apps, basic.domains, domains_mode, domains
    );

    let control = button("split-edit")
        .debug_selector(|| "split-edit".into())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(6.0))
        .rounded(px(7.0))
        .bg(rgb(colors::BG_BUTTON))
        .border_1()
        .border_color(colors::BORDER)
        .text_size(px(12.0))
        .text_color(rgb(colors::TEXT_PRIMARY))
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.bg(rgb(colors::BG_BUTTON_HOVER)))
        .on_click(
            cx.listener(|app, _, window, cx| app.open_split_dialog(SplitTab::Apps, window, cx)),
        )
        .child(basic.change)
        .child(svg().path("obsidian/chev.svg").size(px(12.0)));

    ui::row(basic.entries, Some(summary.as_str()), control)
}

fn mode_label(mode: &str, basic: crate::i18n::BasicStrings) -> &'static str {
    if mode == "blacklist" {
        basic.mode_blacklist
    } else {
        basic.mode_whitelist
    }
}

pub fn dialog(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> Option<AnyElement> {
    let dialog = app.split_dialog.as_ref()?;
    let t = app.strings();
    let basic = t.basic_tab;
    let tab = dialog.tab;
    let mode = match tab {
        SplitTab::Apps => dialog.apps_mode.clone(),
        SplitTab::Domains => dialog.domains_mode.clone(),
    };
    let apps_count = dialog.apps.len();
    let domains_count = dialog.domains.len();
    let apps_active = tab == SplitTab::Apps;

    let indicator_target = if apps_active { 0.0 } else { 0.5 };
    let indicator = div()
        .absolute()
        .top(px(0.0))
        .left(gpui::relative(indicator_target))
        .w(gpui::relative(0.5))
        .h_full()
        .rounded(px(7.0))
        .bg(gradient(
            120.0,
            colors::accent_alpha(0x33),
            colors::accent_alpha(0x18),
        ))
        .border_1()
        .border_color(rgba(colors::accent_alpha(0x44)));
    let indicator = if app.split_tab_indicator_gen > 0 {
        let from = if apps_active { 0.5 } else { 0.0 };
        indicator
            .with_animation(
                SharedString::from(format!(
                    "split-tab-indicator-{}-{}",
                    app.split_tab_indicator_gen, apps_active as u64
                )),
                Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()),
                move |element, delta| {
                    element.left(gpui::relative(from + (indicator_target - from) * delta))
                },
            )
            .into_any_element()
    } else {
        indicator.into_any_element()
    };

    let tabs = div()
        .p(px(4.0))
        .rounded(px(10.0))
        .bg(rgb(colors::BG_PRIMARY))
        .border_1()
        .border_color(colors::BORDER)
        .child(
            div()
                .relative()
                .flex()
                .items_center()
                .h(px(32.0))
                .child(indicator)
                .child(dialog_tab(
                    app,
                    SplitTab::Apps,
                    basic.applications,
                    apps_count,
                    cx,
                ))
                .child(dialog_tab(
                    app,
                    SplitTab::Domains,
                    basic.domains,
                    domains_count,
                    cx,
                )),
        );

    let body: AnyElement = match tab {
        SplitTab::Apps => apps_body(app, cx),
        SplitTab::Domains => domains_body(app, cx),
    };
    let body = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .child(body)
        .with_animation(
            SharedString::from(format!("split-dialog-body-{}", app.split_tab_gen)),
            Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
            |element, delta| element.opacity(delta).top(px(6.0 * (1.0 - delta))),
        );

    let panel = div()
        .id("split-dialog")
        .role(gpui::Role::Dialog)
        .aria_label(basic.split_title)
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(520.0))
        .h(px(560.0))
        .max_h(gpui::relative(0.94))
        .p(px(18.0))
        .gap(px(14.0))
        .rounded(px(14.0))
        .border_1()
        .border_color(rgb(0x555059))
        .bg(rgb(0x242228))
        .shadow(vec![shadow(24.0, 70.0, 0.0, 0x00000088)])
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(32.0))
                        .rounded(px(9.0))
                        .bg(gradient(140.0, 0x3b2e2aff, 0x2b2429ff))
                        .border_1()
                        .border_color(rgba(colors::accent_alpha(0x33)))
                        .child(
                            svg()
                                .path("icons/basic.svg")
                                .size(px(17.0))
                                .text_color(rgb(colors::accent())),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(17.0))
                                .line_height(px(21.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(colors::TEXT_PRIMARY))
                                .child(basic.split_title),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .line_height(px(15.0))
                                .text_color(rgb(colors::TEXT_SECONDARY))
                                .child(basic.split_desc),
                        ),
                )
                .child(div().flex_1())
                .child(
                    button("split-dialog-close")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.0))
                        .rounded(px(7.0))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .cursor(CursorStyle::PointingHand)
                        .hover(|style| style.bg(rgba(0xffffff10)))
                        .on_click(
                            cx.listener(|app, _, window, cx| app.close_split_dialog(window, cx)),
                        )
                        .child(svg().path("icons/close.svg").size(px(14.0))),
                ),
        )
        .child(tabs)
        .child(body)
        .child(mode_block(app, tab, &mode, cx))
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .child(
                    dialog_button("split-dialog-cancel", t.home.cancel, false).on_click(
                        cx.listener(|app, _, window, cx| app.close_split_dialog(window, cx)),
                    ),
                )
                .child(
                    dialog_button("split-dialog-save", t.home.save, true)
                        .debug_selector(|| "split-dialog-save".into())
                        .on_click(
                            cx.listener(|app, _, window, cx| app.save_split_dialog(window, cx)),
                        ),
                ),
        )
        .with_animation(
            SharedString::from(format!("split-dialog-panel-{}", app.split_dialog_gen)),
            Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()),
            |element, delta| element.opacity(delta).mt(px(14.0 * (1.0 - delta))),
        );

    Some(
        div()
            .id("split-dialog-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.0))
            .bg(rgba(0x050507b0))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _, window, cx| app.close_split_dialog(window, cx)),
            )
            .child(panel)
            .into_any_element(),
    )
}

fn dialog_tab(
    app: &FlareVpnApp,
    tab: SplitTab,
    label: &'static str,
    count: usize,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let active = app
        .split_dialog
        .as_ref()
        .is_some_and(|dialog| dialog.tab == tab);
    button(("split-dialog-tab", tab as u64))
        .debug_selector(move || format!("split-tab-{tab:?}"))
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(7.0))
        .h_full()
        .rounded(px(7.0))
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .cursor(CursorStyle::PointingHand)
        .when(active, |element| {
            element.text_color(rgb(colors::TEXT_PRIMARY))
        })
        .when(!active, |element| {
            element
                .text_color(rgb(colors::TEXT_SECONDARY))
                .hover(|style| style.bg(rgba(0xffffff09)))
        })
        .on_click(cx.listener(move |app, _, window, cx| app.set_split_tab(tab, window, cx)))
        .child(label)
        .child(
            div()
                .px(px(5.0))
                .py(px(1.0))
                .rounded(px(5.0))
                .bg(rgba(0xffffff12))
                .text_size(px(10.5))
                .line_height(px(13.0))
                .text_color(rgb(if active {
                    colors::accent()
                } else {
                    colors::TEXT_SECONDARY
                }))
                .child(count.to_string()),
        )
        .into_any_element()
}

fn apps_body(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let basic = t.basic_tab;
    let picker = app
        .split_dialog
        .as_ref()
        .is_some_and(|dialog| dialog.picker);

    if picker {
        let query = app
            .input("split_search")
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let processes = app
            .split_processes
            .iter()
            .filter(|process| {
                query.is_empty()
                    || process.name.to_ascii_lowercase().contains(&query)
                    || process
                        .display_name
                        .as_deref()
                        .is_some_and(|name| name.to_ascii_lowercase().contains(&query))
            })
            .cloned()
            .collect::<Vec<_>>();
        let selected = app
            .split_dialog
            .as_ref()
            .map(|dialog| dialog.apps.clone())
            .unwrap_or_default();

        return div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .h_full()
            .min_h(px(0.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w(px(0.0))
                            .items_center()
                            .gap(px(7.0))
                            .h(px(34.0))
                            .px(px(10.0))
                            .rounded(px(8.0))
                            .bg(rgb(colors::BG_PRIMARY))
                            .border_1()
                            .border_color(colors::BORDER)
                            .child(
                                svg()
                                    .path("obsidian/search.svg")
                                    .size(px(14.0))
                                    .text_color(rgb(colors::TEXT_SECONDARY)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .text_size(px(13.0))
                                    .child(app.input("split_search").clone()),
                            ),
                    )
                    .child(
                        icon_action("split-refresh", "obsidian/refresh.svg")
                            .aria_label(basic.refresh)
                            .on_click(cx.listener(|app, _, _, cx| app.refresh_split_processes(cx))),
                    )
                    .child(
                        icon_action("split-picker-back", "icons/arrow-left.svg").on_click(
                            cx.listener(|app, _, window, cx| {
                                app.set_split_picker(false, window, cx)
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .id("split-process-list")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .gap(px(3.0))
                    .when(processes.is_empty(), |list| {
                        list.child(empty_state(basic.no_processes))
                    })
                    .children(processes.into_iter().enumerate().map(|(index, process)| {
                        let is_selected = selected
                            .iter()
                            .any(|app| app.eq_ignore_ascii_case(&process.name));
                        process_row(index, process, is_selected, cx)
                    })),
            )
            .into_any_element();
    }

    let state = app.input("split_app_input");
    let focused = app.input_focused(state);
    let apps = app
        .split_dialog
        .as_ref()
        .map(|dialog| dialog.apps.clone())
        .unwrap_or_default();

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .h_full()
        .min_h(px(0.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(ui::input_frame("split_app_input", state, focused, 380.0))
                .child(
                    small_action("split-add-app", t.home.add).on_click(cx.listener(
                        |app, _, window, cx| {
                            app.add_split_from_input("split_app_input", window, cx)
                        },
                    )),
                ),
        )
        .child(hint(basic.app_hint))
        .child(
            div()
                .id("split-app-list")
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .gap(px(4.0))
                .when(apps.is_empty(), |list| {
                    list.child(empty_state(basic.empty_apps))
                })
                .children(apps.into_iter().map(|app_name| {
                    let label = app_name.clone();
                    selected_row(
                        "split-remove-app",
                        &label,
                        None,
                        "icons/close.svg",
                        cx,
                        move |app, _, _, cx| app.remove_split_app(&app_name, cx),
                    )
                })),
        )
        .child(
            small_action("split-open-picker", basic.running_apps)
                .on_click(cx.listener(|app, _, window, cx| app.set_split_picker(true, window, cx))),
        )
        .into_any_element()
}

fn domains_body(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let basic = t.basic_tab;
    let state = app.input("split_domain_input");
    let focused = app.input_focused(state);
    let domains = app
        .split_dialog
        .as_ref()
        .map(|dialog| dialog.domains.clone())
        .unwrap_or_default();

    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .h_full()
        .min_h(px(0.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(ui::input_frame("split_domain_input", state, focused, 380.0))
                .child(
                    small_action("split-add-domain", t.home.add).on_click(cx.listener(
                        |app, _, window, cx| {
                            app.add_split_from_input("split_domain_input", window, cx)
                        },
                    )),
                ),
        )
        .child(hint(basic.domain_hint))
        .child(
            div()
                .id("split-domain-list")
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .gap(px(4.0))
                .when(domains.is_empty(), |list| {
                    list.child(empty_state(basic.empty_domains))
                })
                .children(domains.into_iter().map(|domain| {
                    let label = domain.clone();
                    selected_row(
                        "split-remove-domain",
                        &label,
                        None,
                        "icons/close.svg",
                        cx,
                        move |app, _, _, cx| app.remove_split_domain(&domain, cx),
                    )
                })),
        )
        .into_any_element()
}

fn process_row(
    index: usize,
    process: ProcessInfo,
    selected: bool,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let name = process.name.clone();
    let label = process
        .display_name
        .clone()
        .filter(|display| !display.eq_ignore_ascii_case(&process.name));

    button(SharedString::from(format!("split-process-{index}")))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .w_full()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(8.0))
        .cursor(CursorStyle::PointingHand)
        .when(selected, |element| {
            element
                .bg(gpui::rgba(colors::accent_alpha(0x18)))
                .border_1()
                .border_color(rgba(colors::accent_alpha(0x33)))
        })
        .when(!selected, |element| {
            element
                .border_1()
                .border_color(gpui::transparent_black())
                .hover(|style| style.bg(rgba(0xffffff09)))
        })
        .on_click(cx.listener(move |app, _, _, cx| app.toggle_split_process(&name, cx)))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .line_height(px(16.0))
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .truncate()
                        .child(label.unwrap_or_else(|| process.name.clone())),
                )
                .when(process.display_name.is_some(), |element| {
                    element.child(
                        div()
                            .text_size(px(10.5))
                            .line_height(px(13.0))
                            .text_color(rgb(colors::TEXT_SECONDARY))
                            .truncate()
                            .child(process.name.clone()),
                    )
                }),
        )
        .child(if selected {
            svg()
                .path("icons/check.svg")
                .size(px(15.0))
                .text_color(rgb(colors::accent()))
                .into_any_element()
        } else {
            glyph("plus", 15.0, colors::TEXT_SECONDARY).into_any_element()
        })
        .into_any_element()
}

fn selected_row(
    id: &'static str,
    label: &str,
    sub_label: Option<&str>,
    icon: &'static str,
    cx: &mut Context<FlareVpnApp>,
    on_remove: impl Fn(&mut FlareVpnApp, &gpui::ClickEvent, &mut gpui::Window, &mut Context<FlareVpnApp>)
        + 'static,
) -> AnyElement {
    let animation_key = SharedString::from(format!("{id}-{label}"));
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(10.0))
        .px(px(10.0))
        .py(px(7.0))
        .rounded(px(8.0))
        .bg(rgba(0xffffff07))
        .border_1()
        .border_color(colors::BORDER)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.0))
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .line_height(px(16.0))
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .truncate()
                        .child(label.to_string()),
                )
                .when_some(sub_label, |element, sub_label| {
                    element.child(
                        div()
                            .text_size(px(10.5))
                            .line_height(px(13.0))
                            .text_color(rgb(colors::TEXT_SECONDARY))
                            .child(sub_label.to_string()),
                    )
                }),
        )
        .child(
            button(SharedString::from(format!("{id}-{label}")))
                .flex()
                .items_center()
                .justify_center()
                .size(px(24.0))
                .rounded(px(6.0))
                .cursor(CursorStyle::PointingHand)
                .hover(|style| style.bg(rgba(0xd97f7626)))
                .on_click(cx.listener(on_remove))
                .child(
                    svg()
                        .path(icon)
                        .size(px(13.0))
                        .text_color(rgb(colors::TEXT_SECONDARY)),
                ),
        )
        .with_animation(
            animation_key,
            Animation::new(Duration::from_millis(160)).with_easing(ease_out_quint()),
            |element, delta| element.opacity(delta).left(px(8.0 * (1.0 - delta))),
        )
        .into_any_element()
}

fn mode_block(
    app: &mut FlareVpnApp,
    tab: SplitTab,
    mode: &str,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let t = app.strings();
    let basic = t.basic_tab;
    let whitelist = mode == "whitelist";
    let gen = match tab {
        SplitTab::Apps => app.split_apps_mode_gen,
        SplitTab::Domains => app.split_domains_mode_gen,
    };
    let target = if whitelist { 0.0 } else { 0.5 };
    let indicator = div()
        .absolute()
        .top(px(0.0))
        .left(gpui::relative(target))
        .w(gpui::relative(0.5))
        .h_full()
        .rounded(px(8.0))
        .bg(gradient(
            120.0,
            colors::accent_alpha(0x33),
            colors::accent_alpha(0x18),
        ))
        .border_1()
        .border_color(rgba(colors::accent_alpha(0x44)));
    let indicator = if gen > 0 {
        let from = if whitelist { 0.5 } else { 0.0 };
        indicator
            .with_animation(
                SharedString::from(format!("split-mode-indicator-{gen}-{}", whitelist as u64)),
                Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()),
                move |element, delta| element.left(gpui::relative(from + (target - from) * delta)),
            )
            .into_any_element()
    } else {
        indicator.into_any_element()
    };
    let description = if whitelist {
        basic.mode_whitelist_desc
    } else {
        basic.mode_blacklist_desc
    };

    div()
        .flex()
        .flex_col()
        .gap(px(7.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(basic.mode),
                )
                .child(
                    div()
                        .relative()
                        .flex()
                        .w(px(300.0))
                        .max_w_full()
                        .h(px(34.0))
                        .rounded(px(9.0))
                        .bg(rgb(colors::BG_PRIMARY))
                        .border_1()
                        .border_color(colors::BORDER)
                        .child(indicator)
                        .child(mode_option(
                            tab,
                            basic.mode_whitelist,
                            whitelist,
                            "whitelist",
                            cx,
                        ))
                        .child(mode_option(
                            tab,
                            basic.mode_blacklist,
                            !whitelist,
                            "blacklist",
                            cx,
                        )),
                ),
        )
        .child(
            div()
                .text_size(px(11.5))
                .line_height(px(15.0))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .child(description),
        )
        .into_any_element()
}

fn mode_option(
    tab: SplitTab,
    label: &'static str,
    active: bool,
    mode: &'static str,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    button(SharedString::from(format!("split-mode-{mode}")))
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .h_full()
        .rounded(px(8.0))
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor(CursorStyle::PointingHand)
        .when(active, |element| {
            element.text_color(rgb(colors::TEXT_PRIMARY))
        })
        .when(!active, |element| {
            element
                .text_color(rgb(colors::TEXT_SECONDARY))
                .hover(|style| style.text_color(rgb(colors::TEXT_PRIMARY)))
        })
        .on_click(cx.listener(move |app, _, _, cx| app.set_split_mode(tab, mode, cx)))
        .child(label)
        .into_any_element()
}

fn icon_action(id: &'static str, icon: &'static str) -> gpui::Stateful<gpui::Div> {
    button(id)
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .size(px(34.0))
        .rounded(px(8.0))
        .bg(rgb(colors::BG_BUTTON))
        .border_1()
        .border_color(colors::BORDER)
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.bg(rgb(colors::BG_BUTTON_HOVER)))
        .child(
            svg()
                .path(icon)
                .size(px(14.0))
                .text_color(rgb(colors::TEXT_PRIMARY)),
        )
}

fn small_action(id: &'static str, label: &'static str) -> gpui::Stateful<gpui::Div> {
    button(id)
        .flex()
        .items_center()
        .justify_center()
        .flex_none()
        .h(px(34.0))
        .px(px(12.0))
        .rounded(px(8.0))
        .bg(rgb(colors::BG_BUTTON))
        .border_1()
        .border_color(colors::BORDER)
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(colors::TEXT_PRIMARY))
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.bg(rgb(colors::BG_BUTTON_HOVER)))
        .child(label)
}

fn dialog_button(
    id: &'static str,
    label: &'static str,
    primary: bool,
) -> gpui::Stateful<gpui::Div> {
    button(id)
        .px(px(14.0))
        .py(px(8.0))
        .rounded(px(7.0))
        .border_1()
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor(CursorStyle::PointingHand)
        .when(primary, |element| {
            element
                .bg(rgb(colors::accent()))
                .border_color(rgb(colors::accent()))
                .text_color(rgb(0x29201c))
                .hover(|style| style.bg(rgb(colors::accent())))
        })
        .when(!primary, |element| {
            element
                .border_color(rgba(0xffffff18))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .hover(|style| style.bg(rgba(0xffffff0a)))
        })
        .child(label)
}

fn hint(text: &'static str) -> AnyElement {
    div()
        .text_size(px(11.0))
        .line_height(px(14.5))
        .text_color(rgb(colors::TEXT_SECONDARY))
        .opacity(0.9)
        .child(text)
        .into_any_element()
}

fn empty_state(label: &'static str) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .py(px(22.0))
        .text_size(px(12.0))
        .text_color(rgb(colors::TEXT_SECONDARY))
        .opacity(0.8)
        .child(label)
        .into_any_element()
}
