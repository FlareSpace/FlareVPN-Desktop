use std::time::Duration;

use gpui::{
    canvas, div, prelude::*, px, quad, rgb, svg, Animation, AnimationExt as _, AnyElement, Bounds,
    ClickEvent, Context, Corners, CursorStyle, Entity, FontWeight, MouseDownEvent, Pixels,
    ScrollHandle, SharedString, Window,
};
use gpui_base::{input::InputState, Scrollbar, ScrollbarMode};

use crate::app::FlareVpnApp;
use crate::theme as colors;

use super::obsidian::{button, gradient, menu, shadow};

pub const CONTENT_MAX_W: f32 = 780.0;

const ROW_H: f32 = 44.0;

const EXPAND_MS: u64 = 220;

const COLLAPSIBLE_MAX_H: f32 = 500.0;

const TOGGLE_W: f32 = 44.0;
const TOGGLE_H: f32 = 24.0;
const TOGGLE_THUMB: f32 = 18.0;
const TOGGLE_INSET: f32 = 3.0;

const SLIDER_TRACK_H: f32 = 6.0;
pub(crate) const SLIDER_THUMB: f32 = 16.0;
const SLIDER_HIT_H: f32 = 24.0;

pub fn settings_page(
    scroll: ScrollHandle,
    title: &'static str,
    body: Vec<AnyElement>,
) -> AnyElement {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .h_full()
        .min_w(px(0.0))
        .bg(rgb(colors::BG_PRIMARY))
        .overflow_hidden()
        .child(
            div()
                .id(SharedString::from(format!("settings-scroll-{title}")))
                .track_scroll(&scroll)
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .overflow_y_scroll()
                .px(px(20.0))
                .py(px(22.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .max_w(px(CONTENT_MAX_W))
                        .mx_auto()
                        .w_full()
                        .gap(px(20.0))
                        .child(
                            div()
                                .pb(px(10.0))
                                .border_b_1()
                                .border_color(colors::BORDER)
                                .text_size(px(24.0))
                                .line_height(px(30.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(colors::TEXT_PRIMARY))
                                .child(title),
                        )
                        .children(body),
                ),
        )
        .child(
            Scrollbar::vertical(&scroll)
                .mode(ScrollbarMode::Always)
                .styles(|styles| {
                    styles.thumb(|thumb| thumb.bg(rgb(colors::TOGGLE_OFF)).width(px(5.)))
                }),
        )
        .into_any_element()
}

pub fn section(
    title: &'static str,
    rows: Vec<AnyElement>,
    description: Option<&'static str>,
) -> AnyElement {
    let card = div()
        .flex()
        .flex_col()
        .rounded(px(12.0))
        .bg(gradient(155., 0x29272dff, 0x222126ff))
        .shadow(vec![shadow(3., 12., 0., 0x00000025)])
        .border_1()
        .border_color(colors::BORDER)
        .overflow_hidden()
        .children(rows);

    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .when(!title.is_empty(), |element| {
            element.child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(17.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(colors::TEXT_PRIMARY))
                    .child(title),
            )
        })
        .child(card)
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

pub fn row(
    label: impl Into<String>,
    sub_label: Option<&str>,
    control: impl IntoElement,
) -> AnyElement {
    let height = if sub_label.is_some() {
        ROW_H + 18.0
    } else {
        ROW_H
    };

    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap(px(12.0))
        .min_h(px(height))
        .px(px(16.0))
        .py(px(10.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .flex_grow(1.)
                .flex_basis(px(145.))
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(px(13.5))
                        .line_height(px(17.0))
                        .text_color(rgb(colors::TEXT_PRIMARY))
                        .child(label.into()),
                )
                .when_some(sub_label, |element, sub_label| {
                    element.child(
                        div()
                            .text_size(px(11.5))
                            .line_height(px(14.5))
                            .text_color(rgb(colors::TEXT_SECONDARY))
                            .child(sub_label.to_string()),
                    )
                }),
        )
        .child(control)
        .into_any_element()
}

pub fn divider() -> AnyElement {
    div()
        .flex_none()
        .h(px(1.0))
        .w_full()
        .bg(colors::BORDER)
        .into_any_element()
}

pub fn hint(text: impl Into<String>) -> AnyElement {
    div()
        .px(px(16.0))
        .pb(px(12.0))
        .text_size(px(11.0))
        .line_height(px(14.5))
        .text_color(rgb(colors::TEXT_SECONDARY))
        .opacity(0.9)
        .child(text.into())
        .into_any_element()
}

pub fn collapsible(
    key: &'static str,
    gen: u64,
    animating: bool,
    open: bool,
    rows: Vec<AnyElement>,
) -> AnyElement {
    let content = div().flex().flex_col().children(rows);

    if !animating {
        if open {
            return content.into_any_element();
        }
        return div().into_any_element();
    }

    let (from_h, to_h) = if open {
        (0.0, COLLAPSIBLE_MAX_H)
    } else {
        (COLLAPSIBLE_MAX_H, 0.0)
    };
    let (from_o, to_o) = if open { (0.0, 1.0) } else { (1.0, 0.0) };

    div()
        .overflow_hidden()
        .child(content)
        .with_animation(
            SharedString::from(format!("settings-collapse-{key}-{gen}-{}", open as u64)),
            Animation::new(Duration::from_millis(EXPAND_MS)),
            move |element, delta| {
                element
                    .max_h(px(from_h + (to_h - from_h) * delta))
                    .opacity(from_o + (to_o - from_o) * delta)
            },
        )
        .into_any_element()
}

pub fn toggle_switch(
    key: &'static str,
    on: bool,
    gen: u64,
    on_toggle: impl Fn(&mut FlareVpnApp, &mut Context<FlareVpnApp>) + 'static,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let track_color = if on {
        colors::accent()
    } else {
        colors::TOGGLE_OFF
    };

    let resting_left = if on {
        TOGGLE_W - TOGGLE_INSET - TOGGLE_THUMB
    } else {
        TOGGLE_INSET
    };

    let toggle = button(SharedString::from(format!("settings-toggle-{key}")))
        .aria_toggled(if on {
            gpui::Toggled::True
        } else {
            gpui::Toggled::False
        })
        .flex()
        .items_center()
        .w(px(TOGGLE_W))
        .h(px(TOGGLE_H))
        .rounded_full()
        .border_1()
        .border_color(colors::BORDER)
        .bg(rgb(track_color))
        .flex_none()
        .hover(|style| style.opacity(0.85))
        .on_click(cx.listener(move |app, _, _, cx| on_toggle(app, cx)));

    let thumb = div()
        .absolute()
        .top(px(TOGGLE_INSET))
        .size(px(TOGGLE_THUMB))
        .rounded_full()
        .bg(rgb(0xf2e5db))
        .shadow(vec![gpui::BoxShadow {
            inset: false,
            color: gpui::hsla(0.0, 0.0, 0.0, 0.2),
            blur_radius: px(4.0),
            spread_radius: px(0.0),
            offset: gpui::point(px(0.0), px(1.0)),
        }]);

    let thumb: AnyElement = if gen > 0 {
        let edge = TOGGLE_W - TOGGLE_INSET - TOGGLE_THUMB;
        let (from_left, to_left) = if on {
            (TOGGLE_INSET, edge)
        } else {
            (edge, TOGGLE_INSET)
        };
        thumb
            .with_animation(
                SharedString::from(format!("settings-toggle-thumb-{key}-{gen}-{}", on as u64)),
                Animation::new(Duration::from_millis(200)),
                move |element, delta| element.left(px(from_left + (to_left - from_left) * delta)),
            )
            .into_any_element()
    } else {
        thumb.left(px(resting_left)).into_any_element()
    };

    toggle.relative().child(thumb).into_any_element()
}

pub fn dropdown_trigger(
    app: &mut FlareVpnApp,
    key: &'static str,
    label: impl Into<String>,
    open: bool,
    on_open: impl Fn(&mut FlareVpnApp, &ClickEvent, &mut Window, &mut Context<FlareVpnApp>) + 'static,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let bounds = app.dropdown_trigger_cell(key);

    let trigger = button(SharedString::from(format!("settings-dropdown-{key}")))
        .debug_selector(|| format!("settings-dropdown-{key}"))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(7.0))
        .rounded(px(8.0))
        .bg(rgb(colors::BG_BUTTON))
        .border_1()
        .border_color(colors::BORDER)
        .text_size(px(13.0))
        .text_color(rgb(colors::TEXT_PRIMARY))
        .whitespace_nowrap()
        .cursor(CursorStyle::PointingHand)
        .when(open, |element| element.border_color(rgb(colors::accent())))
        .hover(|style| style.bg(rgb(colors::BG_BUTTON_HOVER)))
        .on_click(cx.listener(move |app, event: &ClickEvent, window, cx| {
            on_open(app, event, window, cx);
        }))
        .child(div().child(label.into()))
        .child(
            svg()
                .path("icons/chevron-down.svg")
                .size(px(14.0))
                .text_color(rgb(colors::TEXT_SECONDARY))
                .with_transformation(gpui::Transformation::rotate(gpui::radians(if open {
                    0.0
                } else {
                    -std::f32::consts::FRAC_PI_2
                }))),
        );

    div()
        .flex_none()
        .on_children_prepainted(move |children, _, _| {
            if let Some(trigger_bounds) = children.first() {
                bounds.set(*trigger_bounds);
            }
        })
        .child(trigger)
        .into_any_element()
}

