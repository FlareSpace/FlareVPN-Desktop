use gpui::{
    div, img, prelude::*, px, rgb, rgba, svg, AnyElement, Context, CursorStyle, FontWeight,
    ObjectFit,
};

use crate::app::FlareVpnApp;
use crate::i18n::PersonalizationStrings;
use crate::theme as colors;

use super::obsidian::{button, gradient};
use super::ui;

pub fn render(app: &mut FlareVpnApp, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let t = app.strings();
    let personalization = t.personalization_tab;

    let mut accent_rows = vec![accent_row(app, personalization, cx)];
    if app.settings.accent_custom {
        accent_rows.push(ui::divider());
        accent_rows.push(channel_row(app, personalization.hue, "accent_hue", "%", cx));
        accent_rows.push(ui::divider());
        accent_rows.push(channel_row(
            app,
            personalization.saturation,
            "accent_saturation",
            "%",
            cx,
        ));
        accent_rows.push(ui::divider());
        accent_rows.push(channel_row(
            app,
            personalization.lightness,
            "accent_lightness",
            "%",
            cx,
        ));
    }

    ui::settings_page(
        app.settings_scroll.clone(),
        t.personalization,
        vec![
            ui::section(
                personalization.accent_title,
                accent_rows,
                Some(personalization.accent_desc),
            ),
            ui::section(
                personalization.background_title,
                vec![background_row(app, personalization, cx)],
                Some(personalization.background_desc),
            ),
        ],
    )
}

fn accent_row(
    app: &FlareVpnApp,
    t: PersonalizationStrings,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let custom = app.settings.accent_custom;
    let selected = app.settings.accent_color;
    let accent = colors::accent();
    let swatches = div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap(px(10.0))
        .child(
            button("accent-custom")
                .debug_selector(|| "accent-custom".into())
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .size(px(34.0))
                .flex_none()
                .overflow_hidden()
                .when(custom, |swatch| {
                    swatch
                        .rounded(px(10.0))
                        .border_2()
                        .border_color(rgb(0xffffff))
                })
                .when(!custom, |swatch| swatch.rounded_full())
                .bg(gradient(135.0, 0xf2efebff, 0x17161bff))
                .cursor(CursorStyle::PointingHand)
                .hover(|style| style.opacity(0.85))
                .on_click(cx.listener(|app, _, window, cx| app.select_custom_accent(window, cx)))
                .child(
                    svg()
                        .path("obsidian/edit.svg")
                        .size(px(15.0))
                        .text_color(rgb(accent)),
                ),
        )
        .children(
            colors::ACCENT_PRESETS
                .iter()
                .enumerate()
                .map(|(index, color)| {
                    let color = *color;
                    let selected = !custom && selected == color;
                    button(("accent-preset", index))
                        .debug_selector(move || format!("accent-preset-{index}"))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(34.0))
                        .flex_none()
                        .when(selected, |swatch| {
                            swatch
                                .rounded(px(10.0))
                                .border_2()
                                .border_color(rgb(0xffffff))
                        })
                        .when(!selected, |swatch| swatch.rounded_full())
                        .bg(rgb(color))
                        .cursor(CursorStyle::PointingHand)
                        .hover(|style| style.opacity(0.85))
                        .on_click(cx.listener(move |app, _, _, cx| {
                            app.select_accent_preset(color, cx);
                        }))
                        .when(selected, |swatch| {
                            swatch.child(
                                svg()
                                    .path("icons/check.svg")
                                    .size(px(14.0))
                                    .text_color(rgb(0x17161b)),
                            )
                        })
                }),
        );

    let hex = if custom {
        let state = app.input("accent_hex").clone();
        let focused = app.input_focused(&state);
        div()
            .id("accent-hex")
            .debug_selector(|| "accent-hex".into())
            .flex()
            .items_center()
            .gap(px(7.0))
            .h(px(34.0))
            .pl(px(9.0))
            .pr(px(8.0))
            .rounded(px(8.0))
            .bg(rgb(colors::BG_PRIMARY))
            .border_1()
            .border_color(if focused {
                rgb(accent).into()
            } else {
                rgba(0xffffff14)
            })
            .when(!focused, |element| {
                element.hover(|style| style.border_color(rgba(0xffffff40)))
            })
            .child(
                div()
                    .flex_none()
                    .size(px(9.0))
                    .rounded_full()
                    .bg(rgb(accent)),
            )
            .child(div().w(px(74.0)).child(state))
            .into_any_element()
    } else {
        div()
            .flex()
            .items_center()
            .gap(px(7.0))
            .px(px(9.0))
            .py(px(5.0))
            .rounded(px(7.0))
            .bg(rgba(0xffffff0a))
            .border_1()
            .border_color(rgba(0xffffff14))
            .child(div().size(px(9.0)).rounded_full().bg(rgb(accent)))
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(colors::TEXT_SECONDARY))
                    .child(format!("#{:06X}", accent)),
            )
            .into_any_element()
    };

    let control = div()
        .flex()
        .items_center()
        .flex_wrap()
        .gap(px(14.0))
        .child(swatches)
        .child(hex);

    ui::row(t.accent_color, Some(t.custom_color), control)
}

