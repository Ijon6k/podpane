//! Maintenance: live storage summary, host/engine allocation, deep prune.
//! Every value comes from `backend::StorageReport` (podman/docker `system df`).

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::Disableable;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::app::ContainO;
use crate::models::system::{format_bytes, PruneKind};
use crate::theme;
use crate::ui::charts::segmented_bar;
use crate::ui::components::{caps, card, legend, micro, section_title};

pub fn render(app: &mut ContainO, _window: &mut Window, cx: &mut Context<ContainO>) -> AnyElement {
    div()
        .p(px(20.))
        .flex()
        .flex_col()
        .gap_4()
        .child(summary_row(app))
        .child(allocation_card(app))
        .child(prune_card(app, cx))
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Row 1 — summary cards
// ---------------------------------------------------------------------------

fn summary_row(app: &ContainO) -> AnyElement {
    let containers_value = format!("{} / {}", app.running_count(), app.containers.len());
    let containers_sub = format!(
        "{} stopped ({})",
        app.stopped_count(),
        prune_size(app, PruneKind::StoppedContainers)
    );

    let images_value = app.images_total.to_string();
    let images_sub = format!(
        "{} unused ({})",
        app.images_unused,
        prune_size(app, PruneKind::UnusedImages)
    );

    let volumes_value = format!("{:.2} GB", app.storage.volumes_gb);
    let volumes_sub = format!("{} volumes", app.volumes_total);

    let engine_value = format!("v{}", app.engine_version().unwrap_or("?"));
    let engine_sub = format!(
        "{} CPUs  {:.0} GB RAM",
        app.metrics.cores, app.metrics.mem_total_gb
    );

    div()
        .grid()
        .grid_cols(4)
        .gap_3()
        .child(summary_card("Containers", containers_value, containers_sub))
        .child(summary_card("Images", images_value, images_sub))
        .child(summary_card("Volumes", volumes_value, volumes_sub))
        .child(summary_card("Engine", engine_value, engine_sub))
        .into_any_element()
}

fn summary_card(title: &'static str, value: String, sub: String) -> AnyElement {
    card()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_2()
        .child(caps(title))
        .child(
            div()
                .font_family(theme::MONO)
                .text_size(px(21.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::c(theme::TEXT))
                .child(value),
        )
        .child(micro(sub))
        .into_any_element()
}

fn prune_size(app: &ContainO, kind: PruneKind) -> String {
    app.prune_items
        .get(kind.index())
        .map(|item| {
            if item.size.is_empty() {
                "0 B".to_string()
            } else {
                item.size.clone()
            }
        })
        .unwrap_or_else(|| "0 B".to_string())
}

// ---------------------------------------------------------------------------
// Row 2 — host & engine storage allocation
// ---------------------------------------------------------------------------

fn allocation_card(app: &ContainO) -> AnyElement {
    let s = app.storage;
    let total = s.total_gb().max(0.001);
    let used = s.used_gb();

    let bar = segmented_bar(
        vec![
            (s.host_gb / total, theme::SLATE),
            (s.images_gb / total, theme::PURPLE),
            (s.volumes_gb / total, theme::AMBER),
            (s.containers_gb / total, theme::BLUE),
            (s.cache_gb / total, theme::TEAL),
            (s.free_gb / total, theme::ACTIVE),
        ],
        10.,
    );

    card()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::c(theme::TEXT))
                                .child("Host & Engine Storage Allocation"),
                        )
                        .child(micro(
                            "Host disk (sysinfo) + engine artifacts (`system df`)",
                        )),
                )
                .child(
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(10.))
                        .text_color(theme::c(theme::MUTED_BRIGHT))
                        .child(format!(
                            "{:.1} GB used of {:.0} GB   {:.1} GB free",
                            used,
                            s.total_gb(),
                            s.free_gb
                        )),
                ),
        )
        .child(bar)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(16.))
                .gap_y(px(6.))
                .child(legend(theme::SLATE, format!("Host {}", g_label(s.host_gb))))
                .child(legend(
                    theme::PURPLE,
                    format!("Images {}", g_label(s.images_gb)),
                ))
                .child(legend(
                    theme::AMBER,
                    format!("Volumes {}", g_label(s.volumes_gb)),
                ))
                .child(legend(
                    theme::BLUE,
                    format!("Containers {}", g_label(s.containers_gb)),
                ))
                .child(legend(
                    theme::TEAL,
                    format!("Cache {}", g_label(s.cache_gb)),
                ))
                .child(legend(0x2A2F3D, format!("Free {}", g_label(s.free_gb)))),
        )
        .into_any_element()
}

fn g_label(value: f32) -> String {
    if value >= 10.0 {
        format!("{value:.1}G")
    } else {
        format!("{value:.2}G")
    }
}

// ---------------------------------------------------------------------------
// Row 3 — deep prune
// ---------------------------------------------------------------------------

fn prune_card(app: &mut ContainO, cx: &mut Context<ContainO>) -> AnyElement {
    let selected = app.selected_prune_count();
    let bytes = app.selected_prune_bytes();
    let label = if selected == 0 {
        "Nothing selected".to_string()
    } else if bytes == 0 {
        format!("Prune {selected} selected")
    } else {
        format!("Prune {selected} selected ({})", format_bytes(bytes))
    };

    let prune_btn = Button::new("deep-prune")
        .danger()
        .outline()
        .label(label)
        .disabled(selected == 0)
        .on_click(cx.listener(|this, _: &ClickEvent, _w, cx| {
            this.prune_selected(cx);
        }));

    let mut grid = div().grid().grid_cols(2).gap_2();

    for (ix, item) in app.prune_items.clone().into_iter().enumerate() {
        let checked = app.prune_selected.get(ix).copied().unwrap_or(false);
        grid = grid.child(prune_row(ix, &item, checked, cx));
    }

    card()
        .p(px(16.))
        .flex()
        .flex_col()
        .gap_3()
        .child(section_title(
            "Deep prune",
            Some(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(theme::c(theme::MUTED))
                            .child("Select unused artifacts to reclaim disk space safely."),
                    )
                    .child(prune_btn)
                    .into_any_element(),
            ),
        ))
        .child(grid)
        .into_any_element()
}

fn prune_row(
    ix: usize,
    item: &crate::models::system::PruneItem,
    checked: bool,
    cx: &mut Context<ContainO>,
) -> AnyElement {
    let size_color = if item.size.is_empty() {
        theme::MUTED
    } else {
        theme::AMBER
    };

    let mut right = div()
        .font_family(theme::MONO)
        .text_size(px(10.))
        .text_color(theme::c(size_color));
    if !item.size.is_empty() {
        right = right.child(item.size.clone());
    }

    div()
        .flex()
        .items_center()
        .gap_3()
        .p(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme::c(if checked { 0x2A2F3D } else { theme::BORDER }))
        .bg(theme::c(if checked { theme::SURFACE } else { 0x101218 }))
        .child(
            Checkbox::new(format!("prune-{ix}"))
                .checked(checked)
                .on_change(cx.listener(move |this, value: &bool, _window, cx| {
                    if let Some(flag) = this.prune_selected.get_mut(ix) {
                        *flag = *value;
                    }
                    cx.notify();
                })),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::c(theme::TEXT))
                        .child(item.name()),
                )
                .child(micro(item.detail.clone())),
        )
        .child(right)
        .into_any_element()
}
