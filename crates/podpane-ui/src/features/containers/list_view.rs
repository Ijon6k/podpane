use std::collections::BTreeMap;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, deferred, div, px,
};
use podpane_core::model::{ContainerState, ContainerSummary};
use podpane_engine::{SessionKey, SessionKind};

use crate::components::{BadgeTone, IconButton, PaneButton, StatusBadge, StatusDot};
use crate::icons::lucide_icon;
use crate::state::{ActiveOverlay, AppState};
use crate::theme::PodpaneThemeExt;

use super::actions_menu::{
    render_container_overflow_menu, render_more_menu_trigger, render_start_stop_icon_btn,
};
use super::{badge_tone_from_status, container_status_badge, format_ports_compact};

pub fn render_containers_list(
    visible_rows: &[&ContainerSummary],
    state: &AppState,
    host_id: &podpane_core::model::HostId,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let mut grouped: BTreeMap<String, Vec<&ContainerSummary>> = BTreeMap::new();
    for ctr in visible_rows {
        let stack_key = ctr
            .stack
            .clone()
            .unwrap_or_else(|| "Standalone".to_string());
        grouped.entry(stack_key).or_default().push(ctr);
    }

    div()
        .w_full()
        .rounded(tokens.radius_card)
        .bg(tokens.bg_elevated)
        .border_1()
        .border_color(tokens.line_hairline)
        .flex()
        .flex_col()
        .child(render_list_header(cx))
        .children(grouped.into_iter().flat_map(|(stack_name, items)| {
            let mut elements = Vec::new();
            let running = items
                .iter()
                .filter(|c| matches!(c.state, ContainerState::Running))
                .count();
            let collapsed = state.collapsed_stacks.contains(&stack_name);
            let stack_for_toggle = stack_name.clone();
            let stack_for_logs = stack_name.clone();
            let host_for_stack = host_id.clone();

            elements.push(
                div()
                    .id(format!("stack-hdr-{stack_name}"))
                    .test_support()
                    .px(px(12.0))
                    .py(px(7.0))
                    .bg(tokens.bg_inset)
                    .border_t_1()
                    .border_color(tokens.line_hairline)
                    .flex()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.container_menu_open = None;
                            s.toggle_stack_collapsed(&stack_for_toggle);
                        });
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(lucide_icon(
                                if collapsed {
                                    IconName::ChevronRight
                                } else {
                                    IconName::ChevronDown
                                },
                                px(13.0),
                                tokens.text_muted,
                            ))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(tokens.text_primary)
                                    .child(stack_name),
                            )
                            .child(
                                div()
                                    .font_family("JetBrainsMono Nerd Font")
                                    .text_size(px(11.0))
                                    .text_color(tokens.text_muted)
                                    .child(format!("{running} / {} running", items.len())),
                            ),
                    )
                    .child(
                        PaneButton::new(format!("stack-logs-{stack_for_logs}"), "Logs")
                            .secondary()
                            .compact_height()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let key = SessionKey::new(
                                    host_for_stack.clone(),
                                    SessionKind::StackLogs,
                                    stack_for_logs.clone(),
                                );
                                let title = format!("Stack · {stack_for_logs}");
                                this.state.update(cx, |s, _| {
                                    s.open_session(key, title);
                                });
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            );

            if !collapsed {
                for ctr in items {
                    elements.push(render_container_row(ctr, state, cx));
                }
            }
            elements
        }))
        .into_any_element()
}

