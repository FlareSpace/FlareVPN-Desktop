use std::cell::Cell;
use std::f32::consts::PI;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    canvas, div, ease_out_quint, img, point, prelude::*, px, rgb, rgba, Animation,
    AnimationExt as _, AnyElement, Bounds, Context, Focusable, FontWeight, ObjectFit, PathBuilder,
    Pixels, Point, SharedString, Window,
};

use crate::app::{FlareVpnApp, HomeDialog, HomeMenu, VpnStatus};
use crate::model;
use crate::theme as colors;
use crate::updater::UpdateStatus;

use super::obsidian::{
    artwork, button, glyph, gradient, icon_button_without_tooltip, progress_ring, shadow, TEXT,
};
use super::{
    app_menu, profile_editor, resize_borders, settings_screen, subscriptions, title_bar, toast,
};

pub fn render(
    app: &mut FlareVpnApp,
    window: &mut Window,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let viewport = window.viewport_size();
    let width: f32 = viewport.width.into();
    let compact = width <= 720.;
    let stacked = width <= 510.;
    let title_height = if stacked { 39. } else { 43. };
    let body_height = viewport.height - px(title_height + 2.);
    let side_width = if stacked {
        width - 2.
    } else if compact {
        (width * 0.39).max(230.)
    } else {
        316.
    };
    let workspace_height = if stacked {
        (body_height * 0.54).min(px(360.))
    } else {
        body_height
    };
    let sidebar_top = if stacked { workspace_height } else { px(0.) };
    let workspace_width = if stacked {
        viewport.width - px(2.)
    } else {
        viewport.width - px(side_width + 2.)
    };
    let focus = app.home_focus.clone();
    let maximized = window.is_maximized() || window.is_fullscreen();
    if window.focused(cx).is_none() {
        focus.focus(window, cx);
    }

    div()
        .id("flarevpn-root")
        .track_focus(&focus)
        .capture_key_down(cx.listener(|app, event: &gpui::KeyDownEvent, window, cx| {
            let key = &event.keystroke;
            if key.key == "escape" {
                if app.profile_editor.is_some() {
                    cx.stop_propagation();
                    app.close_profile_editor(window, cx);
                } else if app.settings_open {
                    cx.stop_propagation();
                    if matches!(app.home_dialog, Some(HomeDialog::Update)) {
                        app.close_home_dialog(window, cx);
                    } else if app.split_dialog.is_some() {
                        app.close_split_dialog(window, cx);
                    } else if app.settings_menu.is_some() {
                        app.close_settings_menu(cx);
                    } else if app.slider_drag.is_some() {
                        app.slider_released(cx);
                    } else {
                        app.close_settings(window, cx);
                    }
                } else if app.home_dialog.is_some() {
                    app.close_home_dialog(window, cx);
                } else {
                    app.close_home_menus(cx);
                }
            } else if key.key == "enter"
                && app.home_dialog.is_some()
                && ["dialog_name", "dialog_url", "dialog_source"]
                    .into_iter()
                    .any(|key| app.input(key).read(cx).focus_handle(cx).is_focused(window))
            {
                cx.stop_propagation();
                app.submit_home_dialog(window, cx);
            } else if key.key == "s"
                && (key.modifiers.control || key.modifiers.platform)
                && app.profile_editor.is_some()
            {
                cx.stop_propagation();
                app.save_profile_editor(window, cx);
            } else if key.key == "f"
                && (key.modifiers.control || key.modifiers.platform)
                && !app.settings_open
                && app.home_dialog.is_none()
            {
                cx.stop_propagation();
                app.input("profile_search")
                    .clone()
                    .update(cx, |state, cx| state.focus(window, cx));
            } else if key.key == "delete"
                && !key.modifiers.modified()
                && !app.settings_open
                && app.profile_editor.is_none()
                && app.home_dialog.is_none()
                && app.home_menu.is_none()
                && app.sub_menu.is_none()
                && app.profile_menu.is_none()
                && !app
                    .input("profile_search")
                    .read(cx)
                    .focus_handle(cx)
                    .is_focused(window)
            {
                if let Some(id) = app.hovered_profile.clone() {
                    cx.stop_propagation();
                    app.delete_profile(&id, cx);
                }
            }
        }))
        .on_click(cx.listener(|app, _, _, cx| app.close_home_menus(cx)))
        .relative()
        .flex()
        .flex_col()
        .size_full()
        .when(!maximized, |root| root.rounded(px(13.)))
        .overflow_hidden()
        .border_1()
        .border_color(rgb(0x48464b))
        .bg(rgb(0x121216))
        .text_color(rgb(TEXT))
        .text_size(px(13.))
        .font_family(app.font_family.clone())
        .child(title_bar::render(
            app.strings(),
            maximized,
            stacked,
            cx.listener(|app, _, window, cx| app.request_close(window, cx)),
        ))
        .child(
            div()
                .relative()
                .flex()
                .flex_1()
                .w_full()
                .min_h(px(0.))
                .when(stacked, |body| body.flex_col_reverse())
                .child(subscriptions::render(app, side_width, compact, stacked, cx))
                .child(workspace(
                    app,
                    compact,
                    stacked,
                    workspace_width,
                    workspace_height,
                    window,
                    cx,
                )),
        )
        .when(app.profile_editor.is_some(), |root| {
            root.child(
                div()
                    .absolute()
                    .inset_0()
                    .pt(px(title_height))
                    .flex()
                    .flex_col()
                    .occlude()
                    .child(profile_editor::render(app, compact, cx)),
            )
        })
        .when(app.settings_open, |root| {
            let screen = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .occlude()
                .capture_any_mouse_up(cx.listener(|app, _, _, cx| app.slider_released(cx)))
                .child(settings_screen::render(app, stacked, cx))
                .child(toast::home(app, px(0.), cx))
                .when_some(app.slider_overlay_view(cx), |root, overlay| {
                    root.child(overlay)
                });
            let exit = app.settings_exit_progress();
            if app.settings_closing && exit < 1. {
                window.request_animation_frame();
            }
            let panel = div()
                .flex()
                .flex_col()
                .size_full()
                .pt(px(title_height))
                .opacity(1. - ease_out_quint()(exit))
                .child(screen);
            root.child(div().absolute().inset_0().child(panel))
        })
        .when(app.settings_open, |root| {
            root.when_some(app.settings_menu_view(window, cx), |root, menu| {
                root.child(menu)
            })
            .when(matches!(app.home_dialog, Some(HomeDialog::Update)), |root| {
                root.when_some(app_menu::dialog(app, window, cx), |root, dialog| {
                    root.child(dialog)
                })
            })
        })
        .when(!app.settings_open, |root| {
            root.child(app_menu::menus(app, side_width, sidebar_top, window, cx))
                .when_some(app_menu::dialog(app, window, cx), |root, dialog| {
                    root.child(dialog)
                })
                .child(toast::home(app, body_height - workspace_height, cx))
        })
        .when(!maximized, |root| root.child(resize_borders::render()))
        .into_any_element()
}

