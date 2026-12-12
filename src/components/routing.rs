use std::time::Duration;

use gpui::{
    div, ease_out_quint, prelude::*, px, rgb, rgba, svg, Animation, AnimationExt as _, AnyElement,
    Context, CursorStyle, FontWeight, MouseButton, SharedString,
};

use super::obsidian::{button, gradient, shadow};
use super::ui;
use crate::app::FlareVpnApp;
use crate::i18n::RoutingStrings;
use crate::settings::{self, GeoAsset, RoutingRule};
use crate::theme as colors;

const PROXY_COLOR: u32 = 0xefb28c;
const DIRECT_COLOR: u32 = 0x8fe0b6;
const BLOCK_COLOR: u32 = 0xd97f76;

pub fn render(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();

    ui::settings_page(
        app.settings_scroll.clone(),
        t.routing,
        vec![rules_section(app, cx), geo_section(app, cx)],
    )
}

fn rules_section(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let r = t.routing_tab;

    let add = action_button("routing-add-rule", "obsidian/plus.svg", r.add_rule)
        .debug_selector(|| "routing-add-rule".into())
        .on_click(cx.listener(|app, _, window, cx| {
            app.open_routing_dialog(None, window, cx);
        }));

    let rules = app.settings.routing_rules.clone();
    let total = rules.len();
    let mut rows = Vec::new();
    if rules.is_empty() {
        rows.push(empty_state(svg().path("icons/routing.svg"), r.rules_empty));
    } else {
        for (index, rule) in rules.into_iter().enumerate() {
            if index > 0 {
                rows.push(ui::divider());
            }
            rows.push(rule_row(app, rule, index, total, cx));
        }
    }

    section_card(
        r.rules_title,
        Some(r.rules_desc),
        add.into_any_element(),
        rows,
    )
}

fn geo_section(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let r = t.routing_tab;

    let upload = action_button("routing-upload-geo", "obsidian/upload.svg", r.upload)
        .debug_selector(|| "routing-upload-geo".into())
        .on_click(cx.listener(|app, _, _, cx| app.import_geo_assets(cx)));

    let assets = app.settings.geo_assets.clone();
    let mut rows = Vec::new();
    if assets.is_empty() {
        rows.push(empty_state(svg().path("icons/routing.svg"), r.geo_empty));
        rows.push(ui::hint(r.geo_hint));
    } else {
        for (index, asset) in assets.into_iter().enumerate() {
            if index > 0 {
                rows.push(ui::divider());
            }
            rows.push(geo_row(app, asset, cx));
        }
        rows.push(ui::divider());
        rows.push(ui::hint(r.geo_hint));
    }

    section_card(
        r.geo_title,
        Some(r.geo_desc),
        upload.into_any_element(),
        rows,
    )
}

fn section_card(
    title: &'static str,
    description: Option<&'static str>,
    action: AnyElement,
    rows: Vec<AnyElement>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(14.0))
                        .line_height(px(17.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(title),
                )
                .child(action),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .rounded(px(12.0))
                .bg(gradient(155., 0x29272dff, 0x222126ff))
                .shadow(vec![shadow(3., 12., 0., 0x00000025)])
                .border_1()
                .border_color(colors::BORDER)
                .overflow_hidden()
                .children(rows),
        )
        .when_some(description, |element, description| {
            element.child(
                div()
                    .px(px(2.0))
                    .text_size(px(12.0))
                    .line_height(px(16.0))
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(description),
            )
        })
        .into_any_element()
}

