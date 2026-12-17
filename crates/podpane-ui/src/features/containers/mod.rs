mod actions_menu;
mod grid_view;
mod inspect_view;
mod list_view;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use podpane_core::model::{ContainerState, ContainerSummary};

use crate::components::{BadgeTone, EmptyState, PaneButton, StatusTone, render_search_filter_bar};
use crate::shell::ContainerBulkAction;
use crate::state::{
    ActiveOverlay, AppRoute, AppState, ConfirmActionKind, ContainerStatusFilter, ContainerViewMode,
};
use crate::theme::PodpaneThemeExt;

const MAX_RENDERED_CONTAINERS: usize = 120;

pub fn render_containers(
    state: &AppState,
    search_input: &Entity<InputState>,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    if let Some(inspect) = &state.inspected_container {
        return inspect_view::render_container_inspect(state, inspect, cx);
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
        .id("containers-root")
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .on_click(cx.listener(|this, _, _, cx| {
            if this.state.read(cx).container_menu_open.is_some() {
                this.state.update(cx, |s, _| s.container_menu_open = None);
                cx.notify();
            }
        }))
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
                        .child(render_search_filter_bar(
                            "ctr-search-input",
                            search_input,
                            !state.container_search.trim().is_empty(),
                            cx,
                        ))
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
                                        s.container_menu_open = None;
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
                                        s.container_menu_open = None;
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
        .when(
            !visible_rows.is_empty() && state.container_view_mode == ContainerViewMode::Grid,
            |col| col.child(grid_view::render_containers_grid(&visible_rows, state, cx)),
        )
        .when(
            !visible_rows.is_empty() && state.container_view_mode == ContainerViewMode::List,
            |col| {
                col.child(list_view::render_containers_list(
                    &visible_rows,
                    state,
                    &host_id,
                    cx,
                ))
            },
        )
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
            this.state.update(cx, |s, _| {
                s.container_menu_open = None;
                s.container_status_filter = filter;
            });
            cx.notify();
        }))
        .child(label)
}

pub(crate) fn container_status_badge(state: &ContainerState) -> (StatusTone, &'static str) {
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

pub(crate) fn badge_tone_from_status(tone: StatusTone) -> BadgeTone {
    match tone {
        StatusTone::Green => BadgeTone::Green,
        StatusTone::Rose => BadgeTone::Rose,
        StatusTone::Amber => BadgeTone::Amber,
        StatusTone::Muted => BadgeTone::Neutral,
    }
}

pub(crate) fn format_ports_compact(ports: &[podpane_core::model::PortBinding]) -> String {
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