fn workspace(
    app: &FlareVpnApp,
    compact: bool,
    stacked: bool,
    width: Pixels,
    height: Pixels,
    window: &Window,
    cx: &mut Context<FlareVpnApp>,
) -> impl IntoElement {
    let status = app.status;
    let landscape_height = height - px(43.);
    let reflection = artwork("reflection")
        .absolute()
        .top_0()
        .left_0()
        .w(width)
        .h(landscape_height);
    let reflection_opacity = |status| match status {
        VpnStatus::Connecting => 0.55,
        VpnStatus::Connected => 1.,
        _ => 0.,
    };
    let from = reflection_opacity(app.previous_status);
    let to = reflection_opacity(status);
    let reflection = if from != to && app.status_changed_at.elapsed() < Duration::from_millis(700) {
        reflection
            .with_animation(
                ("ember-reflection", app.status_anim_gen),
                Animation::new(Duration::from_millis(700)).with_easing(ease_out_quint()),
                move |element, delta| element.opacity(from + (to - from) * delta),
            )
            .into_any_element()
    } else {
        reflection.opacity(to).into_any_element()
    };

    div()
        .flex()
        .flex_1()
        .flex_col()
        .when(stacked, |panel| panel.flex_none().w_full().h(height))
        .min_w(px(0.))
        .min_h(px(0.))
        .bg(rgb(0x101014))
        .child(
            div()
                .relative()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .items_center()
                .justify_center()
                .overflow_hidden()
                .px(px(if stacked {
                    18.
                } else if compact {
                    16.
                } else {
                    28.
                }))
                .pb(px(if stacked { 0. } else { 6. }))
                .when(app.settings.background_image.is_none(), |panel| {
                    panel.child(
                        artwork("facets")
                            .absolute()
                            .top_0()
                            .left_0()
                            .w(width)
                            .h(landscape_height),
                    )
                })
                .when_some(app.settings.background_image.clone(), |panel, path| {
                    panel
                        .child(
                            img(std::path::PathBuf::from(path))
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        )
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .bg(gradient(180., 0x0b0a0e2e, 0x0b0a0ee6)),
                        )
                })
                .child(reflection)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .w_full()
                        .max_w(px(if compact { 345. } else { 366. }))
                        .child(status_indicator(app, cx.reduce_motion()))
                        .child(capsule(app, compact, window, cx))
                        .when_some(session(app, compact), |cluster, session| {
                            cluster.child(session)
                        }),
                ),
        )
        .child(footer(app, compact, window, cx))
}