fn rule_row(
    app: &mut FlareVpnApp,
    rule: RoutingRule,
    index: usize,
    total: usize,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let r = app.strings().routing_tab;
    let enabled = rule.enabled;
    let title = if rule.name.is_empty() {
        matcher_label(&rule.matcher, r).to_string()
    } else {
        rule.name.clone()
    };
    let summary = format!(
        "{}: {}",
        matcher_label(&rule.matcher, r),
        rule.values.join(", ")
    );
    let toggle_id = rule.id.clone();
    let edit_id = rule.id.clone();
    let delete_id = rule.id.clone();
    let action = rule.action.clone();
    let toggle_rule_id = rule.id.clone();

    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(14.0))
        .py(px(11.0))
        .when(!enabled, |row| row.opacity(0.55))
        .child(routing_toggle(
            &rule.id,
            enabled,
            r.toggle_rule,
            cx,
            move |app, cx| {
                app.toggle_routing_rule(&toggle_rule_id, cx);
            },
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .flex_1()
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .truncate()
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .line_height(px(14.0))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .truncate()
                        .child(summary),
                ),
        )
        .child(action_badge(&action, r))
        .child(reorder_buttons(&rule.id, index, total, r, cx))
        .child(
            row_action(
                SharedString::from(format!("routing-edit-{delete_id}")),
                "obsidian/edit.svg",
                r.edit_rule,
                colors::TEXT_SECONDARY,
                colors::accent(),
            )
            .on_click(cx.listener(move |app, _, window, cx| {
                app.open_routing_dialog(Some(edit_id.clone()), window, cx);
            })),
        )
        .child(
            row_action(
                SharedString::from(format!("routing-delete-{delete_id}")),
                "icons/trash.svg",
                r.delete_rule,
                colors::TEXT_SECONDARY,
                BLOCK_COLOR,
            )
            .on_click(cx.listener(move |app, _, _, cx| {
                app.delete_routing_rule(&delete_id, cx);
            })),
        )
        .with_animation(
            SharedString::from(format!("routing-rule-{toggle_id}")),
            Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
            |element, delta| element.opacity(delta).left(px(6.0 * (1.0 - delta))),
        )
        .into_any_element()
}

fn geo_row(app: &mut FlareVpnApp, asset: GeoAsset, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let r = app.strings().routing_tab;
    let enabled = asset.enabled;
    let format = if asset.format == "binary" {
        r.geo_binary
    } else {
        r.geo_source
    };
    let status = if enabled {
        r.geo_enabled
    } else {
        r.geo_disabled
    };
    let details = format!("{format} · {} · {status}", format_size(asset.size));
    let toggle_id = asset.id.clone();
    let delete_id = asset.id.clone();
    let toggle_asset_id = asset.id.clone();

    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(14.0))
        .py(px(11.0))
        .when(!enabled, |row| row.opacity(0.55))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(32.0))
                .rounded(px(8.0))
                .bg(rgba(0xffffff08))
                .border_1()
                .border_color(colors::BORDER)
                .child(
                    svg()
                        .path("icons/routing.svg")
                        .size(px(16.0))
                        .text_color(rgb(colors::accent())),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .flex_1()
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(16.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .truncate()
                        .child(asset.name.clone()),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .line_height(px(14.0))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(details),
                ),
        )
        .child(routing_toggle(
            &asset.id,
            enabled,
            r.geo_enabled,
            cx,
            move |app, cx| {
                app.toggle_geo_asset(&toggle_asset_id, cx);
            },
        ))
        .child(
            row_action(
                SharedString::from(format!("routing-asset-delete-{delete_id}")),
                "icons/trash.svg",
                r.geo_remove,
                colors::TEXT_SECONDARY,
                BLOCK_COLOR,
            )
            .on_click(cx.listener(move |app, _, _, cx| {
                app.delete_geo_asset(&delete_id, cx);
            })),
        )
        .with_animation(
            SharedString::from(format!("routing-asset-{toggle_id}")),
            Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
            |element, delta| element.opacity(delta).left(px(6.0 * (1.0 - delta))),
        )
        .into_any_element()
}

