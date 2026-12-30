use std::time::{Duration, Instant};

use gpui::{
    div, ease_out_quint, img, prelude::*, px, rgb, rgba, svg, Animation, AnimationExt as _,
    AnyElement, Context, FontWeight, MouseButton, Pixels, SharedString, Window,
};

use crate::app::{FlareVpnApp, HomeDialog, HomeMenu, JournalTab, TunnelMode, VpnStatus};
use crate::journal::{parse_line, LogEntry, LogLevel};
use crate::model::Subscription;
use crate::theme as colors;
use crate::updater::{self, UpdateStatus};

use super::obsidian::{
    button, glyph, gradient, icon_button, menu, menu_row, menu_row_colored, progress_ring, shadow,
};

pub fn menus(
    app: &FlareVpnApp,
    side_width: f32,
    sidebar_top: Pixels,
    window: &Window,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    if let Some(menu) = profile_menu(app, window, cx) {
        return menu;
    }
    let t = app.strings();
    let home = &t.home;
    if let Some(sub_menu) = app.visible_sub_menu() {
        if let Some(sub) = app
            .subscriptions
            .iter()
            .find(|sub| sub.id == sub_menu.subscription_id)
        {
            let open = app.sub_menu.is_some();
            let progress = if cx.reduce_motion() {
                if open {
                    1.
                } else {
                    0.
                }
            } else {
                app.sub_menu_progress(Instant::now())
            };
            if open || progress > 0. {
                if progress < 1. {
                    window.request_animation_frame();
                }
                let rows = if sub.is_virtual() { 1. } else { 2. };
                let width = 185.;
                let height = 10. + rows * 34.;
                let reveal = progress * progress * (3. - 2. * progress);
                let edit_id = sub.id.clone();
                let delete_id = sub.id.clone();
                return div()
                    .absolute()
                    .left(sub_menu.origin.x)
                    .top(sub_menu.origin.y)
                    .w(px(64. + (width - 64.) * reveal))
                    .h(px(height * reveal))
                    .opacity(reveal)
                    .when(progress < 1., |clip| clip.overflow_hidden())
                    .child(
                        menu(width)
                            .occlude()
                            .left_0()
                            .top_0()
                            .when(!sub.is_virtual(), |panel| {
                                panel.child(
                                    menu_row("edit-subscription", "edit", home.edit).on_click(
                                        cx.listener(move |app, _, window, cx| {
                                            app.open_home_dialog(
                                                HomeDialog::Edit(edit_id.clone()),
                                                window,
                                                cx,
                                            );
                                        }),
                                    ),
                                )
                            })
                            .child(
                                menu_row("delete-subscription", "close", t.delete)
                                    .text_color(rgb(0xd97f76))
                                    .on_click(cx.listener(move |app, _, _, cx| {
                                        app.close_sub_menu(cx);
                                        app.delete_subscription(delete_id.clone(), cx);
                                    })),
                            ),
                    )
                    .into_any_element();
            }
        }
    }

    let open = app.home_menu == Some(HomeMenu::Add);
    let width = 185.;
    let panel = menu(width)
        .when(open, |panel| panel.occlude())
        .child(
            menu_row("import-clipboard", "clipboard", t.clipboard_button)
                .tab_stop(open)
                .when(open, |row| {
                    row.on_click(cx.listener(|app, _, _, cx| {
                        app.close_home_menus(cx);
                        app.import_from_clipboard(cx);
                    }))
                }),
        )
        .child(
            menu_row("import-manual", "edit", home.manual)
                .tab_stop(open)
                .when(open, |row| {
                    row.on_click(cx.listener(|app, _, window, cx| {
                        app.open_home_dialog(HomeDialog::Import, window, cx);
                    }))
                }),
        );
    div()
        .absolute()
        .top(if sidebar_top > px(0.) {
            sidebar_top + px(89.)
        } else {
            px(95.)
        })
        .left(px(side_width - 200.))
        .w(px(width))
        .children(reveal_menu(
            app,
            HomeMenu::Add,
            (width, 80.),
            panel,
            window,
            cx,
        ))
        .into_any_element()
}

