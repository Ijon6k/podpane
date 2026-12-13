//! Containers: metric cards, filter toolbar, view modes, and the Logs/Terminal
//! console drawer.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants, Toggle, ToggleVariants};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::app::{Console, ContainO};
use crate::models::system::{Container, ContainerFilter, ContainerViewMode, Route, SystemMetrics};
use crate::theme;
use crate::ui::charts::{area_chart, segmented_bar, stacked_area_chart, workload_squares};
use crate::ui::components::{
    caps, card, dot, ic, icon_btn, icon_btn_tinted, kv, micro, mono_muted, mono_sized, status_pill,
};

pub fn render(app: &mut ContainO, _window: &mut Window, cx: &mut Context<ContainO>) -> AnyElement {
    let metrics = app.metrics.clone();
    let engine = app.engine.label();
    let version = app.engine_version().unwrap_or("?").to_string();

    let mut page = div()
        .p(px(20.))
        .flex()
        .flex_col()
        .gap_4()
        .child(metric_row(&metrics, engine, &version))
        .child(toolbar(app, cx))
        .child(status_line(app))
        .child(match app.view_mode {
            ContainerViewMode::List => list_view(app, cx),
            ContainerViewMode::Grid => grid_view(app, cx),
            ContainerViewMode::Stacks => stacks_view(app, cx),
        });

    if let Some(console) = app.console.clone() {
        page = page.child(console_card(&console, &app.exec_input, cx));
    }

    page.into_any_element()
}

// ---------------------------------------------------------------------------
// Row 1 — system metric cards
// ---------------------------------------------------------------------------

