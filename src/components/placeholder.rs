use gpui::{div, prelude::*, px, rgb, svg, AnyElement, FontWeight};

use crate::app::{FlareVpnApp, Tab};
use crate::theme as colors;

pub fn render(app: &FlareVpnApp, tab: Tab) -> AnyElement {
    let t = app.strings();

    div()
        .flex()
        .size_full()
        // Opaque base: placeholder screens keep the plain dark look instead of
        // inheriting the home screen's light gradient.
        .bg(rgb(colors::BG_PRIMARY))
        .items_center()
        .justify_center()
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.0))
                .child(
                    svg()
                        .path(tab.icon())
                        .size(px(48.0))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .opacity(0.5),
                )
                .child(
                    div()
                        .text_size(px(20.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(tab.label(t)),
                )
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(t.placeholder_title),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(rgb(colors::TEXT_SECONDARY))
                        .child(t.placeholder_body),
                ),
        )
        .into_any_element()
}