fn profile_menu(
    app: &FlareVpnApp,
    window: &Window,
    cx: &mut Context<FlareVpnApp>,
) -> Option<AnyElement> {
    let state = app.visible_profile_menu()?;
    let profile = app.find_profile(&state.profile_id)?;
    let open = app.profile_menu.is_some();
    let progress = if cx.reduce_motion() {
        if open {
            1.
        } else {
            0.
        }
    } else {
        app.profile_menu_progress(Instant::now())
    };
    if !open && progress == 0. {
        return None;
    }
    if progress < 1. {
        window.request_animation_frame();
    }

    let t = app.strings();
    let width = 185.;
    let height = 10. + 3. * 34.;
    let reveal = progress * progress * (3. - 2. * progress);
    let profile_id = profile.id.clone();
    let edit_id = profile.id.clone();
    let qr_id = profile.id.clone();
    Some(
        div()
            .id("profile-menu")
            .absolute()
            .left(state.origin.x)
            .top(state.origin.y)
            .aria_label(t.home.profile_menu)
            .w(px(64. + (width - 64.) * reveal))
            .h(px(height * reveal))
            .opacity(reveal)
            .when(progress < 1., |clip| clip.overflow_hidden())
            .child(
                menu(width)
                    .occlude()
                    .left_0()
                    .top_0()
                    .child(
                        menu_row("edit-profile", "edit", t.home.edit).on_click(cx.listener(
                            move |app, _, window, cx| {
                                app.open_profile_editor(&edit_id, window, cx);
                            },
                        )),
                    )
                    .child(menu_row("profile-link", "link", t.home.link).on_click(
                        cx.listener(move |app, _, _, cx| app.copy_profile_link(&profile_id, cx)),
                    ))
                    .child(
                        menu_row("profile-qr", "qr", t.home.qr_code).on_click(cx.listener(
                            move |app, _, window, cx| app.open_profile_qr(&qr_id, window, cx),
                        )),
                    ),
            )
            .into_any_element(),
    )
}

pub fn settings_menu(
    app: &FlareVpnApp,
    window: &Window,
    cx: &mut Context<FlareVpnApp>,
) -> Option<AnyElement> {
    let open = app.home_menu == Some(HomeMenu::App);
    let width = 185.;
    let t = app.strings();
    let mut panel = menu(width).when(open, |panel| panel.occlude());

    for (id, icon, label) in [
        ("open-settings", "settings", t.settings),
        ("open-journal", "log", t.home.journal),
        ("open-about", "info", t.about),
    ] {
        if id == "open-about" {
            panel = panel.child(div().h(px(1.)).bg(rgba(0xffffff10)).m(px(4.)));
        }
        panel = panel.child(menu_row(id, icon, label).tab_stop(open).when(open, |row| {
            row.on_click(cx.listener(move |app, _, window, cx| match id {
                "open-settings" => app.open_settings(None, window, cx),
                "open-journal" => app.open_home_dialog(HomeDialog::Journal, window, cx),
                "open-about" => app.open_home_dialog(HomeDialog::About, window, cx),
                _ => {}
            }))
        }));
    }

    reveal_menu(app, HomeMenu::App, (width, 123.), panel, window, cx)
}

pub fn mode_menu(
    app: &FlareVpnApp,
    window: &Window,
    cx: &mut Context<FlareVpnApp>,
) -> Option<AnyElement> {
    let open = app.home_menu == Some(HomeMenu::Mode);
    let width = 156.;
    let t = app.strings();
    let mut panel = menu(width).occlude();
    for (id, mode, label) in [
        ("tun", TunnelMode::Tun, t.mode_tun),
        ("proxy", TunnelMode::Proxy, t.mode_proxy),
        ("mixed", TunnelMode::Mixed, t.mode_mixed),
    ] {
        let active = mode == app.tunnel_mode;
        let icon_color = if active { colors::accent() } else { 0xa9a2ab };
        panel = panel.child(
            menu_row_colored(id, mode.icon(), label, icon_color)
                .when(active, |row| row.text_color(rgb(colors::accent())))
                .when(open, |row| {
                    row.on_click(cx.listener(move |app, _, _, cx| app.set_tunnel_mode(mode, cx)))
                }),
        );
    }

    reveal_menu(app, HomeMenu::Mode, (width, 114.), panel, window, cx)
}