fn routing_toggle(
    id: &str,
    on: bool,
    label: &'static str,
    cx: &mut Context<FlareVpnApp>,
    on_toggle: impl Fn(&mut FlareVpnApp, &mut Context<FlareVpnApp>) + 'static,
) -> AnyElement {
    let (from, to) = if on { (3.0, 17.0) } else { (17.0, 3.0) };

    button(SharedString::from(format!("routing-toggle-{id}")))
        .aria_label(label)
        .aria_toggled(if on {
            gpui::Toggled::True
        } else {
            gpui::Toggled::False
        })
        .flex()
        .flex_none()
        .relative()
        .items_center()
        .w(px(34.0))
        .h(px(20.0))
        .rounded_full()
        .border_1()
        .border_color(colors::BORDER)
        .bg(rgb(if on {
            colors::accent()
        } else {
            colors::TOGGLE_OFF
        }))
        .hover(|style| style.opacity(0.85))
        .on_click(cx.listener(move |app, _, _, cx| on_toggle(app, cx)))
        .child(
            div()
                .absolute()
                .top(px(2.0))
                .size(px(14.0))
                .rounded_full()
                .bg(rgb(0xf2e5db))
                .shadow(vec![shadow(1., 3., 0., 0x00000033)])
                .with_animation(
                    SharedString::from(format!("routing-thumb-{id}-{on}")),
                    Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()),
                    move |element, delta| element.left(px(from + (to - from) * delta)),
                ),
        )
        .into_any_element()
}

fn action_button(
    id: &'static str,
    icon: &'static str,
    label: &'static str,
) -> gpui::Stateful<gpui::Div> {
    button(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.0))
        .h(px(30.0))
        .px(px(11.0))
        .rounded(px(8.0))
        .bg(rgb(colors::BG_BUTTON))
        .border_1()
        .border_color(colors::BORDER)
        .text_size(px(12.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(colors::TEXT_PRIMARY))
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.bg(rgb(colors::BG_BUTTON_HOVER)))
        .child(
            svg()
                .path(icon)
                .size(px(13.0))
                .text_color(rgb(colors::TEXT_PRIMARY)),
        )
        .child(label)
}

fn row_action(
    id: SharedString,
    icon: &'static str,
    label: &'static str,
    color: u32,
    hover_color: u32,
) -> gpui::Stateful<gpui::Div> {
    button(id)
        .aria_label(label)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(28.0))
        .rounded(px(7.0))
        .cursor(CursorStyle::PointingHand)
        .hover(move |style| style.bg(rgba(0xffffff0b)).text_color(rgb(hover_color)))
        .child(svg().path(icon).size(px(14.0)).text_color(rgb(color)))
}

fn reorder_buttons(
    id: &str,
    index: usize,
    total: usize,
    r: RoutingStrings,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let up_id = id.to_string();
    let down_id = id.to_string();

    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(24.0))
        .gap(px(2.0))
        .child(move_button(
            SharedString::from(format!("routing-up-{id}")),
            true,
            index > 0,
            r.move_up,
            cx,
            move |app, cx| app.move_routing_rule(&up_id, -1, cx),
        ))
        .child(move_button(
            SharedString::from(format!("routing-down-{id}")),
            false,
            index + 1 < total,
            r.move_down,
            cx,
            move |app, cx| app.move_routing_rule(&down_id, 1, cx),
        ))
        .into_any_element()
}

fn move_button(
    id: SharedString,
    up: bool,
    enabled: bool,
    label: &'static str,
    cx: &mut Context<FlareVpnApp>,
    on_click: impl Fn(&mut FlareVpnApp, &mut Context<FlareVpnApp>) + 'static,
) -> AnyElement {
    let mut icon = svg()
        .path("icons/chevron-down.svg")
        .size(px(11.0))
        .text_color(rgb(colors::TEXT_SECONDARY));
    if up {
        icon = icon.with_transformation(gpui::Transformation::rotate(gpui::radians(
            std::f32::consts::PI,
        )));
    }

    button(id)
        .aria_label(label)
        .flex()
        .items_center()
        .justify_center()
        .w_full()
        .h(px(14.0))
        .rounded(px(4.0))
        .when(enabled, |button| {
            button
                .cursor(CursorStyle::PointingHand)
                .hover(|style| style.bg(rgba(0xffffff0b)))
                .on_click(cx.listener(move |app, _, _, cx| on_click(app, cx)))
        })
        .when(!enabled, |button| {
            button.cursor(CursorStyle::Arrow).opacity(0.25)
        })
        .child(icon)
        .into_any_element()
}

fn empty_state(icon: gpui::Svg, label: &'static str) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .py(px(26.0))
        .child(icon.size(px(20.0)).text_color(rgb(colors::TOGGLE_OFF)))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .opacity(0.85)
                .child(label),
        )
        .into_any_element()
}

