use std::time::Duration;

use gpui::{
    canvas, div, fill, img, prelude::*, px, quad, relative, rgb, rgba, size, svg, Animation,
    AnimationExt as _, AnyElement, BorderStyle, Bounds, Context, Corners, CursorStyle, Div, Edges,
    ElementId, FontWeight, MouseButton, Path, PathBuilder, Pixels, Point, SharedString, Stateful,
    Window,
};
use gpui_base::{Scrollbar, ScrollbarMode};

use super::obsidian::{button, glyph, gradient, shadow};
use super::ui;
use crate::app::{FlareVpnApp, ToastKind};
use crate::management::{
    account_days, clock_label, coin_packages, days_left, device_icon, format_bytes, format_date,
    format_usd, mask_key, point_timestamp, point_total, point_value, sparks_price, AuthStep,
    DeviceInfo, KeyInfo, MgmtDialog, TopUpStep, COINS,
};
use crate::theme as colors;

const CARD_TOP: u32 = 0x2a272eff;
const CARD_BOTTOM: u32 = 0x211f25ff;
const CARD_INSET: u32 = 0xffffff0a;
const CARD_INSET_BORDER: u32 = 0xffffff10;
const GREEN: u32 = 0x34c759;
const RED: u32 = 0xff5b5b;
const AMBER: u32 = 0xffb454;
const BLUE: u32 = 0x7cc4ff;
const FRAME_BG: u32 = 0x242228;

pub fn render(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let overlay = dialog_view(app, cx);
    let body = if app.mgmt.auth.step == AuthStep::Created {
        auth_created(app, cx)
    } else if !app.mgmt_logged_in() {
        if app.mgmt.auth.step == AuthStep::Login {
            auth_login(app, cx)
        } else {
            auth_choice(app, cx)
        }
    } else if app.mgmt.info.is_none() {
        if app.mgmt.error.is_some() {
            error_view(app, cx)
        } else {
            skeleton_view()
        }
    } else {
        dashboard(app, cx)
    };

    let scroll = app.settings_scroll.clone();

    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .h_full()
        .min_w(px(0.))
        .bg(rgb(colors::BG_PRIMARY))
        .child(header(app, cx))
        .child(
            div()
                .id("management-scroll")
                .track_scroll(&scroll)
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .px(px(22.))
                .py(px(20.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .w_full()
                        .max_w(px(1080.))
                        .mx_auto()
                        .gap(px(16.))
                        .child(body),
                ),
        )
        .child(
            Scrollbar::vertical(&scroll)
                .mode(ScrollbarMode::Always)
                .styles(|styles| {
                    styles.thumb(|thumb| thumb.bg(rgb(colors::TOGGLE_OFF)).width(px(5.)))
                }),
        )
        .when_some(overlay, |page, overlay| page.child(overlay))
        .into_any_element()
}

fn header(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let mut actions: Vec<AnyElement> = Vec::new();

    if app.mgmt_logged_in() && app.mgmt.auth.step != AuthStep::Created {
        let live = app
            .mgmt
            .last_sync
            .is_some_and(|synced| synced.elapsed().as_secs() < 60);
        actions.push(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(dot(if live { GREEN } else { AMBER }, 6.))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(if live { m.sync_live } else { m.sync_stale }),
                )
                .into_any_element(),
        );
        if app.mgmt.loading {
            actions.push(pulse_dot(colors::accent(), 7.));
        }
        actions.push(
            icon_action(
                "mgmt-refresh",
                "obsidian/refresh.svg",
                m.refresh,
                colors::TEXT_SECONDARY,
            )
            .on_click(cx.listener(|app, _, _, cx| app.mgmt_refresh(cx)))
            .into_any_element(),
        );
        actions.push(
            icon_action(
                "mgmt-logout",
                "obsidian/logout.svg",
                m.logout,
                colors::TEXT_SECONDARY,
            )
            .on_click(cx.listener(|app, _, window, cx| {
                app.mgmt_open_dialog(MgmtDialog::Logout, window, cx)
            }))
            .into_any_element(),
        );
    }

    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(12.))
        .px(px(22.))
        .py(px(15.))
        .border_b_1()
        .border_color(colors::BORDER)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .flex_1()
                .min_w(px(200.))
                .child(
                    div()
                        .text_size(px(22.))
                        .line_height(px(28.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(t.management),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(m.subtitle),
                ),
        )
        .child(div().flex().items_center().gap(px(6.)).children(actions))
        .into_any_element()
}

fn dot(color: u32, diameter: f32) -> Div {
    div()
        .flex_none()
        .size(px(diameter))
        .rounded_full()
        .bg(rgb(color))
}

fn pulse_dot(color: u32, diameter: f32) -> AnyElement {
    div()
        .flex_none()
        .size(px(diameter))
        .rounded_full()
        .bg(rgb(color))
        .with_animation(
            ("mgmt-pulse-dot", color as u64),
            Animation::new(Duration::from_millis(900)).repeat_synced(),
            |element, delta| element.opacity(0.3 + 0.7 * delta),
        )
        .into_any_element()
}

fn panel_card() -> Div {
    div()
        .flex()
        .flex_col()
        .rounded(px(14.))
        .bg(gradient(160., CARD_TOP, CARD_BOTTOM))
        .border_1()
        .border_color(colors::BORDER)
        .shadow(vec![shadow(2., 14., 0., 0x00000022)])
}

fn icon_tile(icon: &'static str, tint: u32) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(34.))
        .rounded(px(10.))
        .bg(rgba(colors::with_alpha(tint, 0x16)))
        .border_1()
        .border_color(rgba(colors::with_alpha(tint, 0x33)))
        .child(svg().path(icon).size(px(17.)).text_color(rgb(tint)))
}

fn small_icon(icon: &'static str, size: f32, tint: u32) -> gpui::Svg {
    svg()
        .path(icon)
        .size(px(size))
        .flex_none()
        .text_color(rgb(tint))
}

fn icon_action(
    id: impl Into<ElementId>,
    icon: &'static str,
    label: &'static str,
    tint: u32,
) -> Stateful<Div> {
    button(id)
        .aria_label(label)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.))
        .rounded(px(7.))
        .cursor(CursorStyle::PointingHand)
        .hover(move |style| style.bg(rgba(0xffffff12)))
        .child(svg().path(icon).size(px(14.)).text_color(rgb(tint)))
}

fn primary_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    button(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(34.))
        .px(px(14.))
        .rounded(px(9.))
        .bg(rgb(colors::accent()))
        .text_size(px(12.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(0x1b1613))
        .whitespace_nowrap()
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.opacity(0.88))
        .active(|style| style.opacity(0.78))
        .child(label.into())
}

fn primary_icon_button(
    id: impl Into<ElementId>,
    icon: &'static str,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    primary_button(id, label).child(svg().path(icon).size(px(14.)).text_color(rgb(0x1b1613)))
}

fn secondary_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    button(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(34.))
        .px(px(13.))
        .rounded(px(9.))
        .bg(rgb(colors::BG_BUTTON))
        .border_1()
        .border_color(colors::BORDER)
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(colors::TEXT_PRIMARY))
        .whitespace_nowrap()
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.bg(rgb(colors::BG_BUTTON_HOVER)))
        .child(label.into())
}

fn secondary_icon_button(
    id: impl Into<ElementId>,
    icon: &'static str,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    secondary_button(id, label).child(
        svg()
            .path(icon)
            .size(px(14.))
            .text_color(rgb(colors::TEXT_SECONDARY)),
    )
}

fn danger_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    button(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(34.))
        .px(px(13.))
        .rounded(px(9.))
        .bg(rgba(0xff5b5b14))
        .border_1()
        .border_color(rgba(0xff5b5b3d))
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(0xff6b6b))
        .whitespace_nowrap()
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.bg(rgba(0xff5b5b22)))
        .child(label.into())
}

fn link_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    color: u32,
) -> Stateful<Div> {
    button(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .px(px(8.))
        .h(px(26.))
        .rounded(px(6.))
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(color))
        .whitespace_nowrap()
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.bg(rgba(0xffffff0d)))
        .child(label.into())
}

fn progress_bar(fraction: f32, color: u32) -> AnyElement {
    div()
        .w_full()
        .h(px(5.))
        .rounded_full()
        .bg(rgba(0xffffff12))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(fraction.clamp(0.0, 1.0)))
                .rounded_full()
                .bg(rgb(color)),
        )
        .into_any_element()
}