fn reveal_menu(
    app: &FlareVpnApp,
    menu: HomeMenu,
    (width, height): (f32, f32),
    panel: gpui::Div,
    window: &Window,
    cx: &Context<FlareVpnApp>,
) -> Option<AnyElement> {
    let open = app.home_menu == Some(menu);
    let progress = if cx.reduce_motion() {
        if open {
            1.
        } else {
            0.
        }
    } else {
        app.home_menu_progress(menu, Instant::now())
    };
    if !open && progress == 0. {
        return None;
    }
    let animating = progress < 1.;
    if animating {
        window.request_animation_frame();
    }

    let reveal = progress * progress * (3. - 2. * progress);
    Some(
        div()
            .absolute()
            .right_0()
            .when(menu == HomeMenu::Add, |clip| clip.top_0())
            .when(menu != HomeMenu::Add, |clip| {
                clip.bottom(gpui::relative(1.)).mb(px(5. * reveal))
            })
            .w(px(64. + (width - 64.) * reveal))
            .h(px(height * reveal))
            .opacity(reveal)
            .when(animating, |clip| clip.overflow_hidden())
            .child(
                panel
                    .right_0()
                    .when(menu == HomeMenu::Add, |panel| panel.top_0())
                    .when(menu != HomeMenu::Add, |panel| panel.bottom_0()),
            )
            .into_any_element(),
    )
}