fn metric_row(m: &SystemMetrics, engine: &'static str, version: &str) -> AnyElement {
    let cpu_card = card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_2()
        .child(card_head("CPU", format!("{} cores", m.cores)))
        .child(big_value(format!("{:.1}%", m.cpu_percent)))
        .child(area_chart(
            m.cpu_history.clone(),
            8.0,
            theme::c(theme::BLUE),
            theme::c(theme::BLUE),
            38.,
        ))
        .child(card_footer(
            format!("{:.1}% per core", m.cpu_per_core),
            if m.cpu_percent >= 85.0 {
                "High".to_string()
            } else {
                "Optimal".to_string()
            },
            if m.cpu_percent >= 85.0 {
                theme::AMBER
            } else {
                theme::GREEN
            },
        ));

    let memory_card = card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_2()
        .child(card_head(
            "Memory",
            format!("{:.0} GB host", m.mem_total_gb),
        ))
        .child(big_value(format!("{:.1} GB", m.mem_used_gb())))
        .child(stacked_area_chart(
            m.mem_host_history.clone(),
            m.mem_engine_history.clone(),
            m.mem_total_gb,
            theme::c(theme::SLATE),
            theme::c(theme::PURPLE),
            38.,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(dot(theme::SLATE))
                .child(legend_text(format!("Sys {:.1}G", m.mem_host_gb)))
                .child(dot(theme::PURPLE))
                .child(legend_text(format!("{engine} {:.1}G", m.mem_engine_gb)))
                .child(dot(0x2A2F3D))
                .child(legend_text(format!("Free {:.1}G", m.mem_free_gb))),
        );

    let disk_total = m.disk_total_gb.max(1.0);
    let used = m.disk_used_gb();
    let storage_card = card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_2()
        .child(card_head(
            "Storage",
            format!("{:.0} GB host", m.disk_total_gb),
        ))
        .child(big_value(format!("{used:.1} GB used")))
        .child(segmented_bar(
            vec![
                (m.disk_host_gb / disk_total, theme::SLATE),
                (m.disk_engine_gb / disk_total, theme::AMBER),
                (m.disk_free_gb / disk_total, theme::ACTIVE),
            ],
            8.,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(dot(theme::SLATE))
                .child(legend_text(format!("Host {:.1}G", m.disk_host_gb)))
                .child(dot(theme::AMBER))
                .child(legend_text(format!("{engine} {:.1}G", m.disk_engine_gb)))
                .child(dot(0x2A2F3D))
                .child(legend_text(format!("Free {:.1}G", m.disk_free_gb))),
        );

    let workloads_card = card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_2()
        .child(card_head("Workloads", format!("{engine} {version}")))
        .child(big_value(format!(
            "{} / {} running",
            m.workloads_running, m.workloads_total
        )))
        .child(workload_squares(m.workloads_running, m.workloads_total))
        .child(card_footer(
            m.workloads_uptime.to_string(),
            format!("{} stopped", m.stopped()),
            theme::MUTED_BRIGHT,
        ));

    div()
        .grid()
        .grid_cols(4)
        .gap_3()
        .child(cpu_card)
        .child(memory_card)
        .child(storage_card)
        .child(workloads_card)
        .into_any_element()
}

fn card_head(title: &'static str, right: String) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_size(px(10.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::c(theme::MUTED))
                .child(title),
        )
        .child(
            div()
                .font_family(theme::MONO)
                .text_size(px(9.))
                .text_color(theme::c(theme::MUTED))
                .child(right),
        )
}

fn big_value(text: String) -> Div {
    div()
        .font_family(theme::MONO)
        .text_size(px(25.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::c(theme::TEXT))
        .child(text)
}

fn card_footer(left: String, right: String, right_hex: u32) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .font_family(theme::MONO)
                .text_size(px(9.))
                .text_color(theme::c(theme::MUTED))
                .child(left),
        )
        .child(
            div()
                .text_size(px(9.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::c(right_hex))
                .child(right),
        )
}

fn legend_text(text: String) -> Div {
    div()
        .font_family(theme::MONO)
        .text_size(px(8.8))
        .text_color(theme::c(theme::MUTED_BRIGHT))
        .child(text)
}

// ---------------------------------------------------------------------------
// Status strip
// ---------------------------------------------------------------------------

fn status_line(app: &ContainO) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px(px(2.))
        .child(dot(if app.engine_available() {
            theme::GREEN
        } else {
            theme::AMBER
        }))
        .child(mono_muted(app.status.clone(), 9.5))
        .child(div().flex_1())
        .child(micro(format!(
            "{} · {}",
            app.workspace_label().as_ref(),
            app.engine_status().as_ref()
        )))
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Row 2 — toolbar
// ---------------------------------------------------------------------------

fn toolbar(app: &mut ContainO, cx: &mut Context<ContainO>) -> AnyElement {
    let running = app.running_count();
    let stopped = app.stopped_count();
    let all = app.containers.len();
    let current = app.filter;

    let filter = div()
        .flex()
        .items_center()
        .gap_1()
        .child(filter_pill(
            "All",
            Some(all),
            None,
            current == ContainerFilter::All,
            ContainerFilter::All,
            cx,
        ))
        .child(filter_pill(
            "Running",
            Some(running),
            Some(theme::GREEN),
            current == ContainerFilter::Running,
            ContainerFilter::Running,
            cx,
        ))
        .child(filter_pill(
            "Stopped",
            Some(stopped),
            Some(theme::MUTED),
            current == ContainerFilter::Stopped,
            ContainerFilter::Stopped,
            cx,
        ));

    let switcher = div()
        .flex()
        .items_center()
        .gap(px(1.))
        .p(px(2.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::c(theme::BORDER))
        .bg(theme::c(theme::SURFACE))
        .child(view_toggle(
            "List",
            IconName::List,
            ContainerViewMode::List,
            app.view_mode,
            cx,
        ))
        .child(view_toggle(
            "Grid",
            IconName::LayoutGrid,
            ContainerViewMode::Grid,
            app.view_mode,
            cx,
        ))
        .child(view_toggle(
            "Stacks",
            IconName::Layers,
            ContainerViewMode::Stacks,
            app.view_mode,
            cx,
        ));

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(filter)
        .child(div().flex().items_center().gap_2().child(switcher).child(
            icon_btn("refresh-containers", IconName::RefreshCw, "Refresh").on_click(cx.listener(
                |this, _: &ClickEvent, _w, cx| {
                    this.refresh_containers(cx);
                },
            )),
        ))
        .into_any_element()
}

fn filter_pill(
    label: &'static str,
    count: Option<usize>,
    dot_color: Option<u32>,
    active: bool,
    filter: ContainerFilter,
    cx: &mut Context<ContainO>,
) -> AnyElement {
    let mut content = div().flex().items_center().gap_1();

    if let Some(color) = dot_color {
        content = content.child(dot(color));
    }
    content = content.child(label);
    if let Some(count) = count {
        content = content.child(
            div()
                .font_family(theme::MONO)
                .text_size(px(9.5))
                .text_color(theme::c(if active { theme::TEXT } else { theme::MUTED }))
                .child(count.to_string()),
        );
    }

    div()
        .id(format!("filter-{label}"))
        .flex()
        .items_center()
        .h(px(26.))
        .px(px(9.))
        .rounded(px(7.))
        .cursor_pointer()
        .text_size(px(11.))
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(theme::c(if active {
            theme::TEXT
        } else {
            theme::MUTED_BRIGHT
        }))
        .when(active, |this| this.bg(theme::c(theme::ACTIVE)))
        .hover(|style| style.bg(theme::c(theme::ELEVATED)))
        .child(content)
        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            this.filter = filter;
            cx.notify();
        }))
        .into_any_element()
}