fn status_pill(active: bool, label: &'static str) -> AnyElement {
    let color = if active { GREEN } else { RED };
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(5.))
        .px(px(8.))
        .py(px(3.))
        .rounded_full()
        .bg(rgba(colors::with_alpha(color, 0x1c)))
        .border_1()
        .border_color(rgba(colors::with_alpha(color, 0x38)))
        .child(dot(color, 5.))
        .child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(color))
                .child(label),
        )
        .into_any_element()
}

fn plan_chip(plan: &str) -> AnyElement {
    if plan.trim().is_empty() {
        return div().into_any_element();
    }
    div()
        .flex_none()
        .px(px(7.))
        .py(px(2.))
        .rounded(px(5.))
        .bg(rgba(0xffffff0d))
        .border_1()
        .border_color(rgba(0xffffff10))
        .text_size(px(10.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(colors::TEXT_SECONDARY))
        .child(plan.to_string())
        .into_any_element()
}

fn error_line(message: &str) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(10.))
        .py(px(7.))
        .rounded(px(8.))
        .bg(rgba(0xff5b5b12))
        .border_1()
        .border_color(rgba(0xff5b5b30))
        .child(small_icon("obsidian/info.svg", 13., RED))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .text_size(px(11.5))
                .line_height(px(15.))
                .text_color(rgb(0xff8a8a))
                .child(message.to_string()),
        )
        .into_any_element()
}

fn auth_shell(body: AnyElement) -> AnyElement {
    div()
        .debug_selector(|| "mgmt-auth".into())
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(540.))
        .mx_auto()
        .gap(px(14.))
        .child(body)
        .into_any_element()
}

fn auth_intro(app: &FlareVpnApp) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(7.))
        .pt(px(6.))
        .pb(px(2.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(52.))
                .rounded(px(15.))
                .bg(gradient(150., colors::accent_alpha(0x30), 0x28242bff))
                .border_1()
                .border_color(rgba(colors::accent_alpha(0x40)))
                .child(img("icons/app.png").size(px(30.))),
        )
        .child(
            div()
                .text_size(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(colors::TEXT_PRIMARY))
                .child(m.login_title),
        )
        .child(
            div()
                .max_w(px(400.))
                .text_center()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .child(m.login_desc),
        )
        .into_any_element()
}

fn auth_choice(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let waiting = app.mgmt.auth.step == AuthStep::Waiting;

    let body: AnyElement = if waiting {
        waiting_body(app, cx)
    } else {
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(
                auth_option(
                    "mgmt-auth-telegram",
                    "obsidian/telegram.svg",
                    m.auth_telegram,
                    true,
                )
                .on_click(cx.listener(|app, _, _, cx| app.mgmt_start_telegram(false, cx))),
            )
            .child(
                auth_option("mgmt-auth-create", "obsidian/key.svg", m.auth_create, false)
                    .on_click(cx.listener(|app, _, _, cx| app.mgmt_create_account(cx))),
            )
            .child(
                auth_option(
                    "mgmt-auth-login",
                    "obsidian/link.svg",
                    m.auth_login_key,
                    false,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.mgmt.auth.step = AuthStep::Login;
                    app.mgmt.auth.error = None;
                    cx.notify();
                })),
            );

        if let Some(error) = &app.mgmt.auth.error {
            column = column.child(error_line(error));
        }

        column.into_any_element()
    };

    auth_shell(
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(auth_intro(app))
            .child(panel_card().p(px(20.)).child(body))
            .into_any_element(),
    )
}

fn auth_option(
    id: &'static str,
    icon: &'static str,
    title: &'static str,
    highlighted: bool,
) -> Stateful<Div> {
    let tint = if highlighted {
        colors::accent()
    } else {
        colors::TEXT_SECONDARY
    };
    button(id)
        .flex()
        .items_center()
        .gap(px(12.))
        .p(px(11.))
        .rounded(px(12.))
        .bg(if highlighted {
            rgba(colors::accent_alpha(0x14))
        } else {
            rgba(0xffffff08)
        })
        .border_1()
        .border_color(if highlighted {
            rgba(colors::accent_alpha(0x3a))
        } else {
            rgba(0xffffff10)
        })
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.bg(rgba(0xffffff10)))
        .child(icon_tile(icon, tint))
        .child(
            div().flex().flex_col().flex_1().min_w(px(0.)).child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(colors::TEXT_PRIMARY))
                    .child(title),
            ),
        )
        .child(glyph("chev-right", 14., 0x8f8b92))
}

fn waiting_body(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.))
        .py(px(8.))
        .child(
            div()
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .size(px(70.))
                .child(
                    div()
                        .absolute()
                        .size_full()
                        .rounded_full()
                        .bg(rgba(colors::accent_alpha(0x16)))
                        .with_animation(
                            "mgmt-waiting-glow",
                            Animation::new(Duration::from_millis(1400)).repeat_synced(),
                            |element, delta| element.opacity(0.25 + 0.55 * delta),
                        ),
                )
                .child(icon_tile("obsidian/telegram.svg", BLUE)),
        )
        .child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(colors::TEXT_PRIMARY))
                .child(m.waiting_title),
        )
        .child(
            div()
                .max_w(px(380.))
                .text_center()
                .text_size(px(11.5))
                .line_height(px(16.))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .child(m.waiting_desc),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .pt(px(4.))
                .child(
                    secondary_icon_button(
                        "mgmt-wait-open",
                        "obsidian/telegram.svg",
                        m.waiting_open,
                    )
                    .on_click(cx.listener(|app, _, _, cx| app.mgmt_reopen_bot(cx))),
                )
                .child(
                    secondary_button("mgmt-wait-cancel", m.waiting_cancel)
                        .on_click(cx.listener(|app, _, _, cx| app.mgmt_cancel_auth(cx))),
                ),
        )
        .into_any_element()
}

fn auth_created(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let key = app.mgmt.auth.generated_key.clone().unwrap_or_default();
    let reveal = app.mgmt.auth.reveal;

    let body: AnyElement = if app.mgmt.auth.busy || key.is_empty() {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(12.))
            .py(px(26.))
            .child(pulse_dot(colors::accent(), 10.))
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(m.creating),
            )
            .into_any_element()
    } else {
        let shown = if reveal { key.clone() } else { mask_key(&key) };
        let copy_key = key.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(icon_tile("obsidian/key.svg", colors::accent()))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(colors::TEXT_PRIMARY))
                                    .child(m.created_title),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .line_height(px(14.))
                                    .text_color(rgb(AMBER))
                                    .child(m.created_desc),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .p(px(11.))
                    .rounded(px(10.))
                    .bg(rgb(colors::BG_PRIMARY))
                    .border_1()
                    .border_color(rgba(colors::accent_alpha(0x30)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .text_size(px(15.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::accent()))
                            .child(shown),
                    )
                    .child(
                        link_button(
                            "mgmt-created-reveal",
                            if reveal { m.hide_key } else { m.show_key },
                            colors::TEXT_SECONDARY,
                        )
                        .on_click(cx.listener(|app, _, _, cx| {
                            app.mgmt.auth.reveal = !app.mgmt.auth.reveal;
                            cx.notify();
                        })),
                    )
                    .child(
                        icon_action(
                            "mgmt-created-copy",
                            "obsidian/copy.svg",
                            m.account_copy,
                            colors::TEXT_SECONDARY,
                        )
                        .on_click(cx.listener(move |app, _, _, cx| {
                            let message = app.strings().mgmt.account_copied;
                            app.mgmt_copy(copy_key.clone(), message, cx);
                        })),
                    ),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(m.created_copied),
            )
            .child(
                primary_icon_button(
                    "mgmt-created-continue",
                    "obsidian/chev-right.svg",
                    m.created_continue,
                )
                .on_click(cx.listener(|app, _, _, cx| {
                    app.mgmt.auth.step = AuthStep::Choice;
                    cx.notify();
                })),
            )
            .into_any_element()
    };

    auth_shell(
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(auth_intro(app))
            .child(panel_card().p(px(20.)).child(body))
            .into_any_element(),
    )
}

