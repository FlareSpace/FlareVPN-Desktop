use std::collections::HashMap;
use std::time::Duration;

use gpui::{
    div, ease_out_quint, prelude::*, px, relative, rgb, rgba, svg, Animation, AnimationExt as _,
    AnyElement, ClickEvent, Context, FontWeight, SharedString, Transformation,
};
use gpui_base::{Scrollbar, ScrollbarMode};

use crate::app::{FlareVpnApp, HomeMenu, PingState, VpnStatus};
use crate::i18n::Language;
use crate::model::{self, Profile, Subscription};
use crate::ping::PingOutcome;
use crate::settings::PingDisplayStyle;
use crate::theme as colors;

use super::obsidian::{button, glyph, gradient, icon_button, icon_button_without_tooltip, shadow};

const ROW_STEP: f32 = 49.;
const ROW_HEIGHT: f32 = 47.;
const EXPAND_DURATION: Duration = Duration::from_millis(200);
const SELECTION_DURATION: Duration = Duration::from_millis(180);
const PING_DOT_CYCLE: Duration = Duration::from_millis(900);
const PING_REVEAL: Duration = Duration::from_millis(220);
/// Every animation frame re-lays out the whole window, so per-row ping
/// animations are dropped once the profile list renders more rows than this;
/// result updates keep flowing through coalesced repaints instead.
const MAX_ANIMATED_ROWS: usize = 40;
const PING_GOOD: u32 = 0x8fd4a2;
const PING_MEDIUM: u32 = 0xe6c07a;
const PING_BAD: u32 = 0xe07a72;

