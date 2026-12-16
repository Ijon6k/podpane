use std::collections::BTreeMap;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use podpane_core::model::{ContainerInspect, ContainerState, ContainerSummary, WritableDiffKind};

use crate::components::{
    BadgeTone, EmptyState, IconButton, PaneButton, SectionCard, StatusBadge, StatusDot, StatusTone,
};
use crate::icons::lucide_icon;
use crate::shell::ContainerBulkAction;
use crate::state::{
    ActiveOverlay, AppRoute, AppState, ConfirmActionKind, ContainerInspectTab,
    ContainerStatusFilter, ContainerViewMode,
};
use crate::theme::PodpaneThemeExt;

const MAX_RENDERED_CONTAINERS: usize = 120;

pub fn render_containers(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    if let Some(inspect) = &state.inspected_container {
        return render_container_inspect(state, inspect, cx);
    }

    let tokens = cx.podpane_theme().tokens.clone();
    let total_count = state.containers.len();
    let running_count = state
        .containers
        .iter()
        .filter(|c| matches!(c.state, ContainerState::Running))
        .count();
    let exited_count = state
        .containers
        .iter()
        .filter(|c| {
            matches!(
                c.state,
                ContainerState::Exited { .. } | ContainerState::Dead
            )
        })
        .count();

    let filtered = state.filtered_containers();
    let shown_count = filtered.len();
    let selected_count = state.selected_containers.len();
    let host_id = state.active_host().map_or_else(
        || podpane_core::model::HostId::new("local"),
        |h| h.id.clone(),
    );

    let mut stack_names: Vec<String> = state
        .containers
        .iter()
        .map(|c| c.stack.clone().unwrap_or_else(|| "Standalone".to_string()))
        .collect();
    stack_names.sort();
    stack_names.dedup();

    let visible_rows: Vec<&ContainerSummary> = filtered
        .iter()
        .copied()
        .take(MAX_RENDERED_CONTAINERS)
        .collect();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(filter_tab(
                            "ctr-filter-all",
                            format!("All ({total_count})"),
                            state.container_status_filter == ContainerStatusFilter::All,
                            ContainerStatusFilter::All,
                            cx,
                        ))
                        .child(filter_tab(
                            "ctr-filter-running",
                            format!("Running ({running_count})"),
                            state.container_status_filter == ContainerStatusFilter::Running,
                            ContainerStatusFilter::Running,
                            cx,
                        ))
                        .child(filter_tab(
                            "ctr-filter-exited",
                            format!("Exited ({exited_count})"),
                            state.container_status_filter == ContainerStatusFilter::Exited,
                            ContainerStatusFilter::Exited,
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .when(!stack_names.is_empty(), |row| {
                            let next_stack = match &state.container_stack_filter {
                                None => stack_names.first().cloned(),
                                Some(curr) => {
                                    let idx = stack_names.iter().position(|s| s == curr);
                                    idx.and_then(|i| stack_names.get(i + 1).cloned())
                                }
                            };
                            let label = match &state.container_stack_filter {
                                None => "Stack: All".to_string(),
                                Some(s) => format!("Stack: {s}"),
                            };
                            row.child(
                                PaneButton::new("ctr-stack-cycle", label)
                                    .secondary()
                                    .compact_height()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.container_stack_filter = next_stack.clone();
                                        });
                                        cx.notify();
                                    })),
                            )
                        })
                        .child(
                            PaneButton::new(
                                "ctr-sort-btn",
                                format!("Sort: {}", state.container_sort.label()),
                            )
                            .secondary()
                            .compact_height()
                            .icon(IconName::ArrowUpDown)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.container_sort = s.container_sort.next();
                                });
                                cx.notify();
                            })),
                        )
                        .child(
                            PaneButton::new("ctr-check-updates", "Check Updates")
                                .secondary()
                                .compact_height()
                                .icon(IconName::RefreshCw)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.check_updates_for_workloads());
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("ctr-view-list", "List")
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.container_view_mode = ContainerViewMode::List;
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("ctr-view-grid", "Grid")
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.container_view_mode = ContainerViewMode::Grid;
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("ctr-new-btn", "New Container")
                                .primary()
                                .compact_height()
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.navigate(AppRoute::Deploy));
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .when(selected_count > 0, |col| {
            let bulk_ids: Vec<_> = state
                .containers
                .iter()
                .filter(|c| state.selected_containers.contains(c.id.as_str()))
                .map(|c| c.id.clone())
                .collect();
            let ids_start = bulk_ids.clone();
            let ids_stop = bulk_ids.clone();
            let ids_restart = bulk_ids.clone();
            let ids_rm = bulk_ids;
            col.child(
                div()
                    .id("ctr-bulk-bar")
                    .w_full()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(tokens.radius_control)
                    .bg(tokens.bg_selected)
                    .border_1()
                    .border_color(tokens.line_strong)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(tokens.text_primary)
                            .child(format!("{selected_count} selected")),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                PaneButton::new("bulk-start-btn", "Start")
                                    .secondary()
                                    .compact_height()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.trigger_containers_action(
                                            ids_start.clone(),
                                            ContainerBulkAction::Start,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                PaneButton::new("bulk-stop-btn", "Stop")
                                    .secondary()
                                    .compact_height()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.trigger_containers_action(
                                            ids_stop.clone(),
                                            ContainerBulkAction::Stop,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                PaneButton::new("bulk-restart-btn", "Restart")
                                    .secondary()
                                    .compact_height()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.trigger_containers_action(
                                            ids_restart.clone(),
                                            ContainerBulkAction::Restart,
                                            cx,
                                        );
                                    })),
                            )
                            .child(
                                PaneButton::new("bulk-remove-btn", "Remove")
                                    .secondary()
                                    .compact_height()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.pending_confirm = Some(
                                                ConfirmActionKind::BulkRemoveContainers {
                                                    ids: ids_rm.clone(),
                                                },
                                            );
                                            s.active_overlay = ActiveOverlay::ConfirmAction;
                                        });
                                        cx.notify();
                                    })),
                            )
                            .child(
                                PaneButton::new("bulk-clear-btn", "Clear")
                                    .secondary()
                                    .compact_height()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.update(cx, |s, _| s.clear_container_selection());
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
        })
        .when(visible_rows.is_empty(), |col| {
            col.child(
                EmptyState::new(
                    IconName::Box,
                    "No matching containers",
                    "Deploy a container or stack, or clear active status/stack filters.",
                )
                .action(
                    PaneButton::new("ctr-empty-deploy", "Deploy Container")
                        .primary()
                        .icon(IconName::Rocket)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| s.navigate(AppRoute::Deploy));
                            cx.notify();
                        })),
                ),
            )
        })
        .when(!visible_rows.is_empty() && state.container_view_mode == ContainerViewMode::Grid, |col| {
            col.child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .gap(px(12.0))
                    .children(visible_rows.iter().map(|ctr| {
                        render_container_card(ctr, state, &host_id, cx)
                    })),
            )
        })
        .when(!visible_rows.is_empty() && state.container_view_mode == ContainerViewMode::List, |col| {
            let mut grouped: BTreeMap<String, Vec<&ContainerSummary>> = BTreeMap::new();
            for ctr in &visible_rows {
                let stack_key = ctr
                    .stack
                    .clone()
                    .unwrap_or_else(|| "Standalone".to_string());
                grouped.entry(stack_key).or_default().push(ctr);
            }

            col.child(
                div()
                    .w_full()
                    .rounded(tokens.radius_card)
                    .bg(tokens.bg_elevated)
                    .border_1()
                    .border_color(tokens.line_hairline)
                    .overflow_hidden()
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
                                                .font_family("JetBrains Mono")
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
                                            let key = podpane_engine::SessionKey::new(
                                                host_for_stack.clone(),
                                                podpane_engine::SessionKind::StackLogs,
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
                                elements.push(render_container_row(ctr, state, &host_id, cx));
                            }
                        }
                        elements
                    })),
            )
        })
        .when(shown_count > MAX_RENDERED_CONTAINERS, |col| {
            col.child(
                div()
                    .px(px(10.0))
                    .py(px(6.0))
                    .text_size(px(11.0))
                    .text_color(tokens.text_muted)
                    .child(format!(
                        "Showing {MAX_RENDERED_CONTAINERS} of {shown_count} matching containers (windowed for 60fps)."
                    )),
            )
        })
        .into_any_element()
}