fn action_badge(action: &str, r: RoutingStrings) -> AnyElement {
    let (label, color) = match action {
        "direct" => (r.action_direct, DIRECT_COLOR),
        "block" => (r.action_block, BLOCK_COLOR),
        _ => (r.action_proxy, PROXY_COLOR),
    };

    div()
        .flex_none()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(6.0))
        .bg(rgba(colors::with_alpha(color, 0x22)))
        .text_size(px(10.5))
        .line_height(px(13.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(color))
        .child(label)
        .into_any_element()
}

fn matcher_label(matcher: &str, r: RoutingStrings) -> &'static str {
    match matcher {
        "domain" => r.matcher_domain,
        "domain_keyword" => r.matcher_domain_keyword,
        "ip_cidr" => r.matcher_ip_cidr,
        "process_name" => r.matcher_process_name,
        "port" => r.matcher_port,
        "rule_set" => r.matcher_rule_set,
        _ => r.matcher_domain_suffix,
    }
}

fn format_size(size: u64) -> String {
    if size >= 1024 * 1024 {
        format!("{:.1} MB", size as f64 / (1024.0 * 1024.0))
    } else if size >= 1024 {
        format!("{:.0} KB", size as f64 / 1024.0)
    } else {
        format!("{size} B")
    }
}