fn view_toggle(
    label: &'static str,
    icon: IconName,
    mode: ContainerViewMode,
    current: ContainerViewMode,
    cx: &mut Context<ContainO>,
) -> AnyElement {
    Toggle::new(format!("view-{label}"))
        .ghost()
        .label(label)
        .icon(ic(icon))
        .checked(current == mode)
        .on_click(cx.listener(move |this, _checked: &bool, _window, cx| {
            this.view_mode = mode;
            cx.notify();
        }))
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Row 3A — list view
// ---------------------------------------------------------------------------

fn list_view(app: &mut ContainO, cx: &mut Context<ContainO>) -> AnyElement {
    let rows: Vec<(usize, Container)> = app
        .visible_containers()
        .into_iter()
        .map(|(ix, c)| (ix, c.clone()))
        .collect();
    let expanded = app.expanded;

    let mut body = card().flex().flex_col().overflow_hidden();
    body = body.child(list_header());

    if rows.is_empty() {
        body = body.child(empty_state());
    }

    for (ix, container) in &rows {
        let is_open = expanded == Some(*ix);
        body = body.child(list_row(app, *ix, container, is_open, cx));
        if is_open {
            body = body.child(list_detail(*ix, container, cx));
        }
    }

    body.into_any_element()
}

fn list_header() -> Div {
    div()
        .flex()
        .items_center()
        .h(px(34.))
        .px(px(12.))
        .bg(theme::c(theme::INSET))
        .border_b_1()
        .border_color(theme::c(theme::BORDER))
        .child(div().w(px(26.)).flex_shrink_0())
        .child(div().flex_1().child(caps("Container")))
        .child(div().w(px(96.)).flex_shrink_0().child(caps("Status")))
        .child(div().w(px(108.)).flex_shrink_0().child(caps("Port")))
        .child(div().w(px(58.)).flex_shrink_0().child(caps("CPU")))
        .child(div().w(px(78.)).flex_shrink_0().child(caps("Memory")))
        .child(
            div()
                .w(px(172.))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .child(caps("Controls")),
        )
}

fn list_row(
    _app: &mut ContainO,
    ix: usize,
    c: &Container,
    open: bool,
    cx: &mut Context<ContainO>,
) -> AnyElement {
    let running = c.is_running();
    let chevron = if open {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };

    let mut controls = div()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(0.))
        .w(px(172.))
        .flex_shrink_0();

    if running {
        controls = controls.child(
            icon_btn(format!("stop-{}", c.id), IconName::Square, "Stop").on_click(cx.listener(
                move |this, _: &ClickEvent, _w, cx| {
                    this.set_container_running(ix, false, cx);
                },
            )),
        );
    } else {
        controls = controls.child(
            icon_btn(format!("start-{}", c.id), IconName::Play, "Start").on_click(cx.listener(
                move |this, _: &ClickEvent, _w, cx| {
                    this.set_container_running(ix, true, cx);
                },
            )),
        );
    }
    controls = controls
        .child(
            icon_btn(format!("restart-{}", c.id), IconName::RotateCw, "Restart").on_click(
                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                    this.restart_container(ix, cx);
                }),
            ),
        )
        .child(
            icon_btn(format!("logs-{}", c.id), IconName::FileText, "Logs").on_click(cx.listener(
                move |this, _: &ClickEvent, _w, cx| {
                    this.open_logs(ix, cx);
                },
            )),
        )
        .child(
            icon_btn(
                format!("exec-{}", c.id),
                IconName::SquareTerminal,
                "Terminal",
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                this.open_terminal(ix, cx);
            })),
        )
        .child(
            icon_btn_tinted(
                format!("delete-{}", c.id),
                IconName::Trash,
                "Delete",
                theme::RED,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                this.delete_container(ix, cx);
            })),
        );

    let port = if c.port.as_ref() == "—" {
        mono_muted("—", 10.)
    } else {
        mono_sized(c.port.clone(), 10.)
    };

    div()
        .id(format!("row-{}", c.id))
        .flex()
        .items_center()
        .h(px(58.))
        .px(px(12.))
        .border_b_1()
        .border_color(theme::c(0x1B1E27))
        .cursor_pointer()
        .when(open, |this| this.bg(theme::c(0x101218)))
        .hover(|style| style.bg(theme::c(theme::SURFACE)))
        .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
            this.toggle_expanded(ix, cx);
        }))
        .child(
            Button::new(format!("chevron-{}", c.id))
                .ghost()
                .compact()
                .icon(ic(chevron))
                .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                    this.toggle_expanded(ix, cx);
                })),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::c(theme::TEXT))
                        .child(c.name.clone()),
                )
                .child(mono_muted(c.image.clone(), 9.)),
        )
        .child(div().w(px(96.)).flex_shrink_0().child(status_pill(running)))
        .child(
            div()
                .w(px(108.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_1()
                .child(port)
                .when(c.port.as_ref() != "—", |this| {
                    this.child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme::c(theme::MUTED))
                            .child(ic(IconName::ExternalLink)),
                    )
                }),
        )
        .child(
            div()
                .w(px(58.))
                .flex_shrink_0()
                .child(mono_sized(c.cpu.clone(), 10.)),
        )
        .child(
            div()
                .w(px(78.))
                .flex_shrink_0()
                .child(mono_sized(c.memory.clone(), 10.)),
        )
        .child(controls)
        .into_any_element()
}