pub fn dialog(
    app: &FlareVpnApp,
    window: &Window,
    cx: &mut Context<FlareVpnApp>,
) -> Option<AnyElement> {
    let dialog = app.home_dialog.as_ref()?;
    let progress = |value: f32| value * value * (3. - 2. * value);
    let reduce_motion = cx.reduce_motion();
    let enter = if reduce_motion {
        1.
    } else {
        progress(app.home_dialog_enter_progress())
    };
    let exit = if reduce_motion {
        f32::from(app.home_dialog_closing)
    } else {
        progress(app.home_dialog_exit_progress())
    };
    if !reduce_motion && (enter < 1. || (app.home_dialog_closing && exit < 1.)) {
        window.request_animation_frame();
    }
    let opacity = enter * (1. - exit);
    let t = app.strings();
    let home = &t.home;
    let title = match dialog {
        HomeDialog::Import => home.add_manually,
        HomeDialog::Edit(_) => home.edit,
        HomeDialog::QrCode(_) => home.qr_code,
        HomeDialog::About => t.about,
        HomeDialog::Journal => home.journal,
        HomeDialog::Update => t.updates.dialog_title,
    };

    let mut panel = div()
        .id("obsidian-dialog")
        .role(gpui::Role::Dialog)
        .aria_label(title)
        .relative()
        .top(px((1. - enter) * 10.))
        .w_full()
        .max_w(px(match dialog {
            HomeDialog::Journal => 560.,
            HomeDialog::Update => 430.,
            HomeDialog::QrCode(_) => 300.,
            _ => 370.,
        }))
        .p(px(20.))
        .flex()
        .flex_col()
        .rounded(px(12.))
        .border_1()
        .border_color(rgb(0x555059))
        .bg(rgb(0x242228))
        .shadow(vec![shadow(24., 70., 0., 0x00000088)])
        .occlude()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .mb(px(16.))
                .text_size(px(17.))
                .line_height(px(22.))
                .font_weight(FontWeight::SEMIBOLD)
                .when(matches!(dialog, HomeDialog::About), |title| {
                    title.child(img("icons/app.png").size(px(21.)).flex_none())
                })
                .when(matches!(dialog, HomeDialog::Update), |title| {
                    title.child(glyph("download", 18., colors::accent()))
                })
                .child(title)
                .when(matches!(dialog, HomeDialog::Journal), |row| {
                    row.child(div().flex_1())
                        .child(journal_tab_pill(app, cx))
                        .child(
                            div()
                                .ml(px(8.))
                                .flex()
                                .items_center()
                                .gap(px(2.))
                                .child(
                                    icon_button("journal-copy", home.journal_copy, 28., 28.)
                                        .child(glyph("copy", 15., colors::TEXT_SECONDARY))
                                        .on_click(
                                            cx.listener(|app, _, _, cx| app.copy_journal(cx)),
                                        ),
                                )
                                .child(
                                    icon_button("journal-clear", home.journal_clear, 28., 28.)
                                        .child(
                                            svg()
                                                .path("icons/trash.svg")
                                                .size(px(14.))
                                                .text_color(rgb(colors::TEXT_SECONDARY)),
                                        )
                                        .on_click(
                                            cx.listener(|app, _, _, cx| app.clear_journal(cx)),
                                        ),
                                ),
                        )
                }),
        );

    match dialog {
        HomeDialog::Import => {
            panel = panel.child(dialog_input(app, "dialog_source", home.source));
        }
        HomeDialog::Edit(id) => {
            panel = panel
                .child(dialog_input(app, "dialog_name", home.subscription_name))
                .child(dialog_input(app, "dialog_url", home.subscription_url));
            if let Some(sub) = app.subscriptions.iter().find(|sub| &sub.id == id) {
                panel = panel.when_some(support_links(app, sub, cx), |panel, links| {
                    panel.child(links)
                });
            }
        }
        HomeDialog::QrCode(id) => {
            panel = panel.child(
                div().flex().justify_center().child(
                    div()
                        .p(px(10.))
                        .rounded(px(14.))
                        .bg(rgb(0xffffff))
                        .when_some(app.qr_image(id), |frame, image| {
                            frame.child(img(image).size(px(220.)).flex_none())
                        }),
                ),
            );
        }
        HomeDialog::About => {
            panel = panel
                .child(
                    div()
                        .mb(px(9.))
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("Flare VPN {} Obsidian", env!("CARGO_PKG_VERSION"))),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(0xb5afb6))
                        .child(t.about_description),
                );
        }
        HomeDialog::Journal => {
            let entries = match app.journal_tab {
                JournalTab::App => app
                    .journal
                    .iter()
                    .map(|line| parse_line(line, LogLevel::Info))
                    .collect(),
                JournalTab::Core => app.core_log.entries(),
            };
            panel = panel.child(journal_list(entries, home.journal_empty));
        }
        HomeDialog::Update => {
            panel = panel.child(update_dialog_body(app, cx));
        }
    };

    let submit = match dialog {
        HomeDialog::Import => Some(home.add),
        HomeDialog::Edit(_) => Some(home.save),
        _ => None,
    };
    let close = if submit.is_some() {
        home.cancel
    } else {
        t.close
    };
    if matches!(dialog, HomeDialog::Update) {
        let u = t.updates;
        let can_install = matches!(
            app.update_status,
            UpdateStatus::Available(_)
                | UpdateStatus::ReadyToInstall { .. }
                | UpdateStatus::Error(_)
        );
        let installing = matches!(app.update_status, UpdateStatus::Installing { .. });
        let install_btn = dialog_button("update-install", u.install_now, true)
            .when(!can_install, |el| el.opacity(0.45).cursor(gpui::CursorStyle::Arrow))
            .when(can_install, |el| {
                el.on_click(cx.listener(|app, _, _, cx| app.start_update_install(cx)))
            });
        panel = panel.child(
            div()
                .mt(px(20.))
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    dialog_button("update-cancel", u.cancel, false)
                        .when(installing, |el| el.opacity(0.45).cursor(gpui::CursorStyle::Arrow))
                        .when(!installing, |el| {
                            el.on_click(cx.listener(|app, _, window, cx| {
                                app.cancel_update(window, cx);
                            }))
                        }),
                )
                .child(install_btn),
        );
    } else if matches!(dialog, HomeDialog::QrCode(_)) {
        panel = panel.child(
            dialog_button("dismiss-dialog", close, true)
                .mt(px(20.))
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(|app, _, window, cx| app.close_home_dialog(window, cx))),
        );
    } else {
        panel = panel.child(
            div()
                .mt(px(20.))
                .flex()
                .justify_end()
                .gap(px(8.))
                .child(
                    dialog_button("dismiss-dialog", close, submit.is_none()).on_click(
                        cx.listener(|app, _, window, cx| app.close_home_dialog(window, cx)),
                    ),
                )
                .when_some(submit, |actions, label| {
                    actions.child(dialog_button("submit-dialog", label, true).on_click(
                        cx.listener(|app, _, window, cx| app.submit_home_dialog(window, cx)),
                    ))
                }),
        );
    }

    Some(
        div()
            .id("dialog-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .px(px(16.))
            .bg(rgba(0x050507b0))
            .opacity(opacity)
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|app, _, window, cx| {
                    app.close_home_dialog(window, cx);
                }),
            )
            .child(panel.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()))
            .into_any_element(),
    )
}