fn render_list_header(cx: &gpui_kit::App) -> AnyElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .h(px(32.0))
        .px(px(12.0))
        .rounded_t(tokens.radius_card)
        .bg(tokens.bg_elevated)
        .flex()
        .items_center()
        .gap(px(10.0))
        .text_size(px(11.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(tokens.text_muted)
        .child(div().w(px(20.0)).child(""))
        .child(div().w(px(210.0)).child("Container"))
        .child(div().flex_1().min_w(px(140.0)).child("Image"))
        .child(div().w(px(120.0)).child("Ports"))
        .child(div().w(px(90.0)).child("Status"))
        .child(div().w(px(136.0)).child("Actions"))
        .into_any_element()
}

fn render_container_row(
    ctr: &ContainerSummary,
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let is_selected = state.selected_containers.contains(ctr.id.as_str());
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
    let port_text = format_ports_compact(&ctr.ports);

    let id_check = ctr.id.clone();
    let id_shell = ctr.id.clone();
    let name_shell = ctr.name.clone();
    let id_logs = ctr.id.clone();
    let name_logs = ctr.name.clone();
    let id_ports = ctr.id.clone();

    div()
        .id(format!("ctr-row-{}", ctr.id.as_str()))
        .test_support()
        .relative()
        .h(tokens.row_height)
        .px(px(12.0))
        .border_t_1()
        .border_color(tokens.line_hairline)
        .bg(if is_selected {
            tokens.bg_selected
        } else {
            gpui_kit::transparent_black()
        })
        .flex()
        .items_center()
        .gap(px(10.0))
        .hover(|s| s.bg(tokens.bg_hover))
        .child(
            div()
                .id(format!("ctr-check-{}", ctr.id.as_str()))
                .test_support()
                .w(px(20.0))
                .h(px(20.0))
                .cursor_pointer()
                .rounded(px(4.0))
                .bg(if is_selected {
                    tokens.accent_default
                } else {
                    tokens.bg_control
                })
                .border_1()
                .border_color(if is_selected {
                    tokens.accent_default
                } else {
                    tokens.line_strong
                })
                .flex()
                .items_center()
                .justify_center()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.state
                        .update(cx, |s, _| s.toggle_container_selection(&id_check));
                    cx.notify();
                }))
                .when(is_selected, |box_el| {
                    box_el.child(lucide_icon(
                        IconName::Check,
                        px(11.0),
                        tokens.text_on_accent,
                    ))
                }),
        )
        .child(
            div()
                .w(px(210.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .min_w_0()
                .child(StatusDot::new(tone))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(tokens.text_primary)
                        .truncate()
                        .child(ctr.name.clone()),
                )
                .when(ctr.update_available, |w| {
                    w.child(StatusBadge::new("Update", BadgeTone::Amber))
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(140.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .truncate()
                .child(ctr.image.clone()),
        )
        .child(
            div()
                .id(format!("ctr-port-{}", ctr.id.as_str()))
                .test_support()
                .w(px(120.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .truncate()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.state.update(cx, |s, _| {
                        s.container_menu_open = None;
                        s.port_popover_container = Some(id_ports.clone());
                        s.active_overlay = ActiveOverlay::PortForwardPopover;
                    });
                    cx.notify();
                }))
                .child(port_text),
        )
        .child(
            div()
                .w(px(90.0))
                .flex()
                .items_center()
                .child(StatusBadge::new(badge_text, badge_tone)),
        )
        .child(
            div()
                .relative()
                .w(px(136.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(render_start_stop_icon_btn(
                    format!(
                        "ctr-{}-{}",
                        if is_running { "stop" } else { "start" },
                        ctr.id.as_str()
                    ),
                    ctr.id.clone(),
                    is_running,
                    is_pending,
                    cx,
                ))
                .child(
                    IconButton::new(format!("ctr-sh-{}", ctr.id.as_str()), IconName::Terminal)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.state.update(cx, |s, _| s.container_menu_open = None);
                            this.trigger_open_container_shell(
                                id_shell.clone(),
                                name_shell.clone(),
                                is_running,
                                window,
                                cx,
                            );
                        })),
                )
                .child(
                    IconButton::new(format!("ctr-lg-{}", ctr.id.as_str()), IconName::ScrollText)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.state.update(cx, |s, _| s.container_menu_open = None);
                            this.trigger_container_logs(id_logs.clone(), name_logs.clone(), cx);
                        })),
                )
                .child(render_more_menu_trigger(
                    format!("ctr-more-{}", ctr.id.as_str()),
                    ctr.id.clone(),
                    menu_open,
                    is_pending,
                    cx,
                ))
                .when(menu_open && !is_pending, |cell| {
                    cell.child(
                        deferred(render_container_overflow_menu(ctr, state, cx)).with_priority(20),
                    )
                }),
        )
        .into_any_element()
}