fn status_indicator(app: &FlareVpnApp, reduce_motion: bool) -> impl IntoElement {
    const TRANSITION: Duration = Duration::from_millis(280);

    let indicator = div()
        .id("connection-status")
        .role(gpui::Role::Status)
        .relative()
        .w_full()
        .h(px(18.))
        .mb(px(20.))
        .overflow_hidden();

    if reduce_motion
        || app.previous_status == app.status
        || app.status_changed_at.elapsed() >= TRANSITION
    {
        return indicator.child(status_row(app, app.status));
    }

    indicator
        .child(status_row(app, app.previous_status).with_animation(
            ("connection-status-out", app.status_anim_gen),
            Animation::new(TRANSITION),
            |element, progress| {
                let exit = (progress / 0.35).min(1.);
                element.top(px(-6. * exit)).opacity(1. - exit)
            },
        ))
        .child(status_row(app, app.status).with_animation(
            ("connection-status-in", app.status_anim_gen),
            Animation::new(TRANSITION),
            |element, progress| {
                let enter = ((progress - 0.30) / 0.70).max(0.);
                let offset = 1. - enter;
                element.top(px(7. * offset * offset)).opacity(enter)
            },
        ))
}

fn status_row(app: &FlareVpnApp, status: VpnStatus) -> gpui::Div {
    let (dot, halo, label) = match status {
        VpnStatus::Disconnected => (0x88838c, 0xffffff06, 0xc3bec3),
        VpnStatus::Connecting | VpnStatus::Disconnecting => (
            colors::accent(),
            colors::accent_alpha(0x17),
            colors::accent(),
        ),
        VpnStatus::Connected => (0xa9d2b7, 0xa9d2b718, 0xc3dfca),
    };

    div()
        .absolute()
        .left_0()
        .right_0()
        .top_0()
        .h_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .justify_center()
        .text_size(px(14.))
        .line_height(px(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(label))
        .child(div().size(px(6.)).rounded_full().bg(rgb(dot)).shadow(
            if status == VpnStatus::Connected {
                vec![shadow(0., 0., 3., halo), shadow(0., 10., 0., 0xa9d2b73a)]
            } else {
                vec![shadow(0., 0., 3., halo)]
            },
        ))
        .child(app.language.status(status))
}

#[derive(Default)]
pub(crate) struct CapsuleMotion {
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    hovered: Cell<bool>,
    filtered_target: Cell<[f32; 3]>,
    lighting: Cell<[f32; 3]>,
    last_frame: Cell<Option<Instant>>,
}

impl CapsuleMotion {
    fn sample(&self, enabled: bool, window: &Window) -> [f32; 3] {
        if !enabled {
            self.filtered_target.set([0.; 3]);
            self.lighting.set([0.; 3]);
            self.last_frame.set(None);
            return [0.; 3];
        }

        let mouse = window.mouse_position();
        let target = self
            .bounds
            .get()
            .filter(|bounds| self.hovered.get() && bounds.contains(&mouse))
            .map_or([0.; 3], |bounds| {
                let x = f32::from(mouse.x - bounds.origin.x) / f32::from(bounds.size.width);
                let y = f32::from(mouse.y - bounds.origin.y) / f32::from(bounds.size.height);
                let edge = (mouse.x - bounds.origin.x)
                    .min(bounds.right() - mouse.x)
                    .min(mouse.y - bounds.origin.y)
                    .min(bounds.bottom() - mouse.y);
                let fade = (f32::from(edge) / 12.).clamp(0., 1.);
                let strength = fade * fade * (3. - 2. * fade);
                [(2. * x - 1.) * strength, (2. * y - 1.) * strength, strength]
            });
        let now = Instant::now();
        let dt = self
            .last_frame
            .replace(Some(now))
            .map_or(0.016, |last| (now - last).as_secs_f32().min(0.032));
        let step = dt / 0.085;
        let decay = (-step).exp();
        let mut filtered = self.filtered_target.get();
        let mut lighting = self.lighting.get();
        for ((filtered, lighting), target) in filtered.iter_mut().zip(&mut lighting).zip(target) {
            let input_delta = *filtered - target;
            let output_delta = *lighting - target;
            *filtered = target + input_delta * decay;
            *lighting = target + (output_delta + step * input_delta) * decay;
            if (*filtered - target).abs() < 0.002 && (*lighting - target).abs() < 0.002 {
                *filtered = target;
                *lighting = target;
            }
        }
        self.filtered_target.set(filtered);
        self.lighting.set(lighting);
        if filtered != target || lighting != target {
            window.request_animation_frame();
        } else {
            self.last_frame.set(None);
        }
        lighting
    }
}

const CAPSULE_SWITCH: Duration = Duration::from_millis(240);

fn capsule_info(
    app: &FlareVpnApp,
    compact: bool,
    connected: bool,
    reduce_motion: bool,
    name: SharedString,
    subtitle: Option<SharedString>,
) -> AnyElement {
    let text = |name: SharedString, subtitle: Option<SharedString>, overlay: bool| {
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .when(overlay, |column| {
                column.absolute().left_0().right_0().top_0()
            })
            .child(
                div()
                    .text_size(px(if compact { 17. } else { 20. }))
                    .line_height(px(23.))
                    .font_weight(FontWeight(620.))
                    .text_color(rgb(0xf5f0ec))
                    .truncate()
                    .child(name),
            )
            .when_some(subtitle, |column, subtitle| {
                column.child(
                    div()
                        .text_size(px(if compact { 10. } else { 10.5 }))
                        .line_height(px(14.))
                        .text_color(rgb(if connected { 0xc0ada7 } else { 0xaaa5ae }))
                        .truncate()
                        .child(subtitle),
                )
            })
    };

    let previous = app
        .previous_selection
        .as_ref()
        .filter(|(_, changed)| {
            subtitle.is_some() && !reduce_motion && changed.elapsed() < CAPSULE_SWITCH
        })
        .and_then(|(id, _)| app.find_profile(id));
    let Some(previous) = previous else {
        return text(name, subtitle, false)
            .flex_1()
            .min_w(px(0.))
            .into_any_element();
    };

    let key = SharedString::from(format!(
        "capsule-info-{}-{}",
        previous.id,
        app.selected_profile.as_deref().unwrap_or_default()
    ));
    div()
        .relative()
        .flex_1()
        .min_w(px(0.))
        .h(px(43.))
        .overflow_hidden()
        .child(
            text(
                SharedString::from(previous.name.clone()),
                Some(SharedString::from(model::profile_display(previous))),
                true,
            )
            .with_animation(
                SharedString::from(format!("{key}-out")),
                Animation::new(CAPSULE_SWITCH).with_easing(ease_out_quint()),
                |element, progress| {
                    let exit = (progress / 0.35).min(1.);
                    element.top(px(-6. * exit)).opacity(1. - exit)
                },
            ),
        )
        .child(text(name, subtitle, true).with_animation(
            SharedString::from(format!("{key}-in")),
            Animation::new(CAPSULE_SWITCH).with_easing(ease_out_quint()),
            |element, progress| {
                let enter = ((progress - 0.30) / 0.70).max(0.);
                let offset = 1. - enter;
                element.top(px(7. * offset * offset)).opacity(enter)
            },
        ))
        .into_any_element()
}

fn capsule(
    app: &FlareVpnApp,
    compact: bool,
    window: &Window,
    cx: &mut Context<FlareVpnApp>,
) -> impl IntoElement {
    let connected = app.status == VpnStatus::Connected;
    let pending = app.status == VpnStatus::Connecting;
    let profile = app
        .selected_profile
        .as_deref()
        .and_then(|id| app.find_profile(id));
    let name = profile
        .map(|p| p.name.as_str())
        .unwrap_or(app.strings().no_profile);
    let subtitle = profile.map(model::profile_display).unwrap_or_default();
    let action = match app.status {
        VpnStatus::Disconnected => app.strings().home.connect,
        VpnStatus::Connecting => app.strings().home.cancel,
        VpnStatus::Connected => app.strings().home.disconnect,
        VpnStatus::Disconnecting => "…",
    };
    let surface = match (connected, compact) {
        (true, true) => "capsule-lit-compact",
        (true, false) => "capsule-lit",
        (false, true) => "capsule-compact",
        (false, false) => "capsule",
    };
    let surface = artwork(surface).absolute().inset_0().size_full();
    let surface = if connected && app.status_changed_at.elapsed() < Duration::from_millis(650) {
        div()
            .absolute()
            .inset_0()
            .size_full()
            .child(
                artwork(if compact {
                    "capsule-compact"
                } else {
                    "capsule"
                })
                .absolute()
                .inset_0()
                .size_full(),
            )
            .child(surface.with_animation(
                ("capsule-warm", app.status_anim_gen),
                Animation::new(Duration::from_millis(650)).with_easing(ease_out_quint()),
                |element, delta| element.opacity(delta),
            ))
            .into_any_element()
    } else {
        surface.into_any_element()
    };
    let disc = if connected {
        "disc-lit"
    } else if pending {
        "disc-pending"
    } else {
        "disc-idle"
    };
    let icon_color = if connected {
        0x342219
    } else {
        colors::accent()
    };
    let power = div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(if compact { 57. } else { 65. }))
        .rounded_full()
        .shadow(if connected {
            vec![
                shadow(3., 10., 0., 0x00000066),
                shadow(0., 18., 0., colors::accent_alpha(0x28)),
            ]
        } else {
            vec![shadow(3., 8., 0., 0x00000066)]
        })
        .child(artwork(disc).absolute().inset_0().size_full())
        .child(glyph("power", 27., icon_color));

    let power = if connected && app.status_changed_at.elapsed() < Duration::from_millis(550) {
        power
            .with_animation(
                ("kindle", app.status_anim_gen),
                Animation::new(Duration::from_millis(550)).with_easing(ease_out_quint()),
                |element, delta| element.opacity(0.75 + 0.25 * delta),
            )
            .into_any_element()
    } else {
        power.into_any_element()
    };

    let animate = profile.is_some() && !cx.reduce_motion();
    let [x, y, strength] = app.capsule_motion.sample(animate, window);
    let bounds = app.capsule_motion.bounds.clone();
    let face = div()
        .relative()
        .flex()
        .items_center()
        .size_full()
        .rounded_full()
        .gap(px(if compact { 10. } else { 15. }))
        .pl(px(if compact { 10. } else { 12. }))
        .pr(px(if compact { 12. } else { 21. }))
        .shadow(vec![
            shadow(17., 30., -12., 0x000000cc),
            shadow(4., 8., 0., 0x00000066),
        ])
        .child(surface)
        .when(strength > 0., |face| {
            face.children(
                [
                    (90., strength + x),
                    (270., strength - x),
                    (180., strength + y),
                    (0., strength - y),
                ]
                .map(|(angle, intensity)| {
                    div()
                        .absolute()
                        .inset(px(1.))
                        .rounded_full()
                        .bg(gradient(
                            angle,
                            colors::accent_alpha(0x28),
                            colors::accent_alpha(0x00),
                        ))
                        .opacity(0.5 * intensity.clamp(0., 2.))
                }),
            )
        })
        .when(pending && !cx.reduce_motion(), |element| {
            element.child(connection_trail(app.status_anim_gen))
        })
        .child(power)
        .child(capsule_info(
            app,
            compact,
            connected,
            cx.reduce_motion(),
            SharedString::from(name.to_owned()),
            profile.map(|_| SharedString::from(subtitle)),
        ));
    button("connection-capsule")
        .aria_label(action)
        .relative()
        .flex_none()
        .w_full()
        .h(px(if compact { 78. } else { 90. }))
        .rounded_full()
        .when(profile.is_none(), |button| {
            button.tab_stop(false).cursor(gpui::CursorStyle::Arrow)
        })
        .when(profile.is_some(), |button| {
            button.on_click(cx.listener(|app, _, _, cx| app.toggle_connection(cx)))
        })
        .when(animate, |button| {
            button
                .on_hover(cx.listener(|app, hovered, _, cx| {
                    app.capsule_motion.hovered.set(*hovered);
                    cx.notify();
                }))
                .on_mouse_move(cx.listener(|_, _, _, cx| cx.notify()))
        })
        .child(
            div()
                .size_full()
                .when(animate, |wrapper| {
                    wrapper.on_children_prepainted(move |children, _, _| {
                        bounds.set(children.first().copied());
                    })
                })
                .child(div().size_full().child(face)),
        )
}

