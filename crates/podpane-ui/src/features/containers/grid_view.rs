use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled,
    TestSupportExt as _, deferred, div, px,
};
use podpane_core::model::{ContainerState, ContainerSummary};

use crate::components::{BadgeTone, IconButton, StatusBadge, StatusDot};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::actions_menu::{
    render_container_overflow_menu, render_more_menu_trigger, render_start_stop_icon_btn,
};
use super::{badge_tone_from_status, container_status_badge, format_ports_compact};

pub fn render_containers_grid(
    visible_rows: &[&ContainerSummary],
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .gap(px(12.0))
        .children(
            visible_rows
                .iter()
                .map(|ctr| render_container_card(ctr, state, cx)),
        )
        .into_any_element()
}

fn render_container_card(
    ctr: &ContainerSummary,
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let is_running = matches!(ctr.state, ContainerState::Running);
    let pending_op = state.pending_container_ops.get(&ctr.id).copied();
    let is_pending = pending_op.is_some();
    let menu_open = state.container_menu_open.as_ref() == Some(&ctr.id);
    let (tone, status_label) = container_status_badge(&ctr.state);
    let (badge_tone, badge_text) = if let Some(op) = pending_op {
        (BadgeTone::Amber, op.label())
    } else {
        (badge_tone_from_status(tone), status_label)
    };

    let id_shell = ctr.id.clone();
    let name_shell = ctr.name.clone();
    let id_logs = ctr.id.clone();
    let name_logs = ctr.name.clone();
    let ports_label = format_ports_compact(&ctr.ports);

    div()
        .id(format!("ctr-card-{}", ctr.id.as_str()))
        .test_support()
        .relative()
        .w(px(308.0))
        .p(px(14.0))
        .rounded(tokens.radius_card)
        .bg(tokens.bg_elevated)
        .border_1()
        .border_color(tokens.line_hairline)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .hover(|s| s.border_color(tokens.line_strong))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(StatusDot::new(tone))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(13.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .truncate()
                                .child(ctr.name.clone()),
                        ),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .child(StatusBadge::new(badge_text, badge_tone)),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .font_family("JetBrainsMono Nerd Font")
                        .text_size(px(11.0))
                        .text_color(tokens.text_secondary)
                        .truncate()
                        .child(ctr.image.clone()),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(11.0))
                                .text_color(tokens.text_muted)
                                .truncate()
                                .child(format!("Ports: {ports_label}")),
                        )
                        .when_some(ctr.stack.clone(), |row, stack_name| {
                            row.child(
                                div()
                                    .flex_shrink_0()
                                    .child(StatusBadge::new(stack_name, BadgeTone::Neutral)),
                            )
                        }),
                ),
        )
        .child(
            div()
                .relative()
                .w_full()
                .pt(px(8.0))
                .border_t_1()
                .border_color(tokens.line_hairline)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(render_start_stop_icon_btn(
                    format!(
                        "ctr-card-{}-{}",
                        if is_running { "stop" } else { "start" },
                        ctr.id.as_str()
                    ),
                    ctr.id.clone(),
                    is_running,
                    is_pending,
                    cx,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            IconButton::new(
                                format!("ctr-card-sh-{}", ctr.id.as_str()),
                                IconName::Terminal,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.state.update(cx, |s, _| s.container_menu_open = None);
                                    this.trigger_open_container_shell(
                                        id_shell.clone(),
                                        name_shell.clone(),
                                        is_running,
                                        window,
                                        cx,
                                    );
                                },
                            )),
                        )
                        .child(
                            IconButton::new(
                                format!("ctr-card-lg-{}", ctr.id.as_str()),
                                IconName::ScrollText,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.state.update(cx, |s, _| s.container_menu_open = None);
                                    this.trigger_container_logs(
                                        id_logs.clone(),
                                        name_logs.clone(),
                                        cx,
                                    );
                                },
                            )),
                        )
                        .child(render_more_menu_trigger(
                            format!("ctr-card-more-{}", ctr.id.as_str()),
                            ctr.id.clone(),
                            menu_open,
                            is_pending,
                            cx,
                        )),
                )
                .when(menu_open && !is_pending, |footer| {
                    footer.child(
                        deferred(render_container_overflow_menu(ctr, state, cx)).with_priority(20),
                    )
                }),
        )
        .into_any_element()
}