fn list_detail(ix: usize, c: &Container, cx: &mut Context<ContainO>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .px(px(12.))
        .py(px(10.))
        .bg(theme::c(theme::INSET))
        .border_b_1()
        .border_color(theme::c(0x1B1E27))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(18.))
                .gap_y(px(6.))
                .child(kv("CPU", c.cpu.clone()))
                .child(kv("Memory", c.mem_detail.clone()))
                .child(kv("Net I/O", c.net_io.clone()))
                .child(kv("Block I/O", c.block_io.clone())),
        )
        .child(
            Button::new(format!("monitor-{ix}"))
                .secondary()
                .compact()
                .label("Open in Monitoring")
                .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                    this.navigate(Route::Monitoring, cx);
                })),
        )
        .into_any_element()
}

fn empty_state() -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .p(px(28.))
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::c(theme::TEXT))
                .child("No containers to show"),
        )
        .child(micro(
            "Pick another workspace or engine, or adjust the filter above",
        ))
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Row 3B — grid view
// ---------------------------------------------------------------------------

fn grid_view(app: &mut ContainO, cx: &mut Context<ContainO>) -> AnyElement {
    let rows: Vec<(usize, Container)> = app
        .visible_containers()
        .into_iter()
        .map(|(ix, c)| (ix, c.clone()))
        .collect();

    if rows.is_empty() {
        return empty_state();
    }

    let mut grid = div().grid().grid_cols(3).gap_3();
    for (ix, container) in &rows {
        grid = grid.child(grid_card(*ix, container, cx));
    }
    grid.into_any_element()
}