fn connection_trail(generation: u64) -> impl IntoElement {
    div().absolute().inset(px(1.5)).with_animation(
        ("connection-trail", generation),
        Animation::new(Duration::from_millis(1650)).repeat(),
        |element, delta| {
            element.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let width: f32 = bounds.size.width.into();
                        let radius: f32 = f32::from(bounds.size.height) / 2.;
                        let straight = width - 2. * radius;
                        let length = 2. * straight + 2. * PI * radius;
                        for (fraction, color) in [
                            (0.20, colors::accent_alpha(0x55)),
                            (0.05, colors::accent_alpha(0xff)),
                        ] {
                            let mut path = PathBuilder::stroke(px(1.5));
                            for step in 0..=48 {
                                let offset = (delta - fraction * (1. - step as f32 / 48.)) * length;
                                let on_edge =
                                    capsule_point(offset.rem_euclid(length), straight, radius);
                                let point = bounds.origin + on_edge;
                                if step == 0 {
                                    path.move_to(point);
                                } else {
                                    path.line_to(point);
                                }
                            }
                            if let Ok(path) = path.build() {
                                window.paint_path(path, rgba(color));
                            }
                        }
                    },
                )
                .size_full(),
            )
        },
    )
}

fn capsule_point(distance: f32, straight: f32, radius: f32) -> Point<Pixels> {
    let arc = PI * radius;
    let (x, y) = if distance < straight {
        (radius + distance, 0.)
    } else if distance < straight + arc {
        let angle = (distance - straight) / radius;
        (
            radius + straight + radius * angle.sin(),
            radius - radius * angle.cos(),
        )
    } else if distance < 2. * straight + arc {
        (radius + 2. * straight + arc - distance, 2. * radius)
    } else {
        let angle = (distance - 2. * straight - arc) / radius;
        (radius - radius * angle.sin(), radius + radius * angle.cos())
    };
    point(px(x), px(y))
}