pub fn dialog(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> Option<AnyElement> {
    let dialog = app.routing_dialog.clone()?;
    let t = app.strings();
    let r = t.routing_tab;
    let editing = dialog.rule_id.is_some();
    let title = if editing { r.edit_rule } else { r.new_rule };
    let matcher = dialog.matcher.clone();
    let action = dialog.action.clone();
    let is_rule_set = matcher == "rule_set";

    let name_state = app.input("routing_rule_name");
    let name_focused = app.input_focused(name_state);
    let name_state = name_state.clone();

    let matcher_grid = div().flex().flex_wrap().gap(px(6.0)).children(
        settings::ROUTING_MATCHERS
            .into_iter()
            .map(|value| matcher_chip(app, value, matcher == value, cx)),
    );

    let values_block: AnyElement = if is_rule_set {
        let assets = app
            .settings
            .geo_assets
            .iter()
            .filter(|asset| asset.enabled)
            .cloned()
            .collect::<Vec<_>>();
        if assets.is_empty() {
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(8.0))
                .bg(rgba(0xffffff06))
                .border_1()
                .border_color(colors::BORDER)
                .child(
                    svg()
                        .path("obsidian/info.svg")
                        .size(px(14.0))
                        .text_color(rgb(colors::TEXT_SECONDARY)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .text_size(px(11.5))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(r.no_assets),
                )
                .child(
                    action_button("routing-dialog-upload", "obsidian/upload.svg", r.upload)
                        .on_click(cx.listener(|app, _, _, cx| app.import_geo_assets(cx))),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.0))
                .children(assets.into_iter().map(|asset| {
                    let selected = dialog
                        .values
                        .iter()
                        .any(|value| value.eq_ignore_ascii_case(&asset.name));
                    value_chip(app, &asset.name, selected, Some(colors::accent()), cx)
                }))
                .into_any_element()
        }
    } else {
        let state = app.input("routing_value_input");
        let focused = app.input_focused(state);
        let focus_target = state.clone();
        let add_button = action_button("routing-add-value", "obsidian/plus.svg", t.home.add)
            .on_click(cx.listener(|app, _, window, cx| {
                app.add_routing_value("routing_value_input", window, cx);
            }));

        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().flex_1().min_w(px(0.0)).child(ui::input_frame(
                        "routing_value_input",
                        &focus_target,
                        focused,
                        360.0,
                    )))
                    .child(add_button),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .children(dialog.values.iter().map(|value| {
                        let label = value.clone();
                        value_chip(app, &label, true, None, cx)
                    })),
            )
            .into_any_element()
    };

    let body = div()
        .id("routing-dialog-body")
        .flex()
        .flex_col()
        .gap(px(16.0))
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .pr(px(4.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(field_label(r.rule_name))
                .child(ui::input_frame(
                    "routing_rule_name",
                    &name_state,
                    name_focused,
                    480.0,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(field_label(r.matcher))
                .child(matcher_grid),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .child(field_label(r.values))
                        .child(
                            div()
                                .px(px(5.0))
                                .py(px(1.0))
                                .rounded(px(5.0))
                                .bg(rgba(0xffffff12))
                                .text_size(px(10.0))
                                .line_height(px(13.0))
                                .text_color(rgb(colors::TEXT_SECONDARY))
                                .child(dialog.values.len().to_string()),
                        ),
                )
                .child(values_block)
                .when(dialog.values.is_empty(), |section| {
                    section.child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(14.0))
                            .text_color(rgb(colors::TEXT_SECONDARY))
                            .child(r.values_empty),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(field_label(r.action))
                .child(action_selector(app, &action, cx)),
        )
        .with_animation(
            SharedString::from(format!("routing-dialog-{}-body", app.routing_dialog_gen)),
            Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()),
            |element, delta| element.opacity(delta),
        );

    let panel = div()
        .id("routing-dialog")
        .role(gpui::Role::Dialog)
        .aria_label(title)
        .flex()
        .flex_col()
        .w_full()
        .max_w(px(600.0))
        .h(px(620.0))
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
                                .path("icons/routing.svg")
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
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .line_height(px(15.0))
                                .text_color(rgb(colors::TEXT_SECONDARY))
                                .child(r.rules_desc),
                        ),
                )
                .child(div().flex_1())
                .child(
                    button("routing-dialog-close")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.0))
                        .rounded(px(7.0))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .cursor(CursorStyle::PointingHand)
                        .hover(|style| style.bg(rgba(0xffffff10)))
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.close_routing_dialog(window, cx);
                        }))
                        .child(
                            svg()
                                .path("icons/close.svg")
                                .size(px(14.0))
                                .text_color(rgb(colors::TEXT_SECONDARY)),
                        ),
                ),
        )
        .child(body)
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(8.0))
                .child(
                    dialog_button("routing-dialog-cancel", t.home.cancel, false).on_click(
                        cx.listener(|app, _, window, cx| app.close_routing_dialog(window, cx)),
                    ),
                )
                .child(
                    dialog_button("routing-dialog-save", t.home.save, true)
                        .debug_selector(|| "routing-dialog-save".into())
                        .on_click(cx.listener(|app, _, window, cx| {
                            app.save_routing_dialog(window, cx);
                        })),
                ),
        )
        .with_animation(
            SharedString::from(format!("routing-dialog-panel-{}", app.routing_dialog_gen)),
            Animation::new(Duration::from_millis(200)).with_easing(ease_out_quint()),
            |element, delta| element.opacity(delta).mt(px(14.0 * (1.0 - delta))),
        );

    Some(
        div()
            .id("routing-dialog-backdrop")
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
                cx.listener(|app, _, window, cx| app.close_routing_dialog(window, cx)),
            )
            .child(panel)
            .into_any_element(),
    )
}