fn auth_login(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let state = app.input("mgmt_key").clone();
    let focused = app.input_focused(&state);
    let busy = app.mgmt.auth.busy;

    let mut card = panel_card()
        .p(px(20.))
        .gap(px(12.))
        .child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(colors::TEXT_PRIMARY))
                .child(m.auth_login_key),
        )
        .child(
            div()
                .text_size(px(11.))
                .line_height(px(15.))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .child(m.auth_login_key_desc),
        )
        .child(ui::input_frame("mgmt_key", &state, focused, 440.0));

    if let Some(error) = &app.mgmt.auth.error {
        card = card.child(error_line(error));
    }

    card = card.child(
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                primary_button("mgmt-login-submit", m.login_btn)
                    .when(busy, |element| element.opacity(0.55))
                    .when(!busy, |element| {
                        element.on_click(cx.listener(|app, _, _, cx| app.mgmt_login_with_key(cx)))
                    }),
            )
            .child(
                secondary_button("mgmt-login-back", m.login_back).on_click(cx.listener(
                    |app, _, _, cx| {
                        app.mgmt.auth.step = AuthStep::Choice;
                        app.mgmt.auth.error = None;
                        cx.notify();
                    },
                )),
            ),
    );

    auth_shell(
        div()
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(auth_intro(app))
            .child(card)
            .into_any_element(),
    )
}

fn skeleton_view() -> AnyElement {
    let shimmer = |index: u64, element: Div| {
        element.with_animation(
            ("mgmt-skeleton", index),
            Animation::new(Duration::from_millis(1100)).repeat_synced(),
            move |element, delta| {
                let pulse = 1.0 - (delta * 2.0 - 1.0).abs();
                element.opacity(0.35 + 0.3 * pulse)
            },
        )
    };
    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(shimmer(
            0,
            panel_card().h(px(150.)).p(px(20.)).child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .h(px(12.))
                            .w(px(120.))
                            .rounded(px(6.))
                            .bg(rgba(CARD_INSET)),
                    )
                    .child(
                        div()
                            .h(px(30.))
                            .w(px(180.))
                            .rounded(px(8.))
                            .bg(rgba(CARD_INSET)),
                    ),
            ),
        ))
        .child(shimmer(
            1,
            panel_card().h(px(240.)).p(px(20.)).child(
                div().flex().flex_col().gap(px(10.)).child(
                    div()
                        .h(px(12.))
                        .w(px(150.))
                        .rounded(px(6.))
                        .bg(rgba(CARD_INSET)),
                ),
            ),
        ))
        .into_any_element()
}

fn error_view(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let m = app.strings().mgmt;
    let message = app.mgmt.error.clone().unwrap_or_default();
    auth_shell(
        panel_card()
            .p(px(22.))
            .gap(px(12.))
            .items_center()
            .child(icon_tile("obsidian/info.svg", AMBER))
            .child(
                div()
                    .text_center()
                    .text_size(px(12.5))
                    .line_height(px(17.))
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(message),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        primary_button("mgmt-error-retry", m.refresh)
                            .on_click(cx.listener(|app, _, _, cx| app.mgmt_refresh(cx))),
                    )
                    .child(
                        secondary_button("mgmt-error-logout", m.logout)
                            .on_click(cx.listener(|app, _, _, cx| app.mgmt_logout(cx))),
                    ),
            )
            .into_any_element(),
    )
}

fn dashboard(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    div()
        .debug_selector(|| "mgmt-dashboard".into())
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(hero_card(app))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(14.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .flex_basis(px(440.))
                        .flex_grow(1.)
                        .min_w(px(0.))
                        .child(traffic_card(app))
                        .child(keys_section(app, cx)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.))
                        .flex_basis(px(286.))
                        .flex_grow(0.)
                        .min_w(px(260.))
                        .child(account_card(app, cx))
                        .child(usage_card(app))
                        .child(topup_card(app, cx)),
                ),
        )
        .into_any_element()
}

fn hero_card(app: &FlareVpnApp) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let keys = app.mgmt_keys();
    let active: Vec<&KeyInfo> = keys.iter().filter(|key| key.is_active()).collect();
    let days = account_days(keys);
    let expires = active
        .iter()
        .max_by_key(|key| parse_days_key(key))
        .map(|key| format_date(&key.expires_at));
    let used: u64 = keys.iter().map(KeyInfo::used).sum();
    let limit: u64 = keys.iter().map(KeyInfo::limit).sum();
    let balance = app.mgmt.info.as_ref().map(|info| info.balance).unwrap_or(0);
    let plan = active
        .first()
        .map(|key| key.plan.clone())
        .filter(|plan| !plan.trim().is_empty())
        .unwrap_or_default();

    let fraction = (limit > 0).then(|| (used as f64 / limit as f64).clamp(0.0, 1.0) as f32);
    let ring_color = match fraction {
        Some(value) if value >= 0.9 => RED,
        Some(value) if value >= 0.7 => AMBER,
        _ => colors::accent(),
    };
    let ring_center = match fraction {
        Some(value) => format!("{}%", (value * 100.0).round() as i64),
        None => "∞".to_string(),
    };

    let mut info_column = div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .flex_1()
        .min_w(px(220.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(plan_chip(&plan))
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child("Flare VPN"),
                ),
        )
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(38.))
                        .line_height(px(44.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(days.to_string()),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(m.summary_days),
                ),
        );

    info_column = info_column.child(
        div()
            .text_size(px(11.))
            .text_color(rgb(colors::TEXT_SECONDARY))
            .child(match expires {
                Some(date) => m.summary_until.replace("{}", &date),
                None => m.summary_no_keys.to_string(),
            }),
    );

    let stats = div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .flex_1()
        .min_w(px(220.))
        .child(stat_block(
            m.summary_traffic,
            format_bytes(used),
            "obsidian/gauge.svg",
            colors::TEXT_SECONDARY,
        ))
        .child(stat_block(
            m.summary_balance,
            balance.to_string(),
            "obsidian/spark.svg",
            colors::accent(),
        ))
        .child(stat_block(
            m.summary_keys,
            format!("{}/{}", active.len(), keys.len()),
            "obsidian/key.svg",
            colors::TEXT_SECONDARY,
        ));

    let ring = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(5.))
        .flex_none()
        .child(ring_chart(fraction, 84.0, ring_color, ring_center))
        .child(
            div()
                .text_size(px(10.))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .child(m.summary_usage),
        );

    panel_card()
        .p(px(20.))
        .gap(px(16.))
        .bg(gradient(125., colors::accent_alpha(0x1f), 0x201e24ff))
        .border_color(rgba(colors::accent_alpha(0x26)))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(18.))
                .child(info_column)
                .child(stats)
                .child(ring),
        )
        .into_any_element()
}

fn parse_days_key(key: &KeyInfo) -> i64 {
    days_left(&key.expires_at)
}

fn stat_block(label: &'static str, value: String, icon: &'static str, tint: u32) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .flex_1()
        .min_w(px(104.))
        .p(px(10.))
        .rounded(px(10.))
        .bg(rgba(CARD_INSET))
        .border_1()
        .border_color(rgba(CARD_INSET_BORDER))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(small_icon(icon, 12., tint))
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(label),
                ),
        )
        .child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(colors::TEXT_PRIMARY))
                .child(value),
        )
        .into_any_element()
}

fn keys_section(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let keys = app.mgmt_keys();
    let info = app.mgmt.info.as_ref();
    let balance = info.map(|info| info.balance).unwrap_or(0);
    let low_balance = balance < 100;

    let mut cards: Vec<AnyElement> = Vec::with_capacity(keys.len());
    for (index, key) in keys.iter().enumerate() {
        cards.push(key_card(app, key, index, cx));
    }

    let mut card = panel_card().p(px(16.)).gap(px(12.)).child(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(colors::TEXT_PRIMARY))
                            .child(m.keys_title),
                    ),
            )
            .child(
                primary_icon_button("mgmt-add-key", "obsidian/plus.svg", m.add_key)
                    .when(low_balance, |element| element.opacity(0.55))
                    .on_click(cx.listener(|app, _, window, cx| {
                        let balance = app.mgmt.info.as_ref().map(|info| info.balance).unwrap_or(0);
                        if balance < 100 {
                            let message = app.strings().mgmt.add_key_low_balance.to_string();
                            app.show_toast(ToastKind::Warning, message, cx);
                            return;
                        }
                        app.mgmt_open_dialog(MgmtDialog::AddKey, window, cx);
                    })),
            ),
    );

    if keys.is_empty() {
        card = card.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(7.))
                .py(px(22.))
                .child(icon_tile("obsidian/key.svg", colors::TEXT_SECONDARY))
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(m.keys_empty),
                )
                .child(
                    div()
                        .max_w(px(320.))
                        .text_center()
                        .text_size(px(10.5))
                        .line_height(px(14.))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(m.keys_empty_hint),
                ),
        );
    } else {
        card = card.child(div().flex().flex_wrap().gap(px(12.)).children(cards));
    }

    card.into_any_element()
}