fn update_dialog_body(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let u = app.strings().updates;
    let progress = app.update_status.progress();
    let percent = (progress * 100.).round().clamp(0., 100.) as u32;
    let release = app
        .update_status
        .release()
        .or(app.last_update_release.as_ref());

    let (status_line, size_line) = match &app.update_status {
        UpdateStatus::Available(rel) => (
            u.available_label.to_string(),
            if rel.asset_size > 0 {
                updater::format_bytes(rel.asset_size)
            } else {
                String::new()
            },
        ),
        UpdateStatus::Downloading {
            downloaded, total, ..
        } => (
            u.downloading_label.to_string(),
            if *total > 0 {
                format!(
                    "{} / {}",
                    updater::format_bytes(*downloaded),
                    updater::format_bytes(*total)
                )
            } else {
                updater::format_bytes(*downloaded)
            },
        ),
        UpdateStatus::Verifying { .. } => (u.verifying_label.to_string(), String::new()),
        UpdateStatus::ReadyToInstall { .. } => (u.ready_label.to_string(), String::new()),
        UpdateStatus::Installing { .. } => (u.installing_label.to_string(), String::new()),
        UpdateStatus::Error(err) => (err.clone(), String::new()),
        UpdateStatus::Checking => (u.checking.to_string(), String::new()),
        _ => (u.up_to_date.to_string(), String::new()),
    };

    let is_error = matches!(app.update_status, UpdateStatus::Error(_));
    let notes = release
        .map(|rel| rel.notes.trim())
        .filter(|notes| !notes.is_empty());
    let release_url = release.map(|rel| rel.html_url.clone());

    div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .when_some(release, |col, rel| {
            col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(6.))
                            .bg(rgba(0xffffff0d))
                            .text_color(rgb(colors::TEXT_SECONDARY))
                            .child(format!("v{}", updater::current_version())),
                    )
                    .child(div().text_color(rgb(colors::TEXT_SECONDARY)).child("→"))
                    .child(
                        div()
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(6.))
                            .bg(rgba(colors::accent_alpha(0x22)))
                            .border_1()
                            .border_color(rgba(colors::accent_alpha(0x45)))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(colors::accent()))
                            .child(format!("v{}", rel.version)),
                    ),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .p(px(12.))
                .rounded(px(9.))
                .bg(rgb(0x1a191f))
                .border_1()
                .border_color(if is_error {
                    rgba(0xff7b7244)
                } else {
                    rgba(0xffffff12)
                })
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(46.))
                        .child(
                            progress_ring(
                                progress,
                                46.,
                                3.5,
                                if is_error { 0xff7b72 } else { colors::accent() },
                            )
                            .size_full(),
                        )
                        .child(
                            div()
                                .absolute()
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(if is_error {
                                    0xff9a92
                                } else {
                                    colors::TEXT_PRIMARY
                                }))
                                .child(format!("{percent}%")),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap(px(6.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.))
                                .text_size(px(12.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.))
                                        .text_color(rgb(if is_error {
                                            0xffb4ae
                                        } else {
                                            colors::TEXT_PRIMARY
                                        }))
                                        .child(status_line),
                                )
                                .when(!size_line.is_empty(), |row| {
                                    row.child(
                                        div()
                                            .flex_none()
                                            .text_size(px(11.))
                                            .text_color(rgb(colors::TEXT_SECONDARY))
                                            .child(size_line),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(4.))
                                .rounded_full()
                                .bg(rgba(0xffffff14))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(progress))
                                        .rounded_full()
                                        .bg(rgb(if is_error { 0xff7b72 } else { colors::accent() })),
                                ),
                        ),
                ),
        )
        .when(app.status != VpnStatus::Disconnected, |col| {
            col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(10.))
                    .py(px(8.))
                    .rounded(px(7.))
                    .bg(rgba(colors::accent_alpha(0x12)))
                    .border_1()
                    .border_color(rgba(colors::accent_alpha(0x33)))
                    .text_size(px(11.5))
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(glyph("info", 14., colors::accent()))
                    .child(u.disconnect_notice),
            )
        })
        .when_some(notes, |col, notes| {
            col.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::TEXT_SECONDARY))
                            .child(u.changelog),
                    )
                    .child(
                        div()
                            .id("update-notes-scroll")
                            .max_h(px(140.))
                            .overflow_y_scroll()
                            .p(px(10.))
                            .rounded(px(8.))
                            .bg(rgb(0x17161a))
                            .border_1()
                            .border_color(rgba(0xffffff0f))
                            .text_size(px(11.5))
                            .line_height(px(16.5))
                            .text_color(rgb(0xc8c2ca))
                            .child(notes.to_string()),
                    ),
            )
        })
        .when_some(release_url, |col, url| {
            col.child(
                button("update-open-github")
                    .self_start()
                    .text_size(px(11.5))
                    .text_color(rgb(colors::accent()))
                    .hover(|style| style.opacity(0.8))
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
                    .child(u.open_github),
            )
        })
        .into_any_element()
}