fn filter_tab(
    id: &'static str,
    label: String,
    active: bool,
    filter: ContainerStatusFilter,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(28.0))
        .px(px(10.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_control
        })
        .border_1()
        .border_color(if active {
            tokens.line_strong
        } else {
            tokens.line_hairline
        })
        .flex()
        .items_center()
        .text_size(px(12.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state
                .update(cx, |s, _| s.container_status_filter = filter);
            cx.notify();
        }))
        .child(label)
}

fn render_list_header(cx: &gpui_kit::App) -> AnyElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .h(px(32.0))
        .px(px(12.0))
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
        .child(div().w(px(220.0)).child("Actions"))
        .into_any_element()
}

fn render_container_row(
    ctr: &ContainerSummary,
    state: &AppState,
    _host_id: &podpane_core::model::HostId,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let is_selected = state.selected_containers.contains(ctr.id.as_str());
    let is_running = matches!(ctr.state, ContainerState::Running);
    let (tone, status_label) = container_status_badge(&ctr.state);
    let badge_tone = match tone {
        StatusTone::Green => BadgeTone::Green,
        StatusTone::Rose => BadgeTone::Rose,
        StatusTone::Amber => BadgeTone::Amber,
        StatusTone::Muted => BadgeTone::Neutral,
    };
    let port_text = format_ports_compact(&ctr.ports);

    let id_check = ctr.id.clone();
    let id_inspect = ctr.id.clone();
    let id_toggle = ctr.id.clone();
    let id_restart = ctr.id.clone();
    let id_shell = ctr.id.clone();
    let name_shell = ctr.name.clone();
    let id_logs = ctr.id.clone();
    let name_logs = ctr.name.clone();
    let id_ports = ctr.id.clone();
    let id_copy = ctr.id.clone();
    let id_remove = ctr.id.clone();
    let name_remove = ctr.name.clone();

    div()
        .id(format!("ctr-row-{}", ctr.id.as_str()))
        .test_support()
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
        .cursor_pointer()
        .hover(|s| s.bg(tokens.bg_hover))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.trigger_container_inspect(id_inspect.clone(), cx);
        }))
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
                .font_family("JetBrains Mono")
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
                .font_family("JetBrains Mono")
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .truncate()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.state.update(cx, |s, _| {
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
                .child(StatusBadge::new(status_label, badge_tone)),
        )
        .child(
            div()
                .w(px(220.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    PaneButton::new(
                        format!(
                            "ctr-{}-{}",
                            if is_running { "stop" } else { "start" },
                            ctr.id.as_str()
                        ),
                        if is_running { "Stop" } else { "Start" },
                    )
                    .secondary()
                    .compact_height()
                    .when(!is_running, |b| b.icon(IconName::Play))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let action = if is_running {
                            ContainerBulkAction::Stop
                        } else {
                            ContainerBulkAction::Start
                        };
                        this.trigger_containers_action(vec![id_toggle.clone()], action, cx);
                    })),
                )
                .when(is_running, |row| {
                    row.child(
                        IconButton::new(
                            format!("ctr-restart-{}", ctr.id.as_str()),
                            IconName::RotateCw,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.trigger_containers_action(
                                vec![id_restart.clone()],
                                ContainerBulkAction::Restart,
                                cx,
                            );
                        })),
                    )
                })
                .child(
                    IconButton::new(format!("ctr-sh-{}", ctr.id.as_str()), IconName::Terminal)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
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
                            this.trigger_container_logs(id_logs.clone(), name_logs.clone(), cx);
                        })),
                )
                .child(
                    IconButton::new(format!("ctr-cp-{}", ctr.id.as_str()), IconName::Copy)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            let cmd = this.state.read(cx).reconstruct_cli_for_container(&id_copy);
                            cx.write_to_clipboard(ClipboardItem::new_string(cmd));
                        })),
                )
                .child(
                    IconButton::new(format!("ctr-rm-{}", ctr.id.as_str()), IconName::Trash)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.state.update(cx, |s, _| {
                                s.pending_confirm = Some(ConfirmActionKind::RemoveContainer {
                                    id: id_remove.clone(),
                                    name: name_remove.clone(),
                                });
                                s.active_overlay = ActiveOverlay::ConfirmAction;
                            });
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

fn render_container_card(
    ctr: &ContainerSummary,
    _state: &AppState,
    _host_id: &podpane_core::model::HostId,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let is_running = matches!(ctr.state, ContainerState::Running);
    let (tone, status_label) = container_status_badge(&ctr.state);
    let badge_tone = match tone {
        StatusTone::Green => BadgeTone::Green,
        StatusTone::Rose => BadgeTone::Rose,
        StatusTone::Amber => BadgeTone::Amber,
        StatusTone::Muted => BadgeTone::Neutral,
    };
    let id_inspect = ctr.id.clone();
    let id_toggle = ctr.id.clone();
    let id_shell = ctr.id.clone();
    let name_shell = ctr.name.clone();
    let id_logs = ctr.id.clone();
    let name_logs = ctr.name.clone();
    let id_remove = ctr.id.clone();
    let name_remove = ctr.name.clone();
    let ports_label = format_ports_compact(&ctr.ports);

    div()
        .id(format!("ctr-card-{}", ctr.id.as_str()))
        .test_support()
        .w(px(308.0))
        .p(px(14.0))
        .rounded(tokens.radius_card)
        .bg(tokens.bg_elevated)
        .border_1()
        .border_color(tokens.line_hairline)
        .flex()
        .flex_col()
        .gap(px(10.0))
        .cursor_pointer()
        .hover(|s| s.border_color(tokens.line_strong))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.trigger_container_inspect(id_inspect.clone(), cx);
        }))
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
                        .child(StatusBadge::new(status_label, badge_tone)),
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
                        .font_family("JetBrains Mono")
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
                                .font_family("JetBrains Mono")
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
                .w_full()
                .pt(px(8.0))
                .border_t_1()
                .border_color(tokens.line_hairline)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    PaneButton::new(
                        format!(
                            "ctr-card-{}-{}",
                            if is_running { "stop" } else { "start" },
                            ctr.id.as_str()
                        ),
                        if is_running { "Stop" } else { "Start" },
                    )
                    .secondary()
                    .compact_height()
                    .when(!is_running, |b| b.icon(IconName::Play))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        let action = if is_running {
                            ContainerBulkAction::Stop
                        } else {
                            ContainerBulkAction::Start
                        };
                        this.trigger_containers_action(vec![id_toggle.clone()], action, cx);
                    })),
                )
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
                                    this.trigger_container_logs(
                                        id_logs.clone(),
                                        name_logs.clone(),
                                        cx,
                                    );
                                },
                            )),
                        )
                        .child(
                            IconButton::new(
                                format!("ctr-card-rm-{}", ctr.id.as_str()),
                                IconName::Trash,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.state.update(cx, |s, _| {
                                        s.pending_confirm =
                                            Some(ConfirmActionKind::RemoveContainer {
                                                id: id_remove.clone(),
                                                name: name_remove.clone(),
                                            });
                                        s.active_overlay = ActiveOverlay::ConfirmAction;
                                    });
                                    cx.notify();
                                },
                            )),
                        ),
                ),
        )
        .into_any_element()
}