fn key_card(
    app: &FlareVpnApp,
    key: &KeyInfo,
    index: usize,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let active = key.is_active();
    let status_color = if active { GREEN } else { RED };
    let id = key.id;
    let name = key.name_or_default(index);
    let days = days_left(&key.expires_at);
    let meta = format!(
        "{} {} · {} {}",
        m.key_expires,
        format_date(&key.expires_at),
        days,
        m.key_days
    );
    let devices_count = key.devices().len();
    let device_limit = key.device_limit();
    let device_fraction = (devices_count as f32 / device_limit as f32).clamp(0.0, 1.0);
    let device_color = if device_fraction >= 0.99 {
        RED
    } else if device_fraction >= 0.7 {
        AMBER
    } else {
        GREEN
    };
    let used = key.used();
    let limit = key.limit();
    let traffic_fraction = key.traffic_fraction();
    let traffic_value = if limit > 0 {
        format!("{} / {}", format_bytes(used), format_bytes(limit))
    } else {
        format!("{} · {}", format_bytes(used), m.key_unlimited)
    };
    let traffic_text_color = match traffic_fraction {
        Some(value) if value >= 0.9 => RED,
        Some(value) if value >= 0.7 => AMBER,
        _ => colors::TEXT_SECONDARY,
    };
    let link = key.sub_link.clone().unwrap_or_default();

    let header = div()
        .flex()
        .items_center()
        .gap(px(7.))
        .child(dot(status_color, 7.))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .truncate()
                .text_size(px(14.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(colors::TEXT_PRIMARY))
                .child(name),
        )
        .child(
            icon_action(
                SharedString::from(format!("mgmt-rename-{id}")),
                "obsidian/edit.svg",
                m.key_rename,
                colors::TEXT_SECONDARY,
            )
            .on_click(cx.listener(move |app, _, window, cx| {
                app.mgmt_open_dialog(MgmtDialog::RenameKey(id), window, cx)
            })),
        )
        .child(status_pill(
            active,
            if active { m.key_active } else { m.key_inactive },
        ));

    let plan_and_meta = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(7.))
        .child(plan_chip(&key.plan))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(small_icon(
                    "obsidian/clock.svg",
                    12.,
                    colors::TEXT_SECONDARY,
                ))
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(meta),
                ),
        )
        .into_any_element();

    let devices_metric = metric_row(
        "obsidian/devices.svg",
        m.key_devices,
        format!(
            "{}/{} · {}%",
            devices_count,
            device_limit,
            (device_fraction * 100.0).round() as i64
        ),
        device_color,
        Some(device_fraction),
    );

    let traffic_metric = metric_row(
        "obsidian/gauge.svg",
        m.key_traffic,
        traffic_value,
        traffic_text_color,
        traffic_fraction,
    );

    let mut actions = div().flex().items_center().gap(px(6.));
    if !link.is_empty() {
        let copy_link = link.clone();
        actions = actions.child(
            primary_icon_button("mgmt-copy-link", "obsidian/copy.svg", m.key_copy)
                .flex_1()
                .on_click(cx.listener(move |app, _, _, cx| {
                    let message = app.strings().mgmt.key_copied;
                    app.mgmt_copy(copy_link.clone(), message, cx);
                })),
        );
    }
    actions = actions
        .child(
            secondary_icon_button(
                SharedString::from(format!("mgmt-devices-{id}")),
                "obsidian/devices.svg",
                m.key_devices,
            )
            .on_click(cx.listener(move |app, _, window, cx| {
                app.mgmt_open_dialog(MgmtDialog::Devices(id), window, cx)
            })),
        )
        .child(
            icon_action(
                SharedString::from(format!("mgmt-revoke-{id}")),
                "obsidian/refresh.svg",
                m.key_reissue,
                AMBER,
            )
            .on_click(cx.listener(move |app, _, window, cx| {
                app.mgmt_open_dialog(MgmtDialog::RevokeKey(id), window, cx)
            })),
        )
        .child(
            icon_action(
                SharedString::from(format!("mgmt-delete-{id}")),
                "icons/trash.svg",
                m.key_delete,
                RED,
            )
            .on_click(cx.listener(move |app, _, window, cx| {
                app.mgmt_open_dialog(MgmtDialog::DeleteKey(id), window, cx)
            })),
        );

    panel_card()
        .debug_selector(move || format!("mgmt-key-{id}"))
        .flex_basis(px(300.))
        .flex_grow(1.)
        .min_w(px(270.))
        .p(px(15.))
        .gap(px(11.))
        .border_color(rgba(colors::with_alpha(status_color, 0x28)))
        .child(header)
        .child(plan_and_meta)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(devices_metric)
                .child(traffic_metric),
        )
        .child(div().h(px(1.)).w_full().bg(rgba(0xffffff0d)))
        .child(actions)
        .into_any_element()
}

fn metric_row(
    icon: &'static str,
    label: &'static str,
    value: String,
    value_color: u32,
    fraction: Option<f32>,
) -> AnyElement {
    let mut column = div().flex().flex_col().gap(px(5.)).child(
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(small_icon(icon, 12., colors::TEXT_SECONDARY))
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(label),
            )
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(value_color))
                    .child(value),
            ),
    );
    if let Some(fraction) = fraction {
        column = column.child(progress_bar(fraction, value_color));
    }
    column.into_any_element()
}

fn traffic_card(app: &FlareVpnApp) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let keys = app.mgmt_keys();
    let points = app.mgmt.traffic.recent(64);
    let total = points.last().map(point_total).unwrap_or(0);
    let sample_count = points.len();

    let mut series: Vec<(u32, Vec<(i64, u64)>)> = Vec::new();
    let mut legend: Vec<AnyElement> = Vec::new();
    for (index, key) in keys.iter().take(6).enumerate() {
        let color = series_color(index);
        let values: Vec<(i64, u64)> = points
            .iter()
            .filter_map(|point| {
                point_value(point, key.id).map(|value| (point_timestamp(point), value))
            })
            .collect();
        if values.is_empty() {
            continue;
        }
        legend.push(
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .px(px(7.))
                .py(px(2.))
                .rounded(px(6.))
                .bg(rgba(0xffffff0a))
                .child(dot(color, 6.))
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(format!(
                            "{} · {}",
                            key.name_or_default(index),
                            format_bytes(key.used())
                        )),
                )
                .into_any_element(),
        );
        series.push((color, values));
    }

    let start = points.first().map(point_timestamp).unwrap_or(0);
    let end = points.last().map(point_timestamp).unwrap_or(0);
    let max = series
        .iter()
        .flat_map(|(_, values)| values.iter().map(|(_, value)| *value))
        .max()
        .unwrap_or(0)
        .max(1);
    let has_chart = sample_count >= 2 && series.iter().any(|(_, values)| values.len() >= 2);

    let chart: AnyElement = if has_chart {
        div()
            .relative()
            .w_full()
            .h(px(158.))
            .overflow_hidden()
            .child(
                canvas(
                    |bounds, _, _| bounds,
                    move |bounds, _, window, _| {
                        paint_traffic_chart(window, bounds, &series, start, end, max)
                    },
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .into_any_element()
    } else {
        div()
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(158.))
            .rounded(px(10.))
            .bg(rgba(0xffffff05))
            .px(px(20.))
            .child(
                div()
                    .text_center()
                    .text_size(px(10.5))
                    .line_height(px(15.))
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(m.traffic_empty),
            )
            .into_any_element()
    };

    panel_card()
        .p(px(16.))
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .flex_1()
                        .min_w(px(0.))
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(colors::TEXT_PRIMARY))
                                .child(m.traffic_title),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(colors::TEXT_SECONDARY))
                                .child(m.traffic_desc),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(5.))
                        .child(
                            div()
                                .text_size(px(10.))
                                .text_color(rgb(colors::TEXT_SECONDARY))
                                .child(m.traffic_total),
                        )
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(colors::accent()))
                                .child(format_bytes(total)),
                        ),
                ),
        )
        .child(div().flex().flex_wrap().gap(px(5.)).children(legend))
        .child(chart)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(clock_label(start)),
                )
                .child(
                    div()
                        .flex_1()
                        .text_center()
                        .text_size(px(9.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(format!("{sample_count} {}", m.traffic_points)),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(clock_label(end)),
                ),
        )
        .into_any_element()
}