fn session(app: &FlareVpnApp, compact: bool) -> Option<AnyElement> {
    const REVEAL_DURATION: Duration = Duration::from_millis(460);
    if app.status != VpnStatus::Connected {
        return None;
    }

    let t = &app.strings().home;
    let elapsed = app
        .connected_at
        .map_or(0, |started| started.elapsed().as_secs());
    let clock = format!(
        "{:02}:{:02}:{:02}",
        elapsed / 3600,
        elapsed / 60 % 60,
        elapsed % 60
    );
    let metrics = div()
        .pt(px(30.))
        .flex_none()
        .w_full()
        .px(px(if compact { 0. } else { 12. }))
        .flex()
        .children(
            [
                (
                    "download",
                    t.download,
                    crate::traffic::speed_text(app.download_speed),
                    Some(t.speed_unit),
                ),
                (
                    "upload",
                    t.upload,
                    crate::traffic::speed_text(app.upload_speed),
                    Some(t.speed_unit),
                ),
                ("clock", t.session, clock, None),
            ]
            .into_iter()
            .enumerate()
            .map(|(index, (icon, label, value, unit))| {
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .items_center()
                    .gap(px(5.))
                    .when(index > 0, |cell| {
                        cell.border_l_1().border_color(rgba(0xffffff0c))
                    })
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_size(px(if compact { 9. } else { 10. }))
                            .line_height(px(13.))
                            .text_color(rgb(0x96919a))
                            .child(glyph(icon, 12., 0xa7a0a6))
                            .child(label),
                    )
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(4.))
                            .text_size(px(if compact { 13. } else { 15. }))
                            .line_height(px(19.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0xdfdbda))
                            .child(value)
                            .when_some(unit, |line, unit| {
                                line.child(
                                    div()
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(rgb(0xa19aa1))
                                        .child(unit),
                                )
                            }),
                    )
            }),
        );
    if app.status_changed_at.elapsed() >= REVEAL_DURATION {
        return Some(metrics.into_any_element());
    }

    Some(
        div()
            .w_full()
            .overflow_hidden()
            .child(metrics)
            .with_animation(
                ("session-reveal", app.status_anim_gen),
                Animation::new(REVEAL_DURATION).with_easing(ease_out_quint()),
                |element, progress| element.h(px(67. * progress)).opacity(progress),
            )
            .into_any_element(),
    )
}