fn support_links(
    app: &FlareVpnApp,
    sub: &Subscription,
    cx: &mut Context<FlareVpnApp>,
) -> Option<AnyElement> {
    let entries = [
        ("support-web", "chrome", sub.web_page_url.as_str()),
        ("support-telegram", "telegram", sub.support_url.as_str()),
    ]
    .into_iter()
    .filter(|(_, _, url)| !url.trim().is_empty())
    .collect::<Vec<_>>();
    if entries.is_empty() {
        return None;
    }

    let mut section = div()
        .mb(px(12.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .text_size(px(12.))
        .child(
            div()
                .text_color(rgb(0xb5afb6))
                .child(app.strings().home.support),
        );

    for (id, icon, url) in entries {
        let label = format_support_url(url);
        let target = label.clone();
        section = section.child(
            button(id)
                .flex()
                .items_center()
                .gap(px(12.))
                .h(px(38.))
                .px(px(12.))
                .rounded(px(6.))
                .border_1()
                .border_color(rgba(colors::accent_alpha(0x26)))
                .bg(rgba(colors::accent_alpha(0x0d)))
                .hover(|style| style.bg(rgba(colors::accent_alpha(0x1f))))
                .active(|style| style.bg(rgba(colors::accent_alpha(0x2b))))
                .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&target)))
                .child(glyph(icon, 18., 0xf2efeb))
                .child(div().flex_1().min_w(px(0.)).truncate().child(label)),
        );
    }

    Some(section.into_any_element())
}

fn format_support_url(url: &str) -> String {
    let url = url.trim();
    if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("tg://") {
        return url.to_string();
    }
    match url.strip_prefix('@') {
        Some(handle) => format!("tg://resolve?domain={handle}"),
        None => format!("https://{url}"),
    }
}

fn dialog_input(app: &FlareVpnApp, key: &'static str, label: &'static str) -> impl IntoElement {
    let input = app.input(key);
    div()
        .mb(px(12.))
        .flex()
        .flex_col()
        .gap(px(7.))
        .text_size(px(12.))
        .child(div().text_color(rgb(0xb5afb6)).child(label))
        .child(
            div()
                .flex()
                .items_center()
                .h(px(36.))
                .px(px(9.))
                .rounded(px(6.))
                .border_1()
                .bg(rgb(0x17161a))
                .border_color(rgba(if app.input_focused(input) {
                    colors::accent_alpha(0x5f)
                } else {
                    0xffffff17
                }))
                .child(div().flex_1().min_w(px(0.)).child(input.clone())),
        )
}

fn dialog_button(
    id: &'static str,
    label: &'static str,
    primary: bool,
) -> gpui::Stateful<gpui::Div> {
    button(id)
        .px(px(13.))
        .py(px(8.))
        .rounded(px(6.))
        .border_1()
        .text_size(px(12.))
        .cursor_pointer()
        .when(primary, |element| {
            element
                .bg(rgb(colors::accent()))
                .border_color(rgb(colors::accent()))
                .text_color(rgb(0x29201c))
                .font_weight(FontWeight::SEMIBOLD)
                .hover(|style| style.bg(rgb(colors::accent())))
        })
        .when(!primary, |element| {
            element
                .border_color(rgba(0xffffff18))
                .hover(|style| style.bg(rgba(0xffffff08)))
        })
        .child(label)
}

