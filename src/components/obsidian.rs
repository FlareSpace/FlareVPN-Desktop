use std::f32::consts::PI;

use gpui::{
    canvas, div, img, linear_color_stop, linear_gradient, point, prelude::*, px, rgb, rgba, svg,
    BoxShadow, Canvas, Div, ElementId, ObjectFit, PathBuilder, Stateful, StyledImage,
};

use crate::theme as colors;

pub fn progress_ring(progress: f32, diameter: f32, stroke: f32, color: u32) -> Canvas<()> {
    let clamped = progress.clamp(0., 1.);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let radius = (diameter - stroke) / 2.;
            let center = point(
                bounds.origin.x + bounds.size.width / 2.,
                bounds.origin.y + bounds.size.height / 2.,
            );
            let segments = 40;

            let mut track = PathBuilder::stroke(px(stroke));
            for step in 0..=segments {
                let angle = -PI / 2. + 2. * PI * (step as f32 / segments as f32);
                let pt = point(
                    center.x + px(radius * angle.cos()),
                    center.y + px(radius * angle.sin()),
                );
                if step == 0 {
                    track.move_to(pt);
                } else {
                    track.line_to(pt);
                }
            }
            if let Ok(path) = track.build() {
                window.paint_path(path, rgba(0xffffff1a));
            }

            if clamped > 0.005 {
                let arc_steps = ((segments as f32) * clamped).ceil().max(2.) as usize;
                let mut arc = PathBuilder::stroke(px(stroke));
                for step in 0..=arc_steps {
                    let frac = (step as f32 / arc_steps as f32) * clamped;
                    let angle = -PI / 2. + 2. * PI * frac;
                    let pt = point(
                        center.x + px(radius * angle.cos()),
                        center.y + px(radius * angle.sin()),
                    );
                    if step == 0 {
                        arc.move_to(pt);
                    } else {
                        arc.line_to(pt);
                    }
                }
                if let Ok(path) = arc.build() {
                    window.paint_path(path, rgb(color));
                }
            }
        },
    )
}

pub const TEXT: u32 = 0xf2efeb;

pub fn glyph(name: &str, size: f32, color: u32) -> gpui::Svg {
    svg()
        .path(format!("obsidian/{name}.svg"))
        .size(px(size))
        .flex_none()
        .text_color(rgb(color))
}

pub fn artwork(name: &str) -> gpui::Img {
    img(format!("obsidian/{name}.svg")).object_fit(ObjectFit::Fill)
}

pub fn gradient(angle: f32, start: u32, end: u32) -> gpui::Background {
    linear_gradient(
        angle,
        linear_color_stop(rgba(start), 0.0),
        linear_color_stop(rgba(end), 1.0),
    )
}

pub fn shadow(y: f32, blur: f32, spread: f32, color: u32) -> BoxShadow {
    BoxShadow {
        inset: false,
        color: rgba(color).into(),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(spread),
    }
}

pub fn button(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .role(gpui::Role::Button)
        .focusable()
        .tab_stop(true)
        .cursor_pointer()
        .focus_visible(|style| style.shadow(vec![shadow(0., 0., 1., colors::accent_alpha(0xff))]))
}

pub fn icon_button(
    id: &'static str,
    label: &'static str,
    width: f32,
    height: f32,
) -> Stateful<Div> {
    icon_button_without_tooltip(id, label, width, height).tooltip(move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(label).build(window, cx)
    })
}

pub fn icon_button_without_tooltip(
    id: &'static str,
    label: &'static str,
    width: f32,
    height: f32,
) -> Stateful<Div> {
    button(id)
        .aria_label(label)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(width))
        .h(px(height))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(move |style| {
            let style = style.bg(rgba(0xffffff0b));
            if id == "add-profile" {
                style.border_color(rgba(colors::accent_alpha(0x40)))
            } else {
                style
            }
        })
        .active(|style| style.bg(rgba(0xffffff14)))
}

pub fn menu(width: f32) -> Div {
    div()
        .absolute()
        .w(px(width))
        .p(px(5.))
        .flex()
        .flex_col()
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(0x4a464d))
        .bg(rgb(0x26242a))
        .shadow(vec![shadow(12., 30., 0., 0x00000088)])
}

pub fn menu_row(
    id: impl Into<ElementId>,
    icon: &str,
    label: impl Into<gpui::SharedString>,
) -> Stateful<Div> {
    menu_row_colored(id, icon, label, 0xa9a2ab)
}

pub fn menu_row_colored(
    id: impl Into<ElementId>,
    icon: &str,
    label: impl Into<gpui::SharedString>,
    icon_color: u32,
) -> Stateful<Div> {
    button(id)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(9.))
        .h(px(34.))
        .px(px(9.))
        .rounded(px(5.))
        .text_size(px(12.))
        .cursor_pointer()
        .hover(|style| style.bg(rgba(0xffffff0a)).text_color(rgb(colors::accent())))
        .child(glyph(icon, 16., icon_color))
        .child(label.into())
}