pub fn render(
    app: &FlareVpnApp,
    width: f32,
    compact: bool,
    stacked: bool,
    cx: &mut Context<FlareVpnApp>,
) -> impl IntoElement {
    let t = app.strings();
    let input = app.input("profile_search");
    let query = input.read(cx).value().trim().to_lowercase();
    let searching = !query.is_empty();
    let mut visible_cards = Vec::new();
    let mut rendered_rows = 0usize;
    for subscription in &app.subscriptions {
        let title_matches = searching
            && subscription_name(app, subscription)
                .to_lowercase()
                .contains(&query);
        let mut profiles: Vec<_> = if !searching || title_matches {
            subscription.profiles.iter().collect()
        } else {
            subscription
                .profiles
                .iter()
                .filter(|profile| {
                    profile.name.to_lowercase().contains(&query)
                        || model::profile_display(profile)
                            .to_lowercase()
                            .contains(&query)
                })
                .collect()
        };
        if app.settings.ping_sort_reachable {
            sort_reachable_first(&mut profiles, &app.ping_results);
        }
        let expanded = if searching {
            !app.search_collapsed.contains(&subscription.id)
        } else {
            app.is_subscription_expanded(&subscription.id)
        };
        if !searching || title_matches || !profiles.is_empty() {
            if expanded {
                rendered_rows += app.profile_page(&subscription.id).min(profiles.len());
            }
            visible_cards.push((subscription, profiles, expanded));
        }
    }
    let animate_rows = rendered_rows <= MAX_ANIMATED_ROWS;
    let cards: Vec<_> = visible_cards
        .into_iter()
        .map(|(subscription, profiles, expanded)| {
            card(
                app,
                subscription,
                &profiles,
                expanded,
                searching,
                animate_rows,
                cx,
            )
        })
        .collect();

    let remote_count = app
        .subscriptions
        .iter()
        .filter(|sub| !sub.is_virtual())
        .count();
    let profile_count = app.subscriptions.iter().map(|sub| sub.profiles.len()).sum();
    let empty = cards.is_empty();
    let scroll = &app.profile_scroll;

    div()
        .relative()
        .flex()
        .flex_none()
        .flex_col()
        .w(px(width))
        .min_h(px(0.))
        .when(stacked, |panel| {
            panel.flex_1().border_t_1().border_color(rgb(0x454047))
        })
        .when(!stacked, |panel| {
            panel.border_r_1().border_color(rgb(0x0a0a0c))
        })
        .bg(gradient(155., 0x1d1c21ff, 0x17171bff))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .pt(px(if stacked {
                    12.
                } else if compact {
                    17.
                } else {
                    20.
                }))
                .pb(px(if compact { 12. } else { 13. }))
                .px(px(if compact { 13. } else { 19. }))
                .child(
                    div()
                        .text_size(px(17.))
                        .line_height(px(22.))
                        .font_weight(FontWeight(620.))
                        .child(t.profiles),
                )
                .child(
                    icon_button("add-profile", t.home.add_profile, 28., 28.)
                        .aria_expanded(app.home_menu == Some(HomeMenu::Add))
                        .group("add-profile")
                        .bg(rgba(0xffffff08))
                        .border_1()
                        .border_color(rgba(0xffffff0c))
                        .on_click(cx.listener(|app, _, _, cx| {
                            cx.stop_propagation();
                            if !app.importing {
                                app.toggle_home_menu(HomeMenu::Add, cx);
                            }
                        }))
                        .child(
                            glyph(
                                if app.importing { "refresh" } else { "plus" },
                                16.,
                                0xe0d9d7,
                            )
                            .group_hover("add-profile", |style| {
                                style.text_color(rgb(colors::accent()))
                            }),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(34.))
                .gap(px(8.))
                .px(px(10.))
                .mx(px(if compact { 12. } else { 17. }))
                .mb(px(if compact { 13. } else { 17. }))
                .rounded(px(7.))
                .border_1()
                .border_color(rgba(if app.input_focused(input) {
                    colors::accent_alpha(0x5f)
                } else {
                    0xffffff0a
                }))
                .bg(rgba(0x10101480))
                .text_size(px(12.))
                .line_height(px(16.))
                .child(glyph("search", 15., 0x858189))
                .child(div().flex_1().min_w(px(0.)).child(input.clone())),
        )
        .child(
            div()
                .relative()
                .flex_1()
                .min_h(px(0.))
                .child(
                    div()
                        .id("profile-list")
                        .track_scroll(scroll)
                        .flex()
                        .flex_col()
                        .size_full()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .gap(px(9.))
                        .pl(px(if compact { 9. } else { 13. }))
                        .pr(px(if compact { 19. } else { 23. }))
                        .pb(px(if compact { 12. } else { 15. }))
                        .on_scroll(cx.listener(|app, _, _, cx| {
                            app.hovered_profile = None;
                            app.close_sub_menu(cx);
                            app.close_profile_menu(cx);
                        }))
                        .children(cards)
                        .when(empty, |list| {
                            list.child(
                                div()
                                    .flex_none()
                                    .px(px(10.))
                                    .py(px(18.))
                                    .text_center()
                                    .text_size(px(12.))
                                    .text_color(rgb(0xa29ca5))
                                    .child(if query.is_empty() {
                                        t.no_profiles
                                    } else {
                                        t.home.no_results
                                    }),
                            )
                        }),
                )
                .child(
                    Scrollbar::vertical(scroll)
                        .mode(ScrollbarMode::Always)
                        .styles(|styles| {
                            styles.thumb(|thumb| thumb.bg(rgb(0x4a464d)).width(px(5.)))
                        }),
                ),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .h(px(if stacked { 34. } else { 43. }))
                .items_center()
                .justify_between()
                .px(px(17.))
                .border_t_1()
                .border_color(rgba(0xffffff08))
                .text_size(px(11.))
                .text_color(rgb(0x928d96))
                .child(count_label(app.language, remote_count, true))
                .child(div().text_color(rgb(0xa39da4)).child(count_label(
                    app.language,
                    profile_count,
                    false,
                ))),
        )
}

fn count_label(language: Language, count: usize, subscriptions: bool) -> String {
    let forms = match (language, subscriptions) {
        (Language::En, true) => ["subscription", "subscriptions", "subscriptions"],
        (Language::En, false) => ["profile", "profiles", "profiles"],
        (Language::Ru, true) => ["подписка", "подписки", "подписок"],
        (Language::Ru, false) => ["профиль", "профиля", "профилей"],
    };
    let form = match language {
        Language::En => usize::from(count != 1),
        Language::Ru if (11..=14).contains(&(count % 100)) => 2,
        Language::Ru => match count % 10 {
            1 => 0,
            2..=4 => 1,
            _ => 2,
        },
    };
    format!("{count} {}", forms[form])
}

fn subscription_name<'a>(app: &FlareVpnApp, subscription: &'a Subscription) -> &'a str {
    if subscription.is_virtual() {
        app.strings().server_list
    } else {
        &subscription.name
    }
}