fn matcher_chip(
    app: &FlareVpnApp,
    matcher: &'static str,
    active: bool,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let r = app.strings().routing_tab;
    let label = matcher_label(matcher, r);

    button(SharedString::from(format!("routing-matcher-{matcher}")))
        .debug_selector(move || format!("routing-matcher-{matcher}"))
        .flex_none()
        .h(px(30.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .rounded(px(7.0))
        .border_1()
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .cursor(CursorStyle::PointingHand)
        .when(active, |chip| {
            chip.bg(rgba(colors::accent_alpha(0x26)))
                .border_color(rgba(colors::accent_alpha(0x55)))
                .text_color(rgb(colors::accent()))
        })
        .when(!active, |chip| {
            chip.bg(rgba(0xffffff07))
                .border_color(colors::BORDER)
                .text_color(rgb(colors::TEXT_SECONDARY))
                .hover(|style| {
                    style
                        .bg(rgba(0xffffff10))
                        .text_color(rgb(colors::TEXT_PRIMARY))
                })
        })
        .on_click(cx.listener(move |app, _, window, cx| {
            app.set_routing_matcher(matcher, window, cx);
        }))
        .child(label)
        .into_any_element()
}

fn value_chip(
    app: &FlareVpnApp,
    value: &str,
    selected: bool,
    accent: Option<u32>,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let is_asset = app
        .routing_dialog
        .as_ref()
        .is_some_and(|dialog| dialog.matcher == "rule_set");
    let label = value.to_string();
    let click = value.to_string();

    button(SharedString::from(format!(
        "routing-value-{}-{value}",
        if is_asset { "asset" } else { "entry" }
    )))
    .flex_none()
    .flex()
    .items_center()
    .gap(px(6.0))
    .h(px(28.0))
    .px(px(9.0))
    .rounded(px(7.0))
    .border_1()
    .bg(rgba(0xffffff07))
    .border_color(colors::BORDER)
    .text_size(px(11.5))
    .text_color(rgb(colors::TEXT_PRIMARY))
    .cursor(CursorStyle::PointingHand)
    .hover(|style| style.bg(rgba(0xffffff10)))
    .when(selected, |chip| {
        if let Some(color) = accent {
            chip.bg(rgba(colors::with_alpha(color, 0x22)))
                .border_color(rgba(colors::with_alpha(color, 0x55)))
                .text_color(rgb(color))
        } else {
            chip
        }
    })
    .child(label)
    .when(is_asset && selected, |chip| {
        chip.child(
            svg()
                .path("icons/check.svg")
                .size(px(12.0))
                .text_color(rgb(accent.unwrap_or(colors::accent()))),
        )
    })
    .when(!is_asset, |chip| {
        chip.child(
            svg()
                .path("icons/close.svg")
                .size(px(11.0))
                .text_color(rgb(colors::TEXT_SECONDARY)),
        )
    })
    .on_click(cx.listener(move |app, _, _, cx| {
        if is_asset {
            app.toggle_routing_asset_value(&click, cx);
        } else {
            app.remove_routing_value(&click, cx);
        }
    }))
    .into_any_element()
}

fn action_selector(
    app: &mut FlareVpnApp,
    action: &str,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let r = app.strings().routing_tab;
    let index = settings::ROUTING_ACTIONS
        .iter()
        .position(|value| *value == action)
        .unwrap_or(0);
    let target = index as f32 / settings::ROUTING_ACTIONS.len() as f32;
    let width = 1.0 / settings::ROUTING_ACTIONS.len() as f32;
    let gen = app.routing_action_gen;

    let indicator = div()
        .absolute()
        .top(px(0.0))
        .left(gpui::relative(target))
        .w(gpui::relative(width))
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
        indicator
            .with_animation(
                SharedString::from(format!("routing-action-indicator-{gen}")),
                Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()),
                |element, delta| element.opacity(0.55 + 0.45 * delta),
            )
            .into_any_element()
    } else {
        indicator.into_any_element()
    };

    let labels = [r.action_proxy, r.action_direct, r.action_block];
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
        .children(
            settings::ROUTING_ACTIONS
                .into_iter()
                .zip(labels)
                .map(|(value, label)| {
                    let active = value == action;
                    button(SharedString::from(format!("routing-action-{value}")))
                        .debug_selector(move || format!("routing-action-{value}"))
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .h_full()
                        .rounded(px(8.0))
                        .text_size(px(12.0))
                        .font_weight(FontWeight::MEDIUM)
                        .cursor(CursorStyle::PointingHand)
                        .when(active, |option| {
                            option.text_color(rgb(colors::TEXT_PRIMARY))
                        })
                        .when(!active, |option| {
                            option
                                .text_color(rgb(colors::TEXT_SECONDARY))
                                .hover(|style| style.text_color(rgb(colors::TEXT_PRIMARY)))
                        })
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.set_routing_action(value, cx);
                        }))
                        .child(label)
                        .into_any_element()
                }),
        )
        .into_any_element()
}

fn field_label(label: &'static str) -> AnyElement {
    div()
        .text_size(px(11.5))
        .line_height(px(14.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(colors::TEXT_SECONDARY))
        .child(label)
        .into_any_element()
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