fn footer(
    app: &FlareVpnApp,
    compact: bool,
    window: &Window,
    cx: &mut Context<FlareVpnApp>,
) -> impl IntoElement {
    let mode_menu = app_menu::mode_menu(app, window, cx);
    div()
        .flex()
        .flex_none()
        .h(px(43.))
        .items_center()
        .justify_end()
        .pr(px(14.))
        .gap(px(if compact { 7. } else { 13. }))
        .border_t_1()
        .border_color(rgba(0xffffff0c))
        .bg(rgba(0x151419b8))
        .text_size(px(11.))
        .children(update_badge(app, compact, cx))
        .child(
            div()
                .relative()
                .child(
                    button("connection-mode")
                        .aria_label(app.strings().home.connection_mode)
                        .aria_expanded(app.home_menu == Some(HomeMenu::Mode))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .px(px(7.))
                        .py(px(5.))
                        .rounded(px(5.))
                        .text_color(rgb(0xb8b2ba))
                        .cursor_pointer()
                        .hover(|style| style.bg(rgba(0xffffff08)).text_color(rgb(0xeeeeee)))
                        .on_click(cx.listener(|app, _, _, cx| {
                            cx.stop_propagation();
                            app.toggle_home_menu(HomeMenu::Mode, cx);
                        }))
                        .child(glyph(app.tunnel_mode.icon(), 13., 0xb8b2ba))
                        .child(app.tunnel_mode.label(app.strings()))
                        .child(glyph("chev", 10., 0xb8b2ba)),
                )
                .children(mode_menu),
        )
        .child(
            div()
                .relative()
                .child(
                    icon_button_without_tooltip(
                        "app-menu-trigger",
                        app.strings().home.menu,
                        28.,
                        27.,
                    )
                    .aria_expanded(app.home_menu == Some(HomeMenu::App))
                    .bg(rgba(0xffffff06))
                    .border_1()
                    .border_color(rgba(0xffffff09))
                    .on_click(cx.listener(|app, _, _, cx| {
                        cx.stop_propagation();
                        app.toggle_home_menu(HomeMenu::App, cx);
                    }))
                    .child(glyph("more", 16., 0xa6a2a8)),
                )
                .children(app_menu::settings_menu(app, window, cx)),
        )
}