fn card(
    app: &FlareVpnApp,
    sub: &Subscription,
    profiles: &[&Profile],
    expanded: bool,
    searching: bool,
    animate_rows: bool,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let active = sub
        .profiles
        .iter()
        .any(|p| Some(p.id.as_str()) == app.selected_profile.as_deref());
    let page = app.profile_page(&sub.id).min(profiles.len());
    let id = sub.id.clone();

    let chevron = glyph("chev", 14., 0x96919a);
    let angle = |open| {
        if open {
            0.
        } else {
            -std::f32::consts::FRAC_PI_2
        }
    };
    let rotation = |angle| Transformation::rotate(gpui::radians(angle));
    let animated = !searching && app.expand_animating(&id);
    let chevron = if animated {
        let from = angle(!expanded);
        let to = angle(expanded);
        chevron
            .with_animation(
                ("subscription-chevron", app.expand_gen(&id)),
                Animation::new(SELECTION_DURATION).with_easing(ease_out_quint()),
                move |icon, delta| icon.with_transformation(rotation(from + (to - from) * delta)),
            )
            .into_any_element()
    } else {
        chevron
            .with_transformation(rotation(angle(expanded)))
            .into_any_element()
    };

    let mut element = div()
        .id(SharedString::from(format!("subscription-{id}")))
        .flex()
        .flex_col()
        .flex_none()
        .min_w(px(0.))
        .rounded(px(10.))
        .border_1()
        .border_color(rgba(0xffffff0d))
        .bg(gradient(155., 0x28262bff, 0x222126ff))
        .shadow(vec![shadow(3., 8., 0., 0x00000022)])
        .overflow_hidden()
        .child(
            div()
                .absolute()
                .left(px(5.))
                .right(px(5.))
                .top_0()
                .h(px(1.))
                .bg(rgba(if active { 0xffffff20 } else { 0xffffff17 })),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .py(px(8.))
                .pl(px(10.))
                .pr(px(8.))
                .child(
                    button("toggle")
                        .aria_expanded(expanded)
                        .flex()
                        .flex_1()
                        .min_w(px(0.))
                        .items_center()
                        .gap(px(6.))
                        .py(px(4.))
                        .text_size(px(12.))
                        .line_height(px(19.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .on_click(
                            cx.listener(move |app, _, _, cx| app.toggle_subscription(&id, cx)),
                        )
                        .child(chevron)
                        .child(
                            div()
                                .truncate()
                                .child(subscription_name(app, sub).to_owned()),
                        ),
                )
                .child(subscription_actions(app, sub, animate_rows, cx)),
        )
        .when_some(usage(app, sub), |card, usage| card.child(usage));

    if !profiles.is_empty() && (expanded || animated) {
        let visible = &profiles[..page];
        let remaining = profiles.len() - visible.len();
        let rows = profile_rows(app, visible, animate_rows, cx);
        let row_count = visible.len() + usize::from(remaining > 0);
        if animated {
            let height = 9. + ROW_STEP * row_count as f32;
            element = element.child(div().overflow_hidden().child(rows).with_animation(
                ("subscription-expand", app.expand_gen(&sub.id)),
                Animation::new(EXPAND_DURATION).with_easing(ease_out_quint()),
                move |element, delta| {
                    let fraction = if expanded { delta } else { 1. - delta };
                    element.h(px(height * fraction)).opacity(fraction)
                },
            ));
        } else {
            element = element.child(rows);
        }
        if remaining > 0 {
            element = element.child(show_more_row(app, &sub.id, remaining, cx));
        }
    }

    element.into_any_element()
}

fn show_more_row(
    app: &FlareVpnApp,
    subscription_id: &str,
    remaining: usize,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    let id = subscription_id.to_owned();
    let label = format!("{} ({remaining})", app.strings().home.show_more);
    button(SharedString::from(format!("show-more-{subscription_id}")))
        .flex()
        .flex_none()
        .h(px(34.))
        .mx(px(5.))
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .text_size(px(11.5))
        .text_color(rgb(0xa29ca5))
        .cursor_pointer()
        .hover(|style| style.bg(rgba(0xffffff07)).text_color(rgb(colors::accent())))
        .on_click(cx.listener(move |app, _, _, cx| app.show_more_profiles(&id, cx)))
        .child(label)
        .into_any_element()
}

fn subscription_actions(
    app: &FlareVpnApp,
    sub: &Subscription,
    animate: bool,
    cx: &mut Context<FlareVpnApp>,
) -> impl IntoElement {
    let home = &app.strings().home;
    let refreshing = app.refreshing.contains(&sub.id);
    let pinging = sub
        .profiles
        .iter()
        .any(|p| matches!(app.ping_results.get(&p.id), Some(PingState::Loading)));
    let refresh_id = sub.id.clone();
    let ping_id = sub.id.clone();
    let more_id = sub.id.clone();

    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(1.))
        .when(!sub.is_virtual(), |tools| {
            tools.child(
                icon_button_without_tooltip("refresh", home.refresh_subscription, 25., 26.)
                    .group("refresh")
                    .on_click(cx.listener(move |app, _, _, cx| {
                        app.refresh_subscription(refresh_id.clone(), cx)
                    }))
                    .child(action_icon("refresh", refreshing, true, animate)),
            )
        })
        .child(
            icon_button_without_tooltip("ping", home.check_ping, 25., 26.)
                .group("gauge")
                .when(!pinging, |button| {
                    button.on_click(
                        cx.listener(move |app, _, _, cx| app.ping_subscription(&ping_id, cx)),
                    )
                })
                .child(action_icon("gauge", pinging, false, animate)),
        )
        .child(
            icon_button_without_tooltip("more", home.subscription_menu, 25., 26.)
                .group("more")
                .aria_expanded(
                    app.sub_menu
                        .as_ref()
                        .is_some_and(|menu| menu.subscription_id == sub.id),
                )
                .on_click(cx.listener(move |app, event: &ClickEvent, window, cx| {
                    cx.stop_propagation();
                    let position = event.position();
                    let viewport = window.viewport_size();
                    app.open_sub_menu(
                        &more_id,
                        gpui::point(
                            (position.x + px(12.) - px(185.)).max(px(8.)),
                            (position.y + px(18.)).min(viewport.height - px(125.)),
                        ),
                        cx,
                    );
                }))
                .child(action_icon("more", false, false, animate)),
        )
}

fn action_icon(name: &'static str, busy: bool, spin: bool, animate: bool) -> AnyElement {
    let icon = glyph(name, 15., 0x97939b)
        .group_hover(name, |style| style.text_color(rgb(colors::accent())));
    if !busy {
        return icon.into_any_element();
    }
    if !animate {
        return icon.text_color(rgb(colors::accent())).into_any_element();
    }
    if spin {
        return icon
            .with_animation(
                name,
                Animation::new(Duration::from_millis(850)).repeat(),
                |icon, delta| {
                    icon.with_transformation(Transformation::rotate(gpui::radians(
                        delta * std::f32::consts::TAU,
                    )))
                },
            )
            .into_any_element();
    }
    icon.with_animation(
        name,
        Animation::new(Duration::from_millis(1400)).repeat(),
        |icon, delta| {
            let wave = 0.5 + 0.5 * (delta * std::f32::consts::TAU).cos();
            icon.opacity(0.55 + 0.45 * wave)
        },
    )
    .into_any_element()
}

fn usage(app: &FlareVpnApp, sub: &Subscription) -> Option<impl IntoElement> {
    let has_traffic = sub.total == 0 || (sub.total > 0 && sub.upload >= 0 && sub.download >= 0);
    let has_expiry = sub.expire > 0;
    let has_interval = sub.update_interval > 0;
    if sub.is_virtual() || !(has_traffic || has_expiry || has_interval) {
        return None;
    }

    let t = app.strings();
    let interval = has_interval.then(|| match (app.language, sub.update_interval) {
        (Language::Ru, seconds) if seconds >= 3600 => format!("{} ч.", seconds / 3600),
        (Language::Ru, seconds) => format!("{} мин.", (seconds / 60).max(1)),
        _ => model::format_interval(sub.update_interval),
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .pt(px(2.))
            .pb(px(13.))
            .px(px(13.))
            .when(has_traffic, |usage| usage.child(traffic(app, sub)))
            .when(has_expiry || has_interval, |usage| {
                usage.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_between()
                        .gap(px(5.))
                        .text_size(px(10.))
                        .line_height(px(13.))
                        .text_color(rgb(0x9e99a2))
                        .when(has_expiry, |meta| {
                            meta.child(format!(
                                "{}: {}",
                                t.expires,
                                model::format_expiry(sub.expire)
                            ))
                        })
                        .when_some(interval, |meta, interval| {
                            meta.child(format!("{}: {interval}", t.update))
                        }),
                )
            }),
    )
}

fn traffic(app: &FlareVpnApp, sub: &Subscription) -> impl IntoElement {
    let t = app.strings();
    let (remaining, total, fraction) =
        model::traffic_remaining(sub.upload, sub.download, sub.total);
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_baseline()
                .justify_between()
                .gap(px(6.))
                .when(sub.total > 0, |row| row.mb(px(8.)))
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(0xa7a2a9))
                        .child(t.home.traffic_remaining),
                )
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(4.))
                        .whitespace_nowrap()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(if sub.total == 0 {
                            "∞".into()
                        } else {
                            remaining
                        })
                        .when(sub.total > 0, |amount| {
                            amount.child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::NORMAL)
                                    .text_color(rgb(0x969199))
                                    .child(format!("/ {total}")),
                            )
                        }),
                ),
        )
        .when(sub.total > 0, |traffic| {
            traffic.child(
                div()
                    .id("traffic-remaining")
                    .role(gpui::Role::ProgressIndicator)
                    .aria_label(t.home.traffic_remaining)
                    .aria_min_numeric_value(0.)
                    .aria_max_numeric_value(100.)
                    .aria_numeric_value(f64::from(fraction) * 100.)
                    .h(px(4.))
                    .w_full()
                    .rounded(px(3.))
                    .bg(rgb(0x141317))
                    .child(
                        div()
                            .w(relative(fraction))
                            .h_full()
                            .rounded(px(3.))
                            .bg(gradient(
                                90.,
                                colors::accent_alpha(0xff),
                                colors::accent_alpha(0x99),
                            )),
                    ),
            )
        })
}

