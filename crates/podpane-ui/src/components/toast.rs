use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, deferred, div, px,
};

use crate::icons::lucide_icon;
use crate::shell::AppRoot;
use crate::state::{AppState, ToastKind};
use crate::theme::PodpaneThemeExt;

pub fn render_toast_stack(state: &AppState, cx: &mut Context<AppRoot>) -> Option<AnyElement> {
    if state.toasts.is_empty() {
        return None;
    }
    let tokens = cx.podpane_theme().tokens.clone();
    let stack = div()
        .id("toast-stack")
        .test_support()
        .absolute()
        .bottom(px(46.0))
        .right(px(18.0))
        .w(px(340.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .children(state.toasts.iter().map(|toast| {
            let (icon, accent, border) = match toast.kind {
                ToastKind::InProgress => (
                    IconName::LoaderCircle,
                    tokens.accent_fg,
                    tokens.accent_default,
                ),
                ToastKind::Success => (
                    IconName::CircleCheck,
                    tokens.status_green,
                    tokens.status_green,
                ),
                ToastKind::Error => (
                    IconName::CircleAlert,
                    tokens.status_rose,
                    tokens.status_rose,
                ),
            };
            let tid = toast.id.clone();

            div()
                .id(format!("toast-{}", toast.id))
                .test_support()
                .occlude()
                .w_full()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(tokens.radius_card)
                .bg(tokens.bg_elevated)
                .border_1()
                .border_color(border)
                .shadow_lg()
                .flex()
                .items_start()
                .gap(px(10.0))
                .child(
                    div()
                        .pt(px(1.0))
                        .flex_shrink_0()
                        .child(lucide_icon(icon, px(15.0), accent)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .truncate()
                                .child(toast.title.clone()),
                        )
                        .when_some(toast.detail.clone(), |col, detail| {
                            if detail.trim().is_empty() {
                                return col;
                            }
                            col.child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(tokens.text_secondary)
                                    .child(detail),
                            )
                        }),
                )
                .when(toast.kind != ToastKind::InProgress, |row| {
                    row.child(
                        div()
                            .id(format!("toast-dismiss-{}", toast.id))
                            .p(px(2.0))
                            .rounded(px(4.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(tokens.bg_hover))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.state.update(cx, |s, _| s.dismiss_toast(&tid));
                                cx.notify();
                            }))
                            .child(lucide_icon(IconName::X, px(12.0), tokens.text_muted)),
                    )
                })
        }));

    Some(deferred(stack).with_priority(30).into_any_element())
}