fn grid_card(ix: usize, c: &Container, cx: &mut Context<ContainO>) -> AnyElement {
    let running = c.is_running();

    let mut controls = div().flex().items_center().gap(px(0.));
    if running {
        controls = controls.child(
            icon_btn(format!("g-stop-{}", c.id), IconName::Square, "Stop").on_click(cx.listener(
                move |this, _: &ClickEvent, _w, cx| {
                    this.set_container_running(ix, false, cx);
                },
            )),
        );
    } else {
        controls = controls.child(
            icon_btn(format!("g-start-{}", c.id), IconName::Play, "Start").on_click(cx.listener(
                move |this, _: &ClickEvent, _w, cx| {
                    this.set_container_running(ix, true, cx);
                },
            )),
        );
    }
    controls = controls
        .child(
            icon_btn(format!("g-restart-{}", c.id), IconName::RotateCw, "Restart").on_click(
                cx.listener(move |this, _: &ClickEvent, _w, cx| {
                    this.restart_container(ix, cx);
                }),
            ),
        )
        .child(
            icon_btn(format!("g-logs-{}", c.id), IconName::FileText, "Logs").on_click(cx.listener(
                move |this, _: &ClickEvent, _w, cx| {
                    this.open_logs(ix, cx);
                },
            )),
        )
        .child(
            icon_btn(
                format!("g-exec-{}", c.id),
                IconName::SquareTerminal,
                "Terminal",
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                this.open_terminal(ix, cx);
            })),
        )
        .child(
            icon_btn_tinted(
                format!("g-delete-{}", c.id),
                IconName::Trash,
                "Delete",
                theme::RED,
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                this.delete_container(ix, cx);
            })),
        );

    card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::c(theme::TEXT))
                                .child(c.name.clone()),
                        )
                        .child(mono_muted(c.image.clone(), 9.)),
                )
                .child(status_pill(running)),
        )
        .child(
            div()
                .flex()
                .gap_3()
                .child(metric_cell("CPU", c.cpu.clone()))
                .child(metric_cell("Memory", c.memory.clone()))
                .child(metric_cell("Port", c.port.clone())),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(controls)
                .child(
                    icon_btn(
                        format!("g-monitor-{}", c.id),
                        IconName::ChartLine,
                        "Monitoring",
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
                        this.navigate(Route::Monitoring, cx);
                    })),
                ),
        )
        .into_any_element()
}

fn metric_cell(label: &'static str, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(1.))
        .flex_1()
        .child(
            div()
                .text_size(px(8.8))
                .text_color(theme::c(theme::MUTED))
                .child(label),
        )
        .child(
            div()
                .font_family(theme::MONO)
                .text_size(px(11.5))
                .text_color(theme::c(theme::TEXT))
                .child(value.into()),
        )
}

// ---------------------------------------------------------------------------
// Row 3C — stacks view
// ---------------------------------------------------------------------------