fn profile_rows(
    app: &FlareVpnApp,
    profiles: &[&Profile],
    animate: bool,
    cx: &mut Context<FlareVpnApp>,
) -> impl IntoElement {
    let selection = profiles
        .iter()
        .position(|p| Some(p.id.as_str()) == app.selected_profile.as_deref());
    let highlight = selection.map(|index| {
        let top = 5. + index as f32 * ROW_STEP;
        let highlight = div()
            .absolute()
            .left(px(5.))
            .right(px(5.))
            .top(px(top))
            .h(px(ROW_HEIGHT))
            .rounded(px(6.))
            .border_1()
            .border_color(rgba(colors::accent_alpha(0x25)))
            .bg(gradient(
                100.,
                colors::accent_alpha(0x33),
                colors::accent_alpha(0x18),
            ))
            .child(
                div()
                    .absolute()
                    .left(px(-1.))
                    .top(px(9.))
                    .bottom(px(9.))
                    .w(px(2.))
                    .rounded(px(2.))
                    .bg(rgb(colors::accent()))
                    .shadow(vec![shadow(0., 7., 0., colors::accent_alpha(0x32))]),
            );
        if let Some((previous, changed)) = &app.previous_selection {
            if changed.elapsed() < SELECTION_DURATION {
                let from = profiles
                    .iter()
                    .position(|p| &p.id == previous)
                    .map(|from| 5. + from as f32 * ROW_STEP);
                return highlight
                    .with_animation(
                        SharedString::from(format!("profile-selection-{}", profiles[index].id)),
                        Animation::new(SELECTION_DURATION).with_easing(ease_out_quint()),
                        move |element, delta| {
                            if let Some(from) = from {
                                element.top(px(from + (top - from) * delta))
                            } else {
                                element.opacity(delta)
                            }
                        },
                    )
                    .into_any_element();
            }
        }
        highlight.into_any_element()
    });
    let rows = profiles
        .iter()
        .map(|profile| profile_row(app, profile, animate, cx))
        .collect::<Vec<_>>();
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_none()
        .p(px(5.))
        .gap(px(2.))
        .border_t_1()
        .border_color(rgba(0xffffff0b))
        .when_some(highlight, |list, highlight| list.child(highlight))
        .children(rows)
}