fn account_card(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let info = app.mgmt.info.as_ref();
    let balance = info.map(|info| info.balance).unwrap_or(0);
    let telegram = info.map(|info| info.has_telegram).unwrap_or(false);
    let anonymous = app.settings.anonymous_session;
    let account_key = app.settings.account_key.clone().unwrap_or_default();
    let waiting = app.mgmt.auth.step == AuthStep::Waiting;

    let status = if telegram {
        div()
            .flex()
            .items_center()
            .gap(px(9.))
            .p(px(10.))
            .rounded(px(10.))
            .bg(rgba(colors::with_alpha(GREEN, 0x12)))
            .border_1()
            .border_color(rgba(colors::with_alpha(GREEN, 0x2e)))
            .child(icon_tile("obsidian/telegram.svg", GREEN))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(GREEN))
                            .child(m.account_telegram),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .line_height(px(13.))
                            .text_color(rgb(colors::TEXT_SECONDARY))
                            .child(m.account_telegram_desc),
                    ),
            )
            .into_any_element()
    } else {
        div()
            .flex()
            .items_center()
            .gap(px(9.))
            .p(px(10.))
            .rounded(px(10.))
            .bg(rgba(colors::with_alpha(AMBER, 0x10)))
            .border_1()
            .border_color(rgba(colors::with_alpha(AMBER, 0x2c)))
            .child(icon_tile("obsidian/info.svg", AMBER))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .flex_1()
                    .min_w(px(0.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(AMBER))
                            .child(m.account_anonymous),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .line_height(px(13.))
                            .text_color(rgb(colors::TEXT_SECONDARY))
                            .child(m.account_anonymous_desc),
                    ),
            )
            .into_any_element()
    };

    let mut card = panel_card()
        .p(px(15.))
        .gap(px(10.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(small_icon("obsidian/user.svg", 14., colors::TEXT_SECONDARY))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(m.account_title),
                ),
        )
        .child(status);

    if !telegram && anonymous {
        if !account_key.is_empty() {
            let copy_key = account_key.clone();
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(rgb(colors::TEXT_SECONDARY))
                            .child(m.account_key),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .p(px(8.))
                            .rounded(px(8.))
                            .bg(rgb(colors::BG_PRIMARY))
                            .border_1()
                            .border_color(rgba(0xffffff12))
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .text_size(px(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(colors::accent()))
                                    .child(mask_key(&account_key)),
                            )
                            .child(
                                link_button(
                                    "mgmt-account-copy",
                                    m.account_copy,
                                    colors::TEXT_SECONDARY,
                                )
                                .on_click(cx.listener(
                                    move |app, _, _, cx| {
                                        let message = app.strings().mgmt.account_copied;
                                        app.mgmt_copy(copy_key.clone(), message, cx);
                                    },
                                )),
                            ),
                    ),
            );
        }

        card = card.child(if waiting {
            div()
                .flex()
                .flex_col()
                .gap(px(7.))
                .p(px(9.))
                .rounded(px(9.))
                .bg(rgba(0xffffff08))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(pulse_dot(colors::accent(), 7.))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(10.5))
                                .line_height(px(14.))
                                .text_color(rgb(colors::TEXT_SECONDARY))
                                .child(m.account_waiting),
                        ),
                )
                .child(
                    secondary_button("mgmt-bind-cancel", m.cancel)
                        .on_click(cx.listener(|app, _, _, cx| app.mgmt_cancel_auth(cx))),
                )
                .into_any_element()
        } else {
            secondary_icon_button("mgmt-bind", "obsidian/telegram.svg", m.account_bind)
                .on_click(cx.listener(|app, _, _, cx| app.mgmt_start_telegram(true, cx)))
                .into_any_element()
        });
    }

    card = card
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .p(px(10.))
                .rounded(px(10.))
                .bg(rgba(0xffffff08))
                .child(small_icon("obsidian/spark.svg", 18., colors::accent()))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .flex_1()
                        .child(
                            div()
                                .text_size(px(10.))
                                .text_color(rgb(colors::TEXT_SECONDARY))
                                .child(m.summary_balance),
                        )
                        .child(
                            div()
                                .text_size(px(18.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(colors::TEXT_PRIMARY))
                                .child(balance.to_string()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(m.sparks_rate),
                ),
        )
        .child(
            secondary_icon_button("mgmt-account-logout", "obsidian/logout.svg", m.logout).on_click(
                cx.listener(|app, _, window, cx| {
                    app.mgmt_open_dialog(MgmtDialog::Logout, window, cx)
                }),
            ),
        );

    card.into_any_element()
}

fn usage_card(app: &FlareVpnApp) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let keys = app.mgmt_keys();
    let mut rows: Vec<AnyElement> = Vec::new();

    for (index, key) in keys.iter().enumerate() {
        let color = series_color(index);
        let fraction = key.traffic_fraction();
        let used = key.used();
        let limit = key.limit();
        let value = if limit > 0 {
            format!("{} / {}", format_bytes(used), format_bytes(limit))
        } else {
            format!("{} · {}", format_bytes(used), m.key_unlimited)
        };
        let mut row = div().flex().flex_col().gap(px(4.)).child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(dot(color, 6.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(10.5))
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(key.name_or_default(index)),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(value),
                ),
        );
        if let Some(fraction) = fraction {
            row = row.child(progress_bar(fraction, color));
        }
        rows.push(row.into_any_element());
    }

    panel_card()
        .p(px(15.))
        .gap(px(8.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(small_icon(
                    "obsidian/chart.svg",
                    14.,
                    colors::TEXT_SECONDARY,
                ))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(m.usage_title),
                ),
        )
        .when(rows.is_empty(), |card| {
            card.child(
                div()
                    .text_size(px(10.5))
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(m.usage_empty),
            )
        })
        .children(rows)
        .into_any_element()
}

fn topup_card(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    panel_card()
        .p(px(15.))
        .gap(px(9.))
        .bg(gradient(140., colors::accent_alpha(0x1c), 0x221f26ff))
        .border_color(rgba(colors::accent_alpha(0x24)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(small_icon("obsidian/wallet.svg", 14., colors::accent()))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(m.topup),
                ),
        )
        .child(
            div()
                .text_size(px(10.5))
                .line_height(px(14.))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .child(m.topup_desc),
        )
        .child(
            primary_icon_button("mgmt-topup", "obsidian/plus.svg", m.topup).on_click(cx.listener(
                |app, _, window, cx| app.mgmt_open_dialog(MgmtDialog::TopUp, window, cx),
            )),
        )
        .child(
            secondary_icon_button(
                "mgmt-topup-telegram",
                "obsidian/telegram.svg",
                m.topup_telegram,
            )
            .on_click(cx.listener(|app, _, _, cx| app.mgmt_open_bot("renew", cx))),
        )
        .into_any_element()
}

fn series_color(index: usize) -> u32 {
    match index {
        0 => colors::accent(),
        1 => BLUE,
        2 => 0xb69bff,
        3 => 0x8fe0b6,
        4 => 0xff9fb1,
        _ => 0xf2c66b,
    }
}

fn ring_chart(fraction: Option<f32>, size_hint: f32, color: u32, center: String) -> AnyElement {
    div()
        .relative()
        .flex_none()
        .size(px(size_hint))
        .child(
            canvas(
                |bounds, _, _| bounds,
                move |bounds, _, window, _| paint_ring(window, bounds, fraction, color),
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(center),
                ),
        )
        .into_any_element()
}

fn paint_ring(window: &mut Window, bounds: Bounds<Pixels>, fraction: Option<f32>, color: u32) {
    let center = bounds.center();
    let radius = bounds.size.width.min(bounds.size.height) / 2.0 - px(1.);
    let inner = (radius - px(9.)).max(px(1.));
    let start = -std::f32::consts::FRAC_PI_2;
    let full = std::f32::consts::TAU;

    paint_ring_segment(window, center, radius, inner, start, full, rgba(0xffffff10));
    let sweep = fraction
        .map(|value| full * value.clamp(0.0, 1.0))
        .unwrap_or(full);
    if sweep > 0.001 {
        paint_ring_segment(window, center, radius, inner, start, sweep, rgb(color));
    }
}

