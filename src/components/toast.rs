use std::time::Instant;

use gpui::{
    div, ease_out_quint, prelude::*, px, relative, rgb, rgba, Animation, AnimationExt as _,
    AnyElement, Context, Pixels,
};

use crate::app::{FlareVpnApp, ToastKind, TOAST_EXIT_SECS};

const ENTER_MS: u64 = 180;

pub fn home(
    app: &mut FlareVpnApp,
    footer_offset: Pixels,
    cx: &mut Context<FlareVpnApp>,
) -> AnyElement {
    if app.toasts.is_empty() {
        return div().into_any_element();
    }

    let now = Instant::now();
    let mut column = div()
        .absolute()
        .bottom(px(54.) + footer_offset)
        .right(px(14.))
        .flex()
        .flex_col()
        .items_end()
        .gap(px(8.));

    for toast in app.toasts.iter() {
        let id = toast.id;
        let closing = toast
            .closing_at
            .map(|at| (now.saturating_duration_since(at).as_secs_f32() / TOAST_EXIT_SECS).min(1.))
            .unwrap_or(0.);
        let close_alpha = 1. - ease_out_quint()(closing);
        let fraction = if toast.duration.is_zero() {
            0.
        } else {
            toast.remaining.as_secs_f32() / toast.duration.as_secs_f32()
        };
        let (line_color, text_color) = colors(toast.kind);

        let progress = div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .h(px(3.))
            .bg(rgba(0xffffff0a))
            .child(
                div()
                    .h_full()
                    .w(relative(fraction))
                    .rounded_full()
                    .bg(rgb(line_color)),
            );

        column = column.child(
            div()
                .id(("toast", id))
                .relative()
                .overflow_hidden()
                .w_full()
                .max_w(px(340.))
                .px(px(13.))
                .py(px(10.))
                .rounded(px(7.))
                .border_1()
                .border_color(rgb(0x4d4850))
                .bg(rgb(0x2b292f))
                .shadow(vec![super::obsidian::shadow(8., 20., 0., 0x00000055)])
                .text_size(px(12.))
                .text_color(rgb(text_color))
                .on_hover(cx.listener(move |app, hovered, _, cx| {
                    if let Some(toast) = app.toasts.iter_mut().find(|toast| toast.id == id) {
                        toast.paused = *hovered;
                        toast.last_tick = Instant::now();
                    }
                    cx.notify();
                }))
                .child(toast.message.clone())
                .when(!toast.duration.is_zero(), |element| element.child(progress))
                .with_animation(
                    ("toast-enter", id),
                    Animation::new(std::time::Duration::from_millis(ENTER_MS))
                        .with_easing(ease_out_quint()),
                    move |element, delta| {
                        element
                            .opacity(delta * close_alpha)
                            .mt(px((1. - delta) * 10. + closing * 8.))
                    },
                ),
        );
    }

    column.into_any_element()
}

fn colors(kind: ToastKind) -> (u32, u32) {
    match kind {
        ToastKind::Success => (0x5cc98f, 0xd8f3e4),
        ToastKind::Warning => (0xe6b450, 0xf5e3bb),
        ToastKind::Error => (0xff7b72, 0xffc7bf),
    }
}