fn journal_tab_pill(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let core = app.journal_tab == JournalTab::Core;
    let target = if core { 0.5 } else { 0.0 };
    let from = if core { 0.0 } else { 0.5 };

    let indicator = div()
        .absolute()
        .top(px(0.))
        .left(gpui::relative(target))
        .w(gpui::relative(0.5))
        .h_full()
        .rounded(px(7.))
        .bg(gradient(
            120.,
            colors::accent_alpha(0x33),
            colors::accent_alpha(0x18),
        ))
        .border_1()
        .border_color(rgba(colors::accent_alpha(0x44)));
    let indicator = if app.journal_tab_gen > 0 && !cx.reduce_motion() {
        indicator
            .with_animation(
                SharedString::from(format!(
                    "journal-tab-indicator-{}-{}",
                    app.journal_tab_gen, core as u64
                )),
                Animation::new(Duration::from_millis(220)).with_easing(ease_out_quint()),
                move |element, delta| element.left(gpui::relative(from + (target - from) * delta)),
            )
            .into_any_element()
    } else {
        indicator.into_any_element()
    };

    div()
        .p(px(4.))
        .rounded(px(10.))
        .bg(rgb(colors::BG_PRIMARY))
        .border_1()
        .border_color(colors::BORDER)
        .child(
            div()
                .relative()
                .flex()
                .items_center()
                .h(px(30.))
                .w(px(196.))
                .child(indicator)
                .child(journal_tab_button(
                    "journal-tab-app",
                    "App",
                    !core,
                    JournalTab::App,
                    cx,
                ))
                .child(journal_tab_button(
                    "journal-tab-core",
                    "SingBox",
                    core,
                    JournalTab::Core,
                    cx,
                )),
        )
        .into_any_element()
}

fn journal_tab_button(
    id: &'static str,
    label: &'static str,
    active: bool,
    tab: JournalTab,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    button(id)
        .flex()
        .flex_1()
        .h_full()
        .items_center()
        .justify_center()
        .rounded(px(7.))
        .text_size(px(11.5))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(rgb(if active {
            colors::TEXT_PRIMARY
        } else {
            colors::TEXT_SECONDARY
        }))
        .on_click(cx.listener(move |app, _, _, cx| app.set_journal_tab(tab, cx)))
        .child(label)
        .into_any_element()
}

fn journal_list(entries: Vec<LogEntry>, empty: &'static str) -> AnyElement {
    div()
        .id("journal-scroll")
        .max_h(px(340.))
        .overflow_y_scroll()
        .p(px(8.))
        .rounded(px(8.))
        .bg(rgb(0x17161a))
        .when(entries.is_empty(), |element| {
            element.child(
                div()
                    .p(px(8.))
                    .text_size(px(12.))
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(empty),
            )
        })
        .children(entries.iter().rev().map(journal_entry))
        .into_any_element()
}

fn journal_entry(entry: &LogEntry) -> AnyElement {
    let color = level_color(entry.level);
    let message_color = if entry.level == LogLevel::Debug {
        colors::TEXT_SECONDARY
    } else {
        colors::TEXT_PRIMARY
    };

    div()
        .relative()
        .w_full()
        .mb(px(6.))
        .rounded(px(7.))
        .bg(rgba(0xffffff08))
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .bottom_0()
                .w(px(3.))
                .bg(rgb(color)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .py(px(7.))
                .pl(px(11.))
                .pr(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .when(entry.level != LogLevel::Default, |row| {
                            row.child(
                                div()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(px(3.))
                                    .bg(rgba(colors::with_alpha(color, 0x26)))
                                    .text_size(px(8.5))
                                    .line_height(px(11.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(color))
                                    .child(entry.level.label()),
                            )
                        })
                        .when(!entry.timestamp.is_empty(), |row| {
                            row.child(
                                div()
                                    .font_family("monospace")
                                    .text_size(px(10.))
                                    .line_height(px(12.))
                                    .text_color(rgb(colors::TEXT_SECONDARY))
                                    .child(entry.timestamp.clone()),
                            )
                        }),
                )
                .when(!entry.message.is_empty(), |block| {
                    block.child(
                        div()
                            .w_full()
                            .font_family("monospace")
                            .text_size(px(11.5))
                            .line_height(px(16.))
                            .text_color(rgb(message_color))
                            .child(entry.message.clone()),
                    )
                }),
        )
        .into_any_element()
}

fn level_color(level: LogLevel) -> u32 {
    match level {
        LogLevel::Debug => 0x9a949e,
        LogLevel::Info => 0x34c759,
        LogLevel::Warn => 0xff9500,
        LogLevel::Error => 0xff3b30,
        LogLevel::Fatal => 0xb56bff,
        LogLevel::Default => colors::accent(),
    }
}