fn paint_ring_segment(
    window: &mut Window,
    center: Point<Pixels>,
    outer: Pixels,
    inner: Pixels,
    start: f32,
    sweep: f32,
    color: gpui::Rgba,
) {
    const SEGMENTS: f32 = 128.0;
    let steps = ((sweep.abs() / std::f32::consts::TAU * SEGMENTS).ceil() as usize).max(2);
    let center_x = f32::from(center.x);
    let center_y = f32::from(center.y);
    let outer_r = f32::from(outer);
    let inner_r = f32::from(inner);
    let mut points = Vec::with_capacity(steps * 2 + 2);
    for index in 0..=steps {
        let angle = start + sweep * index as f32 / steps as f32;
        points.push(gpui::point(
            px(center_x + outer_r * angle.cos()),
            px(center_y + outer_r * angle.sin()),
        ));
    }
    for index in (0..=steps).rev() {
        let angle = start + sweep * index as f32 / steps as f32;
        points.push(gpui::point(
            px(center_x + inner_r * angle.cos()),
            px(center_y + inner_r * angle.sin()),
        ));
    }

    let mut builder = PathBuilder::fill();
    builder.add_polygon(&points, true);
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn paint_traffic_chart(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    series: &[(u32, Vec<(i64, u64)>)],
    start: i64,
    end: i64,
    max: u64,
) {
    if bounds.size.width <= px(0.) || bounds.size.height <= px(0.) {
        return;
    }

    let inner_x = bounds.origin.x + px(6.);
    let inner_y = bounds.origin.y + px(8.);
    let inner_w = (bounds.size.width - px(12.)).max(px(1.));
    let inner_h = (bounds.size.height - px(18.)).max(px(1.));
    let bottom = inner_y + inner_h;

    for step in 0..=3 {
        let y = inner_y + px(f32::from(inner_h) * step as f32 / 3.0);
        window.paint_quad(fill(
            Bounds::new(gpui::point(inner_x, y), size(inner_w, px(1.))),
            rgba(0xffffff0d),
        ));
    }

    let span = (end - start).max(1);
    let inner_width = f32::from(inner_w);
    let inner_height = f32::from(inner_h);
    let to_point = |at: i64, value: u64| {
        let x_fraction = ((at - start) as f32 / span as f32).clamp(0.0, 1.0);
        let y_fraction = (value as f64 / max as f64).clamp(0.0, 1.0) as f32;
        gpui::point(
            inner_x + px(x_fraction * inner_width),
            bottom - px(y_fraction * inner_height),
        )
    };

    for (index, (color, values)) in series.iter().enumerate() {
        let points: Vec<Point<Pixels>> = values
            .iter()
            .map(|(at, value)| to_point(*at, *value))
            .collect();
        if points.len() >= 2 {
            if index == 0 {
                if let Some(path) = smooth_path(&points, None, Some(bottom)) {
                    window.paint_path(path, rgba(colors::with_alpha(*color, 0x1e)));
                }
            }
            if let Some(path) = smooth_path(&points, Some(px(1.8)), None) {
                window.paint_path(path, rgb(*color));
            }
        }
        if let Some(last) = points.last() {
            paint_circle(
                window,
                *last,
                px(5.),
                rgba(colors::with_alpha(*color, 0x30)),
            );
            paint_circle(window, *last, px(2.4), rgb(*color));
        }
    }
}

fn smooth_path(
    points: &[Point<Pixels>],
    stroke: Option<Pixels>,
    fill_bottom: Option<Pixels>,
) -> Option<Path> {
    let first = *points.first()?;
    let last = *points.last()?;
    let coords: Vec<(f32, f32)> = points
        .iter()
        .map(|point| (f32::from(point.x), f32::from(point.y)))
        .collect();
    let mut builder = match stroke {
        Some(width) => PathBuilder::stroke(width),
        None => PathBuilder::fill(),
    };
    builder.move_to(first);
    for index in 0..coords.len().saturating_sub(1) {
        let (start_x, start_y) = coords[index];
        let (end_x, end_y) = coords[index + 1];
        let step = (end_x - start_x) / 3.0;
        let start_slope = curve_slope(&coords, index);
        let end_slope = curve_slope(&coords, index + 1);
        builder.cubic_bezier_to(
            gpui::point(px(end_x), px(end_y)),
            gpui::point(px(start_x + step), px(start_y + start_slope * step)),
            gpui::point(px(end_x - step), px(end_y - end_slope * step)),
        );
    }
    if let Some(bottom) = fill_bottom {
        builder.line_to(gpui::point(last.x, bottom));
        builder.line_to(gpui::point(first.x, bottom));
        builder.close();
    }
    builder.build().ok()
}

// Fritsch-Carlson tangents keep the curve inside each segment, so unevenly
// spaced samples cannot fling the line across the card.
fn curve_slope(coords: &[(f32, f32)], index: usize) -> f32 {
    let last = coords.len() - 1;
    let secant = |from: usize, to: usize| {
        let dx = coords[to].0 - coords[from].0;
        if dx.abs() < 0.5 {
            0.0
        } else {
            (coords[to].1 - coords[from].1) / dx
        }
    };
    if index == 0 {
        return secant(0, 1);
    }
    if index == last {
        return secant(last - 1, last);
    }
    let before = secant(index - 1, index);
    let after = secant(index, index + 1);
    if before * after <= 0.0 {
        return 0.0;
    }
    let dx_before = coords[index].0 - coords[index - 1].0;
    let dx_after = coords[index + 1].0 - coords[index].0;
    let weight_before = 2.0 * dx_after + dx_before;
    let weight_after = dx_after + 2.0 * dx_before;
    (weight_before + weight_after) / (weight_before / before + weight_after / after)
}

fn paint_circle(window: &mut Window, center: Point<Pixels>, radius: Pixels, color: gpui::Rgba) {
    window.paint_quad(quad(
        Bounds::new(
            gpui::point(center.x - radius, center.y - radius),
            size(radius * 2.0, radius * 2.0),
        ),
        Corners::all(radius),
        color,
        Edges::default(),
        gpui::transparent_black(),
        BorderStyle::default(),
    ));
}

fn dialog_view(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> Option<AnyElement> {
    let dialog = app.mgmt.dialog.clone()?;
    match dialog {
        MgmtDialog::AddKey => Some(add_key_dialog(app, cx)),
        MgmtDialog::RenameKey(id) => Some(rename_dialog(app, id, cx)),
        MgmtDialog::RevokeKey(id) => Some(confirm_dialog(
            app,
            cx,
            "mgmt-revoke-panel",
            "obsidian/refresh.svg",
            AMBER,
            app.strings().mgmt.revoke_title,
            app.strings().mgmt.revoke_desc,
            (
                "mgmt-revoke-confirm",
                app.strings().mgmt.key_reissue,
                false,
                id,
            ),
            DialogAction::Revoke,
        )),
        MgmtDialog::DeleteKey(id) => Some(confirm_dialog(
            app,
            cx,
            "mgmt-delete-panel",
            "icons/trash.svg",
            RED,
            app.strings().mgmt.delete_title,
            app.strings().mgmt.delete_desc,
            (
                "mgmt-delete-confirm",
                app.strings().mgmt.key_delete,
                true,
                id,
            ),
            DialogAction::Delete,
        )),
        MgmtDialog::Devices(id) => Some(devices_dialog(app, id, cx)),
        MgmtDialog::TopUp => Some(topup_dialog(app, cx)),
        MgmtDialog::Logout => Some(logout_dialog(app, cx)),
    }
}

fn logout_dialog(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let m = app.strings().mgmt;
    let actions = dialog_actions(
        dialog_cancel("mgmt-logout-cancel", m.cancel, cx),
        danger_button("mgmt-logout-confirm", m.logout).on_click(cx.listener(|app, _, _, cx| {
            app.mgmt_close_dialog(cx);
            app.mgmt_logout(cx);
        })),
    );
    dialog_shell(
        app,
        cx,
        "mgmt-logout-panel",
        "obsidian/logout.svg",
        colors::TEXT_SECONDARY,
        m.logout_title,
        "",
        vec![div()
            .text_size(px(11.5))
            .line_height(px(16.))
            .text_color(rgb(colors::TEXT_SECONDARY))
            .child(m.logout_desc)
            .into_any_element()],
        actions,
        380.0,
    )
}

enum DialogAction {
    Revoke,
    Delete,
}

fn confirm_dialog(
    app: &FlareVpnApp,
    cx: &mut Context<FlareVpnApp>,
    panel_id: &'static str,
    icon: &'static str,
    tint: u32,
    title: &'static str,
    description: &'static str,
    action: (&'static str, &'static str, bool, i32),
    kind: DialogAction,
) -> AnyElement {
    let m = app.strings().mgmt;
    let (confirm_id, confirm_label, danger, id) = action;
    let mut confirm = if danger {
        danger_button(confirm_id, confirm_label)
    } else {
        secondary_button(confirm_id, confirm_label)
    };
    confirm = match kind {
        DialogAction::Revoke => {
            confirm.on_click(cx.listener(move |app, _, _, cx| app.mgmt_revoke_key(id, cx)))
        }
        DialogAction::Delete => {
            confirm.on_click(cx.listener(move |app, _, _, cx| app.mgmt_delete_key(id, cx)))
        }
    };

    let actions = dialog_actions(dialog_cancel("mgmt-confirm-cancel", m.cancel, cx), confirm);

    dialog_shell(
        app,
        cx,
        panel_id,
        icon,
        tint,
        title,
        "",
        vec![div()
            .text_size(px(11.5))
            .line_height(px(16.))
            .text_color(rgb(colors::TEXT_SECONDARY))
            .child(description)
            .into_any_element()],
        actions,
        380.0,
    )
}

fn add_key_dialog(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let balance = app.mgmt.info.as_ref().map(|info| info.balance).unwrap_or(0);
    let busy = app.mgmt.busy;
    let mut body = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .text_size(px(11.5))
                .line_height(px(16.))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .child(m.add_key_desc),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .p(px(9.))
                .rounded(px(9.))
                .bg(rgba(0xffffff08))
                .child(small_icon("obsidian/spark.svg", 15., colors::accent()))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(format!("{}: {}", m.summary_balance, balance)),
                ),
        );
    if balance < 100 {
        body = body.child(error_line(m.add_key_low_balance));
    }

    let create = primary_button("mgmt-add-confirm", m.add_key_confirm)
        .when(balance < 100 || busy, |element| element.opacity(0.5))
        .when(balance >= 100 && !busy, |element| {
            element.on_click(cx.listener(|app, _, _, cx| app.mgmt_create_key(cx)))
        });
    let actions = dialog_actions(dialog_cancel("mgmt-add-cancel", m.cancel, cx), create);

    dialog_shell(
        app,
        cx,
        "mgmt-add-panel",
        "obsidian/key.svg",
        colors::accent(),
        m.add_key_title,
        "",
        vec![body.into_any_element()],
        actions,
        400.0,
    )
}