fn profile_row(
    app: &FlareVpnApp,
    profile: &Profile,
    animate: bool,
    cx: &mut Context<FlareVpnApp>,
) -> impl IntoElement {
    let selected = Some(profile.id.as_str()) == app.selected_profile.as_deref();
    let id = profile.id.clone();
    let click_id = id.clone();
    let chain_id = id.clone();
    let ping_id = id.clone();
    let hover_id = id.clone();
    let debug_id = id.clone();
    let ping_state = app.ping_results.get(&profile.id);
    let chain_position = app.chain_position(&profile.id);
    let app_ping_label = app.strings().home.check_ping;
    button(SharedString::from(format!("profile-row-{}", profile.id)))
        .debug_selector(move || format!("profile-row-{debug_id}"))
        .aria_toggled(if selected {
            gpui::Toggled::True
        } else {
            gpui::Toggled::False
        })
        .flex()
        .flex_none()
        .h(px(ROW_HEIGHT))
        .items_center()
        .gap(px(9.))
        .px(px(10.))
        .rounded(px(6.))
        .cursor_pointer()
        .when(!selected, |row| {
            row.hover(|style| style.bg(rgba(0xffffff07)))
        })
        .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
        .on_hover(cx.listener(move |app, hovered, _, _| {
            if *hovered {
                app.hovered_profile = Some(hover_id.clone());
            } else if app.hovered_profile.as_deref() == Some(hover_id.as_str()) {
                app.hovered_profile = None;
            }
        }))
        .on_click(cx.listener(move |app, event: &gpui::ClickEvent, _, cx| {
            if app.settings.ping_modifier.active(&event.modifiers()) {
                app.ping_profile(&click_id, cx);
            } else {
                app.select_profile(&click_id, cx);
            }
        }))
        .on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(move |app, event: &gpui::MouseDownEvent, window, cx| {
                cx.stop_propagation();
                if app.settings.chain_modifier.active(&event.modifiers) {
                    app.toggle_chain_profile(&chain_id, cx);
                    return;
                }
                let viewport = window.viewport_size();
                let origin = gpui::point(
                    event.position.x.min(viewport.width - px(193.)).max(px(8.)),
                    event.position.y.min(viewport.height - px(120.)).max(px(8.)),
                );
                app.open_profile_menu(&chain_id, origin, cx);
            }),
        )
        .when_some(chain_position, |row, index| {
            row.child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(16.))
                    .rounded_full()
                    .bg(rgba(colors::accent_alpha(0x24)))
                    .text_color(rgb(colors::accent()))
                    .text_size(px(9.5))
                    .line_height(px(11.))
                    .child((index + 1).to_string()),
            )
        })
        .child(
            div()
                .flex()
                .flex_1()
                .min_w(px(0.))
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.5))
                        .line_height(px(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(if selected { colors::accent() } else { 0xf2efeb }))
                        .child(profile.name.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(10.))
                        .line_height(px(13.))
                        .text_color(rgb(0xa19da5))
                        .child(model::profile_display(profile)),
                ),
        )
        .when_some(ping_state, |row, state| {
            row.child(
                button("latency")
                    .aria_label(app.strings().home.check_ping)
                    .tooltip(move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(app_ping_label).build(window, cx)
                    })
                    .flex_none()
                    .text_size(px(11.))
                    .whitespace_nowrap()
                    .text_color(rgb(if selected && app.status == VpnStatus::Connected {
                        0xa9d2b7
                    } else if selected {
                        0xd9b497
                    } else {
                        0x9b98a0
                    }))
                    .on_click(cx.listener(move |app, _, _, cx| {
                        cx.stop_propagation();
                        app.ping_profile(&ping_id, cx);
                    }))
                    .on_mouse_down(gpui::MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .child(latency(app, &profile.id, state, animate)),
            )
        })
}