fn stacks_view(app: &mut ContainO, cx: &mut Context<ContainO>) -> AnyElement {
    let mut groups: Vec<(SharedString, Vec<(usize, Container)>)> = Vec::new();

    for (ix, c) in app.containers.iter().enumerate() {
        let key = c.stack();
        if let Some((_, items)) = groups
            .iter_mut()
            .find(|(name, _)| name.as_ref() == key.as_ref())
        {
            items.push((ix, c.clone()));
        } else {
            groups.push((key, vec![(ix, c.clone())]));
        }
    }

    if groups.is_empty() {
        return empty_state();
    }

    let mut grid = div().grid().grid_cols(3).gap_3();
    for (name, items) in groups {
        grid = grid.child(stack_card(name, items, cx));
    }
    grid.into_any_element()
}

fn stack_card(
    name: SharedString,
    items: Vec<(usize, Container)>,
    cx: &mut Context<ContainO>,
) -> AnyElement {
    let running = items.iter().filter(|(_, c)| c.is_running()).count();

    let mut chips = div().flex().flex_wrap().gap_1();
    for (ix, c) in items.iter() {
        let ix = *ix;
        let color = if c.is_running() {
            theme::GREEN
        } else {
            theme::MUTED
        };
        chips = chips.child(
            div()
                .id(format!("chip-{}", c.id))
                .flex()
                .items_center()
                .gap_1()
                .px(px(6.))
                .py(px(2.))
                .rounded(px(6.))
                .border_1()
                .border_color(theme::c(theme::BORDER))
                .bg(theme::c(theme::ELEVATED))
                .cursor_pointer()
                .child(dot(color))
                .child(mono_sized(c.name.clone(), 9.5))
                .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
                    this.expanded = Some(ix);
                    this.view_mode = ContainerViewMode::List;
                    cx.notify();
                })),
        );
    }

    card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::c(theme::TEXT))
                                .child(name),
                        )
                        .child(caps("stack")),
                )
                .child(micro(format!("{} container(s)", items.len()))),
        )
        .child(chips)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(card_footer(
                    format!("{running} running"),
                    format!("{} stopped", items.len().saturating_sub(running)),
                    theme::MUTED_BRIGHT,
                )),
        )
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Console drawer
// ---------------------------------------------------------------------------

fn console_card(
    console: &Console,
    exec_input: &Entity<InputState>,
    cx: &mut Context<ContainO>,
) -> AnyElement {
    let mut header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::c(theme::TEXT))
                        .child(console.title.clone()),
                )
                .child(micro(if console.terminal {
                    "non-interactive exec"
                } else {
                    "tail 300"
                })),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .when(!console.terminal, |this| {
                    this.child(
                        icon_btn("console-refresh", IconName::RefreshCw, "Refresh").on_click(
                            cx.listener(|this, _: &ClickEvent, _w, cx| {
                                this.refresh_console(cx);
                            }),
                        ),
                    )
                })
                .child(
                    icon_btn_tinted("console-close", IconName::X, "Close", theme::MUTED).on_click(
                        cx.listener(|this, _: &ClickEvent, _w, cx| {
                            this.close_console(cx);
                        }),
                    ),
                ),
        );

    if console.terminal {
        header = header.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Input::new(exec_input).flex_1().cleanable(true))
                .child(
                    Button::new("console-run")
                        .primary()
                        .compact()
                        .label("Run")
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.run_exec(window, cx);
                        })),
                ),
        );
    }

    let output = if console.loading && console.output.is_empty() {
        "Fetching…".to_string()
    } else if console.loading {
        format!("{}\n…", console.output)
    } else if console.output.is_empty() {
        "(empty)".to_string()
    } else {
        console.output.clone()
    };

    card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_2()
        .child(header)
        .child(
            div()
                .id("console-scroll")
                .max_h(px(240.))
                .min_h(px(72.))
                .overflow_y_scroll()
                .p(px(10.))
                .rounded(px(8.))
                .bg(theme::c(theme::INSET))
                .border_1()
                .border_color(theme::c(theme::BORDER))
                .font_family(theme::MONO)
                .text_size(px(9.8))
                .text_color(theme::c(0x9AA3B5))
                .child(output),
        )
        .into_any_element()
}