fn update_badge(
    app: &FlareVpnApp,
    compact: bool,
    cx: &mut Context<FlareVpnApp>,
) -> Option<AnyElement> {
    if !app.update_status.show_footer_badge() {
        return None;
    }

    let progress = app.update_status.progress();
    let label = match &app.update_status {
        UpdateStatus::Available(release) => {
            if compact {
                format!("v{}", release.version)
            } else {
                format!("{}%", (progress * 100.).round() as u32)
            }
        }
        UpdateStatus::Downloading { .. } => {
            format!("{}%", (progress * 100.).round().clamp(0., 100.) as u32)
        }
        UpdateStatus::Verifying { .. }
        | UpdateStatus::ReadyToInstall { .. }
        | UpdateStatus::Installing { .. } => "100%".to_string(),
        _ => return None,
    };

    Some(
        button("footer-update-progress")
            .aria_label(app.strings().updates.dialog_title)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .h(px(26.))
            .px(px(9.))
            .rounded_full()
            .border_1()
            .border_color(rgba(colors::accent_alpha(0x45)))
            .bg(rgba(colors::accent_alpha(0x16)))
            .text_size(px(11.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(colors::accent()))
            .hover(|style| style.bg(rgba(colors::accent_alpha(0x28))))
            .on_click(cx.listener(|app, _, window, cx| {
                cx.stop_propagation();
                app.open_home_dialog(HomeDialog::Update, window, cx);
            }))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .size(px(16.))
                    .child(progress_ring(progress, 16., 2.2, colors::accent()).size_full()),
            )
            .child(label)
            .into_any_element(),
    )
}