pub fn dropdown_menu_item(
    key: &'static str,
    label: impl Into<String>,
    selected: bool,
    on_select: impl Fn(&mut FlareVpnApp, &mut Context<FlareVpnApp>) + 'static,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    button(SharedString::from(format!("settings-menu-item-{key}")))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .min_w(px(150.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .text_size(px(13.0))
        .line_height(px(16.0))
        .text_color(rgb(if selected {
            colors::accent()
        } else {
            colors::TEXT_PRIMARY
        }))
        .whitespace_nowrap()
        .cursor(CursorStyle::PointingHand)
        .hover(|style| style.bg(gpui::rgba(0xffffff14)))
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |app, _, _, cx| on_select(app, cx)))
        .child(div().child(label.into()))
        .when(selected, |element| {
            element.child(
                svg()
                    .path("icons/check.svg")
                    .size(px(14.0))
                    .text_color(rgb(colors::accent())),
            )
        })
        .into_any_element()
}

pub fn dropdown_overlay(
    origin: gpui::Point<Pixels>,
    width: f32,
    height: f32,
    reveal: f32,
    items: Vec<AnyElement>,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    div()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .occlude()
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(|app, _, _, cx| {
                app.close_settings_menu(cx);
            }),
        )
        .on_scroll(cx.listener(|app, _, _, cx| app.close_settings_menu(cx)))
        .child(
            div()
                .absolute()
                .left(origin.x)
                .top(origin.y)
                .w(px(width * reveal))
                .h(px(height * reveal))
                .opacity(reveal)
                .when(reveal < 1.0, |clip| clip.overflow_hidden())
                .child(
                    menu(width)
                        .left(px(0.0))
                        .top(px(0.0))
                        .gap(px(2.0))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .children(items),
                ),
        )
        .into_any_element()
}