fn rename_dialog(app: &FlareVpnApp, id: i32, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let state = app.input("mgmt_rename").clone();
    let focused = app.input_focused(&state);
    let actions = dialog_actions(
        dialog_cancel("mgmt-rename-cancel", m.cancel, cx),
        primary_button("mgmt-rename-save", m.save)
            .on_click(cx.listener(move |app, _, _, cx| app.mgmt_rename_key(id, cx))),
    );
    dialog_shell(
        app,
        cx,
        "mgmt-rename-panel",
        "obsidian/edit.svg",
        colors::accent(),
        m.rename_title,
        "",
        vec![div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(m.rename_desc),
            )
            .child(ui::input_frame("mgmt_rename", &state, focused, 340.0))
            .into_any_element()],
        actions,
        400.0,
    )
}

fn devices_dialog(app: &FlareVpnApp, id: i32, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let key = app.mgmt_keys().iter().find(|key| key.id == id);
    let index = app
        .mgmt_keys()
        .iter()
        .position(|key| key.id == id)
        .unwrap_or(0);
    let name = key
        .map(|key| key.name_or_default(index))
        .unwrap_or_else(|| m.devices_title.to_string());
    let devices: Vec<DeviceInfo> = key.map(|key| key.devices().to_vec()).unwrap_or_default();
    let limit = key.map(KeyInfo::device_limit).unwrap_or(5);

    let body: AnyElement = if devices.is_empty() {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .py(px(18.))
            .child(icon_tile("obsidian/devices.svg", colors::TEXT_SECONDARY))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(colors::TEXT_PRIMARY))
                    .child(m.devices_empty),
            )
            .child(
                div()
                    .max_w(px(280.))
                    .text_center()
                    .text_size(px(10.5))
                    .line_height(px(14.))
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(m.devices_empty_hint),
            )
            .into_any_element()
    } else {
        div()
            .id("mgmt-device-list")
            .flex()
            .flex_col()
            .gap(px(7.))
            .max_h(px(300.))
            .overflow_y_scroll()
            .children(
                devices
                    .into_iter()
                    .map(|device| device_row(app, device, cx)),
            )
            .into_any_element()
    };

    let actions = dialog_actions(
        secondary_button("mgmt-devices-close", m.close)
            .on_click(cx.listener(|app, _, _, cx| app.mgmt_close_dialog(cx))),
        div().into_any_element(),
    );

    dialog_shell(
        app,
        cx,
        "mgmt-devices-panel",
        "obsidian/devices.svg",
        colors::accent(),
        m.devices_title,
        &name,
        vec![
            div()
                .text_size(px(10.5))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .child(m.devices_limit.replace("{}", &limit.to_string()))
                .into_any_element(),
            body,
        ],
        actions,
        430.0,
    )
}

fn device_row(app: &FlareVpnApp, device: DeviceInfo, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let m = app.strings().mgmt;
    let hwid = device.hwid.clone();
    let os = device
        .os_version
        .clone()
        .unwrap_or_else(|| device.hwid.clone());
    let created = format_date(&device.created_at);
    let title = device.title().to_string();
    div()
        .flex()
        .items_center()
        .gap(px(9.))
        .p(px(9.))
        .rounded(px(9.))
        .bg(rgba(0xffffff07))
        .border_1()
        .border_color(rgba(0xffffff0d))
        .child(icon_tile(
            device_icon(device.os_version.as_deref()),
            colors::TEXT_SECONDARY,
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .flex_1()
                .min_w(px(0.))
                .child(
                    div()
                        .truncate()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(title),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(9.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(format!("{os} · {created}")),
                ),
        )
        .child(
            link_button(
                SharedString::from(format!("mgmt-device-remove-{}", device.hwid)),
                m.device_remove,
                RED,
            )
            .on_click(cx.listener(move |app, _, _, cx| app.mgmt_remove_device(hwid.clone(), cx))),
        )
        .into_any_element()
}

fn topup_dialog(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let topup = &app.mgmt.topup;
    let step = topup.step;

    let body: AnyElement = match step {
        TopUpStep::Choose => topup_choose(app, cx),
        TopUpStep::Invoice => topup_invoice(app, cx),
        TopUpStep::Done => topup_done(app),
    };

    let actions = match step {
        TopUpStep::Choose => {
            let coin = topup.coin;
            let qty = topup.qty;
            let payable = coin.is_some() && qty.is_some() && !topup.busy;
            let pay_label = match qty {
                Some(qty) => format!("{} {}", m.topup_pay, format_usd(sparks_price(qty))),
                None => m.topup_pay.to_string(),
            };
            dialog_actions(
                dialog_cancel("mgmt-topup-cancel", m.cancel, cx),
                primary_button("mgmt-topup-pay", pay_label)
                    .when(!payable, |element| element.opacity(0.5))
                    .when(payable, |element| {
                        element.on_click(cx.listener(|app, _, _, cx| app.mgmt_topup_pay(cx)))
                    }),
            )
        }
        TopUpStep::Invoice => dialog_actions(
            secondary_button("mgmt-topup-close", m.cancel)
                .on_click(cx.listener(|app, _, _, cx| app.mgmt_close_dialog(cx))),
            div().into_any_element(),
        ),
        TopUpStep::Done => dialog_actions(
            primary_button("mgmt-topup-done", m.close)
                .on_click(cx.listener(|app, _, _, cx| app.mgmt_close_dialog(cx))),
            div().into_any_element(),
        ),
    };

    let title = match step {
        TopUpStep::Choose => m.topup_title,
        TopUpStep::Invoice => m.invoice_title,
        TopUpStep::Done => m.topup_done_title,
    };

    dialog_shell(
        app,
        cx,
        "mgmt-topup-panel",
        "obsidian/wallet.svg",
        colors::accent(),
        title,
        if step == TopUpStep::Choose {
            m.topup_desc
        } else {
            ""
        },
        vec![body],
        actions,
        440.0,
    )
}

fn topup_choose(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let topup = &app.mgmt.topup;
    let selected_coin = topup.coin;

    let mut column = div().flex().flex_col().gap(px(8.)).child(
        div()
            .text_size(px(10.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(colors::TEXT_SECONDARY))
            .child(m.topup_coin),
    );

    for (coin, label) in COINS {
        let selected = selected_coin == Some(coin);
        column = column.child(
            button(SharedString::from(format!("mgmt-coin-{coin}")))
                .flex()
                .items_center()
                .gap(px(8.))
                .p(px(9.))
                .rounded(px(9.))
                .bg(if selected {
                    rgba(colors::accent_alpha(0x16))
                } else {
                    rgba(0xffffff07)
                })
                .border_1()
                .border_color(if selected {
                    rgba(colors::accent_alpha(0x40))
                } else {
                    rgba(0xffffff10)
                })
                .cursor(CursorStyle::PointingHand)
                .hover(|style| style.bg(rgba(0xffffff10)))
                .on_click(cx.listener(move |app, _, _, cx| app.mgmt_topup_coin(coin, cx)))
                .child(small_icon(
                    "obsidian/spark.svg",
                    14.,
                    if selected {
                        colors::accent()
                    } else {
                        colors::TEXT_SECONDARY
                    },
                ))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(label),
                )
                .when(selected, |element| {
                    element.child(small_icon("icons/check.svg", 14., colors::accent()))
                }),
        );
    }

    if let Some(coin) = selected_coin {
        let mut packages = div().flex().gap(px(7.)).pt(px(4.)).child(
            div()
                .flex_none()
                .text_size(px(10.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(colors::TEXT_SECONDARY))
                .child(m.topup_package),
        );
        let descriptions = [m.topup_lite, m.topup_medium, m.topup_max];
        let mut grid = div().flex().gap(px(7.)).flex_1();
        for (index, qty) in coin_packages(coin).iter().copied().enumerate() {
            let selected = topup.qty == Some(qty);
            let description = descriptions[index.min(2)];
            grid = grid.child(
                button(SharedString::from(format!("mgmt-package-{qty}")))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(1.))
                    .flex_1()
                    .py(px(7.))
                    .rounded(px(8.))
                    .bg(if selected {
                        rgba(colors::accent_alpha(0x18))
                    } else {
                        rgba(0xffffff07)
                    })
                    .border_1()
                    .border_color(if selected {
                        rgba(colors::accent_alpha(0x45))
                    } else {
                        rgba(0xffffff10)
                    })
                    .cursor(CursorStyle::PointingHand)
                    .hover(|style| style.bg(rgba(0xffffff10)))
                    .on_click(cx.listener(move |app, _, _, cx| app.mgmt_topup_qty(qty, cx)))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(colors::TEXT_PRIMARY))
                            .child(format!("{qty} {}", m.sparks)),
                    )
                    .child(
                        div()
                            .text_size(px(9.))
                            .text_color(rgb(colors::TEXT_SECONDARY))
                            .child(description),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(colors::accent()))
                            .child(format_usd(sparks_price(qty))),
                    ),
            );
        }
        packages = packages.child(grid);
        column = column.child(packages);
    }

    if let Some(error) = &topup.error {
        column = column.child(error_line(&format!("{}: {error}", m.topup_error)));
    }

    column.into_any_element()
}