fn channel_row(
    app: &mut FlareVpnApp,
    label: &'static str,
    key: &'static str,
    unit: &'static str,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let value = app.setting_number(key);
    let slider = match key {
        "accent_hue" => ui::hue_slider(app, key, value, cx),
        "accent_saturation" => ui::saturation_slider(app, key, value, cx),
        _ => ui::lightness_slider(app, key, value, cx),
    };

    let control = div()
        .flex()
        .flex_grow(1.0)
        .flex_basis(px(210.0))
        .min_w(px(0.0))
        .items_center()
        .gap(px(14.0))
        .child(slider)
        .child(
            div()
                .flex_none()
                .min_w(px(52.0))
                .text_right()
                .text_size(px(13.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(colors::TEXT_PRIMARY))
                .child(format!("{value}{unit}")),
        );

    ui::row(label, None, control)
}

fn background_row(
    app: &FlareVpnApp,
    t: PersonalizationStrings,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let control = if let Some(path) = app.settings.background_image.clone() {
        div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(10.0))
            .child(
                img(std::path::PathBuf::from(&path))
                    .w(px(76.0))
                    .h(px(46.0))
                    .flex_none()
                    .rounded(px(7.0))
                    .border_1()
                    .border_color(rgba(0xffffff1a))
                    .object_fit(ObjectFit::Cover),
            )
            .child(
                action_button("background-replace", t.replace_photo, ButtonTone::Neutral)
                    .on_click(cx.listener(|app, _, _, cx| app.pick_background_image(cx))),
            )
            .child(
                action_button("background-remove", t.remove_photo, ButtonTone::Danger)
                    .on_click(cx.listener(|app, _, _, cx| app.clear_background_image(cx))),
            )
            .into_any_element()
    } else {
        action_button("background-choose", t.choose_photo, ButtonTone::Primary)
            .on_click(cx.listener(|app, _, _, cx| app.pick_background_image(cx)))
            .into_any_element()
    };

    let sub_label = app
        .settings
        .background_image
        .as_deref()
        .and_then(|path| std::path::Path::new(path).file_name())
        .and_then(|name| name.to_str())
        .unwrap_or(t.no_photo);

    ui::row(t.background_title, Some(sub_label), control)
}

#[derive(Clone, Copy)]
enum ButtonTone {
    Primary,
    Neutral,
    Danger,
}

fn action_button(
    id: &'static str,
    label: &'static str,
    tone: ButtonTone,
) -> gpui::Stateful<gpui::Div> {
    button(id)
        .debug_selector(move || id.into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(7.0))
        .border_1()
        .text_size(px(12.0))
        .line_height(px(15.0))
        .font_weight(FontWeight::MEDIUM)
        .cursor(CursorStyle::PointingHand)
        .when(matches!(tone, ButtonTone::Primary), |element| {
            element
                .bg(rgb(colors::accent()))
                .border_color(rgb(colors::accent()))
                .text_color(rgb(0x29201c))
        })
        .when(matches!(tone, ButtonTone::Neutral), |element| {
            element
                .bg(rgba(0xffffff08))
                .border_color(rgba(0xffffff1a))
                .text_color(rgb(colors::TEXT_PRIMARY))
        })
        .when(matches!(tone, ButtonTone::Danger), |element| {
            element
                .bg(rgba(0xff6b6b0a))
                .border_color(rgba(0xff6b6b40))
                .text_color(rgb(0xff9d9d))
        })
        .hover(move |style| match tone {
            ButtonTone::Primary => style.opacity(0.88),
            ButtonTone::Neutral => style.bg(rgba(0xffffff12)),
            ButtonTone::Danger => style.bg(rgba(0xff6b6b14)),
        })
        .child(label)
}
