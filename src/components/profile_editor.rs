use gpui::{div, prelude::*, px, rgb, rgba, svg, AnyElement, Context, FontWeight, SharedString};
use gpui_base::input::Editor;

use crate::app::FlareVpnApp;
use crate::theme as colors;

use super::obsidian::{button, glyph, gradient, shadow};

pub fn render(app: &FlareVpnApp, compact: bool, cx: &mut Context<FlareVpnApp>) -> AnyElement {
    let Some(state) = app.profile_editor.as_ref() else {
        return div().into_any_element();
    };
    let t = app.strings();
    let name = app
        .subscriptions
        .iter()
        .flat_map(|subscription| subscription.profiles.iter())
        .find(|profile| profile.id == state.profile_id)
        .map(|profile| profile.name.clone())
        .unwrap_or_default();
    let status = if let Some(error) = &state.error {
        Some((error.clone(), 0xe07a72))
    } else if state.saved {
        Some((SharedString::from(t.json_saved), 0x8fd4a2))
    } else {
        None
    };

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.))
        .bg(gradient(155., 0x1d1c21ff, 0x151519ff))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(12.))
                .h(px(if compact { 54. } else { 60. }))
                .px(px(if compact { 12. } else { 18. }))
                .border_b_1()
                .border_color(rgba(0xffffff0d))
                .bg(gradient(180., 0x232127ff, 0x1c1b20ff))
                .child(back_button(t.close, compact, cx))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w(px(0.))
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(15.))
                                .line_height(px(19.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t.profile_json),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.))
                                .line_height(px(14.))
                                .text_color(rgb(0x9e98a1))
                                .child(SharedString::from(name)),
                        ),
                )
                .when_some(status, |header, (message, color)| {
                    header.child(
                        div()
                            .flex_none()
                            .max_w(px(if compact { 150. } else { 330. }))
                            .truncate()
                            .text_size(px(11.))
                            .text_color(rgb(color))
                            .child(message),
                    )
                })
                .child(save_button(t.home.save, compact, cx)),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .min_h(px(0.))
                .m(px(if compact { 9. } else { 14. }))
                .rounded(px(10.))
                .border_1()
                .border_color(rgba(0xffffff12))
                .bg(rgb(0x17161b))
                .shadow(vec![shadow(8., 24., 0., 0x00000055)])
                .overflow_hidden()
                .child(Editor::new(&state.editor)),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .h(px(34.))
                .px(px(if compact { 12. } else { 18. }))
                .text_size(px(10.5))
                .text_color(rgb(0x8f8a93))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(glyph("edit", 12., 0x9a949d))
                        .child("JSON"),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(key_hint("Ctrl+S", t.home.save))
                        .child(key_hint("Ctrl+Z", t.undo))
                        .child(key_hint("Ctrl+Y", t.redo))
                        .child(key_hint("Esc", t.close)),
                ),
        )
        .into_any_element()
}

fn back_button(
    label: &'static str,
    compact: bool,
    cx: &mut Context<FlareVpnApp>,
) -> impl IntoElement {
    button("profile-editor-close")
        .group("profile-editor-close")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(7.))
        .h(px(34.))
        .px(px(8.))
        .rounded(px(7.))
        .text_size(px(12.))
        .text_color(rgb(colors::TEXT_SECONDARY))
        .hover(|style| style.bg(rgba(0xffffff0b)).text_color(rgb(colors::accent())))
        .on_click(cx.listener(|app, _, window, cx| app.close_profile_editor(window, cx)))
        .child(
            svg()
                .path("icons/arrow-left.svg")
                .size(px(15.))
                .text_color(rgb(colors::TEXT_SECONDARY)),
        )
        .when(!compact, |button| button.child(label))
        .child(key_badge("Esc"))
}

fn save_button(
    label: &'static str,
    compact: bool,
    cx: &mut Context<FlareVpnApp>,
) -> impl IntoElement {
    button("profile-editor-save")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .h(px(32.))
        .px(px(if compact { 10. } else { 13. }))
        .rounded(px(6.))
        .border_1()
        .border_color(rgb(colors::accent()))
        .bg(rgb(colors::accent()))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(0x29201c))
        .hover(|style| style.opacity(0.9))
        .on_click(cx.listener(|app, _, window, cx| app.save_profile_editor(window, cx)))
        .child(label)
        .when(!compact, |button| button.child(key_badge_dark("Ctrl+S")))
}

fn key_hint(key: &'static str, label: &'static str) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(5.))
        .child(key_badge(key))
        .child(label)
}

fn key_badge(key: &'static str) -> impl IntoElement {
    div()
        .flex_none()
        .px(px(5.))
        .py(px(1.))
        .rounded(px(4.))
        .border_1()
        .border_color(rgba(0xffffff14))
        .text_size(px(9.5))
        .line_height(px(12.))
        .text_color(rgb(0xa39da5))
        .child(key)
}

fn key_badge_dark(key: &'static str) -> impl IntoElement {
    div()
        .flex_none()
        .px(px(5.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(rgba(0x00000018))
        .text_size(px(9.5))
        .line_height(px(12.))
        .text_color(rgb(0x3a2c24))
        .child(key)
}