fn render_container_inspect(
    state: &AppState,
    inspect: &ContainerInspect,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let cid = inspect.summary.id.clone();
    let is_running = matches!(inspect.summary.state, ContainerState::Running);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            PaneButton::new("ctr-back-btn", "Containers")
                                .secondary()
                                .compact_height()
                                .icon(IconName::ArrowLeft)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.inspected_container = None);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .child(inspect.summary.name.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            PaneButton::new(
                                "ctr-insp-toggle",
                                if is_running { "Stop" } else { "Start" },
                            )
                            .secondary()
                            .compact_height()
                            .on_click(cx.listener({
                                let id = cid.clone();
                                move |this, _, _, cx| {
                                    let action = if is_running {
                                        ContainerBulkAction::Stop
                                    } else {
                                        ContainerBulkAction::Start
                                    };
                                    this.trigger_containers_action(vec![id.clone()], action, cx);
                                }
                            })),
                        )
                        .child(
                            PaneButton::new("ctr-insp-shell", "Shell")
                                .secondary()
                                .compact_height()
                                .icon(IconName::Terminal)
                                .on_click(cx.listener({
                                    let id = cid.clone();
                                    let name = inspect.summary.name.clone();
                                    move |this, _, window, cx| {
                                        this.trigger_open_container_shell(
                                            id.clone(),
                                            name.clone(),
                                            is_running,
                                            window,
                                            cx,
                                        );
                                    }
                                })),
                        )
                        .child(
                            PaneButton::new("ctr-insp-copy-run", "Copy run")
                                .secondary()
                                .compact_height()
                                .icon(IconName::Copy)
                                .on_click(cx.listener({
                                    let id = cid;
                                    move |this, _, _, cx| {
                                        let cmd =
                                            this.state.read(cx).reconstruct_cli_for_container(&id);
                                        cx.write_to_clipboard(ClipboardItem::new_string(cmd));
                                    }
                                })),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(6.0))
                .child(inspect_tab_btn(
                    "ctr-tab-overview",
                    "Overview",
                    state.inspected_container_tab == ContainerInspectTab::Overview,
                    ContainerInspectTab::Overview,
                    cx,
                ))
                .child(inspect_tab_btn(
                    "ctr-tab-mounts",
                    "Mounts",
                    state.inspected_container_tab == ContainerInspectTab::Mounts,
                    ContainerInspectTab::Mounts,
                    cx,
                ))
                .child(inspect_tab_btn(
                    "ctr-tab-env",
                    "Env",
                    state.inspected_container_tab == ContainerInspectTab::Env,
                    ContainerInspectTab::Env,
                    cx,
                ))
                .child(inspect_tab_btn(
                    "ctr-tab-diff",
                    "Writable Diff",
                    state.inspected_container_tab == ContainerInspectTab::WritableDiff,
                    ContainerInspectTab::WritableDiff,
                    cx,
                )),
        )
        .child(
            SectionCard::new("Container Details").child(match state.inspected_container_tab {
                ContainerInspectTab::Overview => div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .font_family("JetBrains Mono")
                    .text_size(px(12.0))
                    .child(format!("ID: {}", inspect.summary.id.as_str()))
                    .child(format!("Image: {}", inspect.summary.image))
                    .child(format!("WorkingDir: {}", inspect.working_dir))
                    .child(format!("RestartPolicy: {}", inspect.restart_policy))
                    .child(format!("Command: {:?}", inspect.command))
                    .into_any_element(),
                ContainerInspectTab::Mounts => div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(inspect.mounts.iter().map(|m| {
                        div()
                            .font_family("JetBrains Mono")
                            .text_size(px(12.0))
                            .child(format!("{} -> {} ({})", m.source, m.destination, m.mode))
                    }))
                    .into_any_element(),
                ContainerInspectTab::Env => div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .children(inspect.env.iter().map(|(k, v)| {
                        div()
                            .font_family("JetBrains Mono")
                            .text_size(px(12.0))
                            .child(format!("{k}={v}"))
                    }))
                    .into_any_element(),
                ContainerInspectTab::WritableDiff => div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .children(state.inspected_container_diff.iter().map(|entry| {
                        let (badge, color) = match entry.kind {
                            WritableDiffKind::Added => ("A", tokens.status_green),
                            WritableDiffKind::Modified => ("C", tokens.status_amber),
                            WritableDiffKind::Deleted => ("D", tokens.status_rose),
                        };
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .font_family("JetBrains Mono")
                            .text_size(px(12.0))
                            .child(div().text_color(color).child(badge))
                            .child(
                                div()
                                    .text_color(tokens.text_secondary)
                                    .child(entry.path.clone()),
                            )
                    }))
                    .into_any_element(),
            }),
        )
        .into_any_element()
}