fn latency(app: &FlareVpnApp, profile_id: &str, state: &PingState, animate: bool) -> AnyElement {
    let t = app.strings();
    let style = app.settings.ping_display_style;
    match state {
        PingState::Loading if animate => loading_dots(),
        PingState::Loading => static_loading_dots(),
        PingState::Done(PingOutcome::Latency(ms)) => {
            let (color, icon) = ping_quality(*ms);
            settle(
                app,
                profile_id,
                animate,
                ping_label(style, color, icon, format!("{ms} ms")),
            )
        }
        PingState::Done(outcome) => {
            let message = match outcome {
                PingOutcome::Timeout => t.ping_timeout,
                PingOutcome::NoAddress => t.ping_no_address,
                _ => t.ping_error,
            };
            settle(
                app,
                profile_id,
                animate,
                ping_label(style, PING_BAD, "icons/ping-bad.svg", message.to_string()),
            )
        }
    }
}

fn ping_label(style: PingDisplayStyle, color: u32, icon: &'static str, value: String) -> gpui::Div {
    let label = div()
        .flex()
        .items_center()
        .gap(px(5.))
        .text_color(rgb(color));
    match style {
        PingDisplayStyle::Time => label.child(value),
        PingDisplayStyle::Icon => label.child(ping_icon(icon, color)),
        PingDisplayStyle::Both => label.child(ping_icon(icon, color)).child(value),
    }
}

