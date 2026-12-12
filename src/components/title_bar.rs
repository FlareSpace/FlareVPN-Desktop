use gpui::{div, img, prelude::*, px, rgb, rgba, App, ClickEvent, FontWeight, MouseButton, Window};

use super::obsidian::{button, glyph, gradient};
use crate::i18n::Translations;

pub fn render(
    t: &Translations,
    maximized: bool,
    stacked: bool,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let control_width = if stacked { 29. } else { 43. };
    div()
        .id("titlebar")
        .flex()
        .flex_none()
        .h(px(if stacked { 39. } else { 43. }))
        .w_full()
        .bg(gradient(180., 0x222126ff, 0x1b1b20ff))
        .border_b_1()
        .border_color(rgb(0x09090b))
        .on_mouse_down(MouseButton::Right, |event, window, _| {
            window.show_window_menu(event.position)
        })
        .child(
            div()
                .id("titlebar-drag-region")
                .flex()
                .flex_1()
                .h_full()
                .items_center()
                .gap(px(8.))
                .pl(px(16.))
                .text_size(px(12.))
                .line_height(px(16.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0xe3e0df))
                .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move())
                .on_click(|event, window, _| {
                    if event.click_count() == 2 {
                        window.zoom_window();
                    }
                })
                .child(img("icons/app.png").size(px(19.)).flex_none())
                .child("Flare VPN")
                .child(
                    div()
                        .ml(px(4.))
                        .pl(px(11.))
                        .border_l_1()
                        .border_color(rgb(0x414045))
                        .text_size(px(if stacked { 9. } else { 10. }))
                        .line_height(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(0x8e898e))
                        .child("O B S I D I A N"),
                ),
        )
        .child(control(
            "minimize",
            t.home.minimize,
            control_width,
            |_, window, _| window.minimize_window(),
        ))
        .child(control(
            if maximized { "restore" } else { "maximize" },
            t.home.maximize,
            control_width,
            |_, window, _| window.zoom_window(),
        ))
        .child(control("close", t.close, control_width, on_close))
}

fn control(
    icon: &'static str,
    label: &'static str,
    width: f32,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    button(icon)
        .aria_label(label)
        .group(icon)
        .h_full()
        .w(px(width))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| {
            style.bg(rgba(if icon == "close" {
                0xa149414b
            } else {
                0xffffff0b
            }))
        })
        .on_click(on_click)
        .child(
            glyph(icon, 12., 0x8f8c94).group_hover(icon, |style| style.text_color(rgb(0xf2efeb))),
        )
}