fn topup_invoice(app: &FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let m = t.mgmt;
    let topup = &app.mgmt.topup;
    let Some(invoice) = &topup.invoice else {
        return div().into_any_element();
    };
    let coin = topup
        .coin
        .and_then(|coin| COINS.iter().find(|(key, _)| *key == coin))
        .map(|(_, label)| *label)
        .unwrap_or_default();
    let address = invoice.address_in.clone();
    let amount = format!("{} {}", invoice.coin_amount, coin);

    let mut column = div().flex().flex_col().gap(px(9.)).child(
        div()
            .text_size(px(10.5))
            .line_height(px(14.))
            .text_color(rgb(colors::TEXT_SECONDARY))
            .child(m.invoice_desc),
    );

    if let Some(qr) = topup.qr.clone() {
        column = column.child(
            div().flex().justify_center().child(
                div()
                    .p(px(9.))
                    .rounded(px(12.))
                    .bg(rgb(0xffffff))
                    .child(img(qr).size(px(148.)).flex_none()),
            ),
        );
    }

    column = column
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(m.invoice_amount),
                )
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(amount),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(format_usd(invoice.usd_amount)),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .p(px(8.))
                .rounded(px(8.))
                .bg(rgb(colors::BG_PRIMARY))
                .border_1()
                .border_color(rgba(0xffffff12))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .text_size(px(10.5))
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(address.clone()),
                )
                .child(
                    icon_action(
                        "mgmt-invoice-copy",
                        "obsidian/copy.svg",
                        m.account_copy,
                        colors::TEXT_SECONDARY,
                    )
                    .on_click(cx.listener(move |app, _, _, cx| {
                        let message = app.strings().mgmt.invoice_copied;
                        app.mgmt_copy(address.clone(), message, cx);
                    })),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .py(px(4.))
                .child(pulse_dot(colors::accent(), 7.))
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(m.invoice_waiting),
                ),
        );

    column.into_any_element()
}

fn topup_done(app: &FlareVpnApp) -> AnyElement {
    let m = app.strings().mgmt;
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(9.))
        .py(px(10.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(56.))
                .rounded_full()
                .bg(rgba(colors::with_alpha(GREEN, 0x18)))
                .border_1()
                .border_color(rgba(colors::with_alpha(GREEN, 0x40)))
                .child(small_icon("icons/check.svg", 26., GREEN)),
        )
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(17.))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .text_center()
                .child(m.topup_done_desc),
        )
        .into_any_element()
}

fn dialog_cancel(
    id: &'static str,
    label: &'static str,
    cx: &mut Context<FlareVpnApp>,
) -> Stateful<Div> {
    secondary_button(id, label).on_click(cx.listener(|app, _, _, cx| app.mgmt_close_dialog(cx)))
}

fn dialog_actions(cancel: impl IntoElement, confirm: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.))
        .child(cancel)
        .child(confirm)
        .into_any_element()
}

fn dialog_shell(
    app: &FlareVpnApp,
    cx: &mut Context<FlareVpnApp>,
    panel_id: &'static str,
    icon: &'static str,
    tint: u32,
    title: &'static str,
    subtitle: &str,
    body: Vec<AnyElement>,
    actions: AnyElement,
    width: f32,
) -> AnyElement {
    let close_label = app.strings().mgmt.close;
    let panel = div()
        .id(panel_id)
        .debug_selector(move || panel_id.to_string())
        .role(gpui::Role::Dialog)
        .aria_label(title)
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(width))
        .max_h(relative(0.94))
        .p(px(17.))
        .gap(px(12.))
        .rounded(px(14.))
        .border_1()
        .border_color(rgb(0x555059))
        .bg(rgb(FRAME_BG))
        .shadow(vec![shadow(24., 70., 0., 0x00000088)])
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .child(icon_tile(icon, tint))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .flex_1()
                        .min_w(px(0.))
                        .child(
                            div()
                                .text_size(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(colors::TEXT_PRIMARY))
                                .child(title),
                        )
                        .when(!subtitle.is_empty(), |column| {
                            column.child(
                                div()
                                    .truncate()
                                    .text_size(px(10.5))
                                    .text_color(rgb(colors::TEXT_SECONDARY))
                                    .child(subtitle.to_string()),
                            )
                        }),
                )
                .child(
                    button("mgmt-dialog-close")
                        .aria_label(close_label)
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.))
                        .rounded(px(7.))
                        .cursor(CursorStyle::PointingHand)
                        .hover(|style| style.bg(rgba(0xffffff10)))
                        .on_click(cx.listener(|app, _, _, cx| app.mgmt_close_dialog(cx)))
                        .child(
                            svg()
                                .path("obsidian/close.svg")
                                .size(px(13.))
                                .text_color(rgb(colors::TEXT_SECONDARY)),
                        ),
                ),
        )
        .children(body)
        .child(div().h(px(1.)).w_full().bg(rgba(0xffffff0d)))
        .child(actions);

    let panel = panel.with_animation(
        SharedString::from(format!("mgmt-dialog-enter-{panel_id}")),
        Animation::new(Duration::from_millis(170)),
        |element, delta| element.opacity(delta).mt(px(8.0 * (1.0 - delta))),
    );

    div()
        .id("mgmt-dialog-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .p(px(16.))
        .bg(rgba(0x050507c8))
        .occlude()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|app, _, _, cx| app.mgmt_close_dialog(cx)),
        )
        .child(panel)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::curve_slope;

    #[test]
    fn curve_slopes_stay_flat_on_clustered_samples() {
        let coords = [(45.0, 152.9), (45.4, 152.9), (49.9, 149.0), (490.0, 228.9)];
        let slopes: Vec<f32> = (0..coords.len())
            .map(|index| curve_slope(&coords, index))
            .collect();
        assert_eq!(slopes[..3], [0.0, 0.0, 0.0]);
        assert!(slopes[3] > 0.0 && slopes[3] < 0.5);
    }

    #[test]
    fn curve_slopes_flatten_at_turning_points() {
        let coords = [(0.0, 0.0), (1.0, 2.0), (2.0, 0.0)];
        assert_eq!(curve_slope(&coords, 1), 0.0);
    }
}
