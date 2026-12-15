use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px, relative,
};

use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

pub fn render_activity_popover(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();

    div()
        .absolute()
        .inset_0()
        .pt(px(40.0))
        .pr(px(16.0))
        .flex()
        .items_start()
        .justify_end()
        .child(
            overlay_card_shell(cx, px(344.0))
                .id("activity-popover")
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(10.0))
                        .border_b_1()
                        .border_color(tokens.line_hairline)
                        .text_size(px(13.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(tokens.text_primary)
                        .child("Activity & Background Tasks"),
                )
                .child(
                    div()
                        .p(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .when(state.tasks.is_empty(), |this| {
                            this.child(
                                div()
                                    .py(px(16.0))
                                    .flex()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .text_color(tokens.text_muted)
                                    .child("No active background tasks"),
                            )
                        })
                        .children(state.tasks.iter().map(|task| {
                            let pct = task.progress.clamp(0.0, 1.0);
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(tokens.text_primary)
                                        .child(task.title.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(tokens.text_muted)
                                        .child(task.detail.clone()),
                                )
                                .child(
                                    div()
                                        .h(px(4.0))
                                        .w_full()
                                        .rounded(tokens.radius_bar)
                                        .bg(tokens.chart_track)
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(relative(pct))
                                                .rounded(tokens.radius_bar)
                                                .bg(tokens.accent_default),
                                        ),
                                )
                        })),
                ),
        )
        .into_any_element()
}