fn inspect_tab_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    tab: ContainerInspectTab,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .px(px(10.0))
        .py(px(5.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_control
        })
        .border_1()
        .border_color(if active {
            tokens.line_strong
        } else {
            tokens.line_hairline
        })
        .text_size(px(12.0))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state
                .update(cx, |s, _| s.inspected_container_tab = tab);
            cx.notify();
        }))
        .child(label)
}

fn container_status_badge(state: &ContainerState) -> (StatusTone, &'static str) {
    match state {
        ContainerState::Running => (StatusTone::Green, "Running"),
        ContainerState::Restarting => (StatusTone::Amber, "Restarting"),
        ContainerState::Paused => (StatusTone::Amber, "Paused"),
        ContainerState::Created => (StatusTone::Muted, "Created"),
        ContainerState::Exited {
            oom_killed: true, ..
        } => (StatusTone::Rose, "OOMKilled"),
        ContainerState::Exited { exit_code, .. } if *exit_code != 0 => (StatusTone::Rose, "Exited"),
        ContainerState::Exited { .. } => (StatusTone::Muted, "Exited"),
        ContainerState::Dead => (StatusTone::Rose, "Dead"),
    }
}

fn format_ports_compact(ports: &[podpane_core::model::PortBinding]) -> String {
    let Some(first) = ports.first() else {
        return "—".to_string();
    };
    let base = if first.host_port > 0 {
        format!("{}:{}", first.host_port, first.container_port)
    } else {
        format!("{}/{}", first.container_port, first.protocol)
    };
    if ports.len() > 1 {
        format!("{base} +{}", ports.len() - 1)
    } else {
        base
    }
}

pub(crate) fn format_bytes_compact(bytes: u64) -> String {
    if bytes == 0 {
        return "—".to_string();
    }
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else if bytes >= 1_000_000 {
        format!("{:.0} MB", bytes as f64 / 1e6)
    } else {
        format!("{:.0} KB", bytes as f64 / 1e3)
    }
}