#[derive(Clone, Copy)]
enum SliderPaint {
    Accent,
    Hue,
    Saturation,
    Lightness,
}

pub fn slider(
    app: &mut FlareVpnApp,
    key: &'static str,
    value: i64,
    min: i64,
    max: i64,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    slider_impl(app, key, value, min, max, SliderPaint::Accent, cx)
}

pub fn hue_slider(
    app: &mut FlareVpnApp,
    key: &'static str,
    value: i64,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    slider_impl(app, key, value, 0, 359, SliderPaint::Hue, cx)
}

pub fn saturation_slider(
    app: &mut FlareVpnApp,
    key: &'static str,
    value: i64,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    slider_impl(app, key, value, 0, 100, SliderPaint::Saturation, cx)
}

pub fn lightness_slider(
    app: &mut FlareVpnApp,
    key: &'static str,
    value: i64,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    slider_impl(app, key, value, 0, 100, SliderPaint::Lightness, cx)
}

fn slider_impl(
    app: &mut FlareVpnApp,
    key: &'static str,
    value: i64,
    min: i64,
    max: i64,
    paint: SliderPaint,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let bounds = app.slider_track_cell(key);

    let fraction = if max > min {
        ((value - min) as f32 / (max - min) as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let dragging = app.slider_drag.as_ref().is_some_and(|drag| drag.key == key);

    let track = div()
        .debug_selector(|| format!("settings-slider-{key}"))
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .h(px(SLIDER_HIT_H))
        .child(
            div()
                .absolute()
                .top(px((SLIDER_HIT_H - SLIDER_TRACK_H) / 2.0))
                .left(px(0.0))
                .right(px(0.0))
                .h(px(SLIDER_TRACK_H))
                .rounded_full()
                .bg(rgb(colors::BG_BUTTON_HOVER)),
        )
        .child(
            canvas(
                {
                    let bounds = bounds.clone();
                    move |track_bounds, _, _| bounds.set(track_bounds)
                },
                move |track_bounds, (), window, _| {
                    let thumb_radius = px(SLIDER_THUMB / 2.);
                    let center =
                        (track_bounds.size.width - thumb_radius * 2.) * fraction + thumb_radius;
                    let origin = track_bounds.origin;
                    let track_top = (SLIDER_HIT_H - SLIDER_TRACK_H) / 2.;
                    let track_height = px(SLIDER_TRACK_H);

                    match paint {
                        SliderPaint::Accent => {
                            window.paint_quad(quad(
                                Bounds::new(
                                    origin + gpui::point(px(0.), px(track_top)),
                                    gpui::size(center, track_height),
                                ),
                                Corners::all(px(SLIDER_TRACK_H / 2.)),
                                gpui::rgb(colors::accent()),
                                gpui::Edges::default(),
                                gpui::transparent_black(),
                                gpui::BorderStyle::default(),
                            ));
                        }
                        SliderPaint::Hue | SliderPaint::Saturation | SliderPaint::Lightness => {
                            let (hue, saturation, lightness) = colors::rgb_to_hsl(colors::accent());
                            // gpui stores hue as a fraction of a full turn, not degrees.
                            let hue = hue / 360.;
                            let radius = px(SLIDER_TRACK_H / 2.);
                            const SEGMENTS: usize = 96;
                            let segment_width = track_bounds.size.width / SEGMENTS as f32;
                            for index in 0..SEGMENTS {
                                let position = (index as f32 + 0.5) / SEGMENTS as f32;
                                let color = match paint {
                                    SliderPaint::Hue => gpui::hsla(position, 0.62, 0.62, 1.),
                                    SliderPaint::Saturation => {
                                        gpui::hsla(hue, position, lightness, 1.)
                                    }
                                    SliderPaint::Lightness => {
                                        gpui::hsla(hue, saturation, position, 1.)
                                    }
                                    SliderPaint::Accent => unreachable!(),
                                };
                                let left = index as f32 * segment_width;
                                let width = if index + 1 == SEGMENTS {
                                    track_bounds.size.width - left
                                } else {
                                    segment_width + px(1.)
                                };
                                let first = index == 0;
                                let last = index + 1 == SEGMENTS;
                                window.paint_quad(quad(
                                    Bounds::new(
                                        origin + gpui::point(left, px(track_top)),
                                        gpui::size(width, track_height),
                                    ),
                                    Corners {
                                        top_left: if first { radius } else { px(0.) },
                                        top_right: if last { radius } else { px(0.) },
                                        bottom_right: if last { radius } else { px(0.) },
                                        bottom_left: if first { radius } else { px(0.) },
                                    },
                                    color,
                                    gpui::Edges::default(),
                                    gpui::transparent_black(),
                                    gpui::BorderStyle::default(),
                                ));
                            }
                        }
                    }

                    window.paint_quad(quad(
                        Bounds::new(
                            origin
                                + gpui::point(
                                    center - thumb_radius,
                                    px((SLIDER_HIT_H - SLIDER_THUMB) / 2.),
                                ),
                            gpui::size(px(SLIDER_THUMB), px(SLIDER_THUMB)),
                        ),
                        Corners::all(thumb_radius),
                        gpui::rgb(0xf2e5db),
                        gpui::Edges::default(),
                        gpui::transparent_black(),
                        gpui::BorderStyle::default(),
                    ));
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |app, event: &MouseDownEvent, _, cx| {
                app.slider_pressed(key, min, max, &bounds, event.position, cx);
            }),
        )
        .on_mouse_up(
            gpui::MouseButton::Left,
            cx.listener(|app, _, _, cx| {
                app.slider_released(cx);
            }),
        )
        .when(dragging, |element| {
            element.cursor(CursorStyle::PointingHand)
        })
        .when(!dragging, |element| {
            element.hover(|style| style.cursor(CursorStyle::PointingHand))
        });

    div()
        .flex()
        .items_center()
        .flex_1()
        .max_w(px(320.0))
        .min_w(px(0.0))
        .child(track)
        .into_any_element()
}

pub fn input_frame(
    key: &'static str,
    state: &Entity<InputState>,
    focused: bool,
    width: f32,
) -> AnyElement {
    div()
        .id(SharedString::from(format!("settings-input-{key}")))
        .flex()
        .items_center()
        .w(px(width))
        .max_w_full()
        .min_w(px(0.))
        .h(px(34.0))
        .px(px(10.0))
        .rounded(px(8.0))
        .bg(rgb(colors::BG_PRIMARY))
        .border_1()
        .border_color(if focused {
            rgb(colors::accent()).into()
        } else {
            colors::BORDER
        })
        .when(!focused, |element| {
            element.hover(|style| style.border_color(gpui::rgba(0xffffff40)))
        })
        .text_size(px(13.0))
        .child(state.clone())
        .into_any_element()
}

pub fn toggle_row(
    app: &mut FlareVpnApp,
    label: &'static str,
    sub_label: Option<&'static str>,
    key: &'static str,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let on = app.setting_flag(key);
    let gen = app.expand_gen(key);

    row(
        label,
        sub_label,
        toggle_switch(
            key,
            on,
            gen,
            move |app, cx| {
                let value = !app.setting_flag(key);
                app.update_setting_flag(key, value, cx);
                app.bump_expand(key);
            },
            cx,
        ),
    )
}

pub fn dropdown_row(
    app: &mut FlareVpnApp,
    label: &'static str,
    sub_label: Option<&'static str>,
    menu_id: crate::app::SettingsMenuId,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let open = app
        .settings_menu
        .as_ref()
        .is_some_and(|menu| menu.id == menu_id);
    let value = app.settings_menu_value(menu_id);

    row(
        label,
        sub_label,
        dropdown_trigger(
            app,
            menu_id.trigger_key(),
            value,
            open,
            move |app, event, window, cx| app.open_settings_menu(menu_id, event, window, cx),
            cx,
        ),
    )
}

pub fn number_row(
    app: &mut FlareVpnApp,
    label: &'static str,
    sub_label: Option<&'static str>,
    key: &'static str,
) -> AnyElement {
    let state = app.input(key);
    let focused = app.input_focused(state);

    row(label, sub_label, input_frame(key, state, focused, 96.0))
}

pub fn row_with_slider(
    app: &mut FlareVpnApp,
    label: &'static str,
    sub_label: Option<&'static str>,
    key: &'static str,
    min: i64,
    max: i64,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let value = app.setting_number(key);
    let sec_suffix = app.strings().ping_tab.sec;

    let control = div()
        .flex()
        .flex_grow(1.)
        .flex_basis(px(165.))
        .min_w(px(0.))
        .items_center()
        .gap(px(14.0))
        .child(slider(app, key, value, min, max, cx))
        .child(
            div()
                .flex_none()
                .min_w(px(52.0))
                .text_right()
                .text_size(px(13.0))
                .line_height(px(16.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(colors::TEXT_PRIMARY))
                .child(format!("{} {}", value, sec_suffix)),
        );

    row(label, sub_label, control)
}