fn static_loading_dots() -> AnyElement {
    let mut dots = div().flex().items_end().gap(px(3.5)).h(px(11.));
    for _ in 0..3 {
        dots = dots.child(div().size(px(4.)).rounded_full().bg(rgb(0x9b98a0)));
    }
    dots.into_any_element()
}

fn loading_dots() -> AnyElement {
    let mut dots = div().flex().items_end().gap(px(3.5)).h(px(11.)).opacity(0.);
    for index in 0..3usize {
        let dot = div()
            .relative()
            .size(px(4.))
            .rounded_full()
            .bg(rgb(0x9b98a0));
        dots = dots.child(dot.with_animation(
            ("ping-dot", index as u64),
            Animation::new(PING_DOT_CYCLE).repeat_synced(),
            move |dot, delta| dot.top(px(-dot_lift(delta, index) * 2.6)),
        ));
    }
    dots.with_animation(
        "ping-dots-enter",
        Animation::new(PING_REVEAL).with_easing(ease_out_quint()),
        |dots, delta| dots.opacity(delta),
    )
    .into_any_element()
}

fn dot_lift(delta: f32, index: usize) -> f32 {
    const PULSE: f32 = 0.16;
    let phase = (delta - index as f32 * PULSE).rem_euclid(1.);
    if phase < PULSE {
        (phase / PULSE * std::f32::consts::PI).sin()
    } else {
        0.
    }
}

fn settle(app: &FlareVpnApp, profile_id: &str, animate: bool, element: gpui::Div) -> AnyElement {
    if !animate || !app.ping_animating(profile_id) {
        return element.into_any_element();
    }
    element
        .relative()
        .with_animation(
            "ping-result",
            Animation::new(PING_REVEAL).with_easing(ease_out_quint()),
            |element, delta| element.opacity(delta).top(px((1. - delta) * 2.)),
        )
        .into_any_element()
}

fn ping_quality(ms: u64) -> (u32, &'static str) {
    if ms <= 300 {
        (PING_GOOD, "icons/ping-good.svg")
    } else if ms <= 800 {
        (PING_MEDIUM, "icons/ping-medium.svg")
    } else {
        (PING_BAD, "icons/ping-bad.svg")
    }
}

fn sort_reachable_first(profiles: &mut [&Profile], ping_results: &HashMap<String, PingState>) {
    profiles.sort_by_key(|profile| {
        !matches!(
            ping_results.get(&profile.id),
            Some(PingState::Done(PingOutcome::Latency(_)))
        )
    });
}

fn ping_icon(path: &'static str, color: u32) -> impl IntoElement {
    svg()
        .path(path)
        .size(px(12.))
        .flex_none()
        .text_color(rgb(color))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(id: &str) -> Profile {
        Profile {
            id: id.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn sorts_only_responding_profiles_to_top_preserving_order() {
        let items = [
            profile("timeout"),
            profile("unpinged"),
            profile("ok-first"),
            profile("failed"),
            profile("loading"),
            profile("no-addr"),
            profile("ok-second"),
        ];
        let mut refs: Vec<_> = items.iter().collect();
        let mut results = HashMap::new();
        results.insert("timeout".to_string(), PingState::Done(PingOutcome::Timeout));
        results.insert("ok-first".to_string(), PingState::Done(PingOutcome::Latency(120)));
        results.insert("failed".to_string(), PingState::Done(PingOutcome::Failed));
        results.insert("loading".to_string(), PingState::Loading);
        results.insert("no-addr".to_string(), PingState::Done(PingOutcome::NoAddress));
        results.insert("ok-second".to_string(), PingState::Done(PingOutcome::Latency(40)));

        sort_reachable_first(&mut refs, &results);

        let ordered: Vec<_> = refs.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(
            ordered,
            vec![
                "ok-first",
                "ok-second",
                "timeout",
                "unpinged",
                "failed",
                "loading",
                "no-addr",
            ]
        );
    }
}
