use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};

use crate::components::{BadgeTone, EmptyState, PaneButton, SectionCard, StatusBadge};
use crate::overlays::dry_run_prune::format_bytes;
use crate::state::{AppState, StorageScale};
use crate::theme::PodpaneThemeExt;

pub fn render_storage_prune(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let total_used: u64 = state
        .storage_breakdown
        .categories
        .iter()
        .map(|c| c.size_bytes)
        .sum();
    let is_percent = state.storage_scale == StorageScale::Percent;
    let host_total = state.storage_breakdown.host_total_bytes;
    let denominator = if is_percent && host_total > 0 {
        host_total.max(total_used)
    } else {
        total_used
    };
    let engine_label = if total_used > 0 {
        format!("Engine Only ({})", format_bytes(total_used))
    } else {
        "Engine Only".to_string()
    };
    let host_label = if host_total > 0 {
        format!("Relative to Host ({})", format_bytes(host_total))
    } else {
        "Relative to Host".to_string()
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            SectionCard::new("Disk Usage Breakdown & Prune Policy")
                .header_right(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(scale_pill(
                            "storage-scale-abs",
                            &engine_label,
                            !is_percent,
                            StorageScale::Absolute,
                            cx,
                        ))
                        .child(scale_pill(
                            "storage-scale-pct",
                            &host_label,
                            is_percent,
                            StorageScale::Percent,
                            cx,
                        ))
                        .child(
                            PaneButton::new("mon-open-prune-btn", "Dry-Run Prune...")
                                .danger()
                                .compact_height()
                                .icon(IconName::Trash)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.open_dry_run_prune());
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(filter_toggle(
                            "prune-opt-dangling",
                            "Dangling Images",
                            state.prune_options.dangling_images,
                            cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.prune_options.dangling_images =
                                        !s.prune_options.dangling_images;
                                });
                                cx.notify();
                            }),
                            cx,
                        ))
                        .child(filter_toggle(
                            "prune-opt-containers",
                            "Stopped Containers",
                            state.prune_options.stopped_containers,
                            cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.prune_options.stopped_containers =
                                        !s.prune_options.stopped_containers;
                                });
                                cx.notify();
                            }),
                            cx,
                        ))
                        .child(filter_toggle(
                            "prune-opt-volumes",
                            "Unused Volumes (Danger)",
                            state.prune_options.unused_volumes,
                            cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.prune_options.unused_volumes =
                                        !s.prune_options.unused_volumes;
                                });
                                cx.notify();
                            }),
                            cx,
                        )),
                )
                .when(denominator > 0 && !state.storage_breakdown.categories.is_empty(), |card| {
                    let tokens_ref = &tokens;
                    let segments: Vec<(String, u64, gpui_kit::Hsla)> = state
                        .storage_breakdown
                        .categories
                        .iter()
                        .filter(|c| c.size_bytes > 0)
                        .map(|cat| {
                            let color = match cat.label.as_str() {
                                "Images" => tokens_ref.accent_default,
                                "Volumes" => tokens_ref.status_green,
                                "Build Cache" => tokens_ref.status_amber,
                                _ => tokens_ref.chart_neutral,
                            };
                            (cat.label.clone(), cat.size_bytes, color)
                        })
                        .collect();
                    let remainder = if is_percent && host_total > total_used {
                        host_total.saturating_sub(total_used)
                    } else {
                        0
                    };
                    card.child(
                        div()
                            .px(px(12.0))
                            .py(px(10.0))
                            .rounded(tokens.radius_control)
                            .bg(tokens.bg_inset)
                            .border_1()
                            .border_color(tokens.line_hairline)
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .h(px(12.0))
                                    .w_full()
                                    .rounded(tokens.radius_bar)
                                    .bg(tokens.chart_track)
                                    .overflow_hidden()
                                    .flex()
                                    .children(segments.iter().map(|(_, size, color)| {
                                        let ratio = (*size as f64 / denominator as f64).clamp(0.01, 1.0) as f32;
                                        div()
                                            .h_full()
                                            .w(gpui_kit::relative(ratio))
                                            .bg(*color)
                                    }))
                                    .when(remainder > 0, |bar| {
                                        let ratio = (remainder as f64 / denominator as f64).clamp(0.01, 1.0) as f32;
                                        bar.child(
                                            div()
                                                .h_full()
                                                .w(gpui_kit::relative(ratio))
                                                .bg(tokens.chart_track),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .gap(px(12.0))
                                    .children(segments.into_iter().map(|(label, size, color)| {
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(div().w(px(8.0)).h(px(8.0)).rounded(px(2.0)).bg(color))
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(tokens.text_secondary)
                                                    .child(format!("{label}: {}", format_bytes(size))),
                                            )
                                    })),
                            ),
                    )
                })
                .when(state.storage_breakdown.host_total_bytes > 0, |card| {
                    let host_total = state.storage_breakdown.host_total_bytes;
                    let host_free = state.storage_breakdown.host_free_bytes;
                    let host_used = host_total.saturating_sub(host_free);
                    let used_pct = ((host_used as f64 / host_total as f64) * 100.0).clamp(0.0, 100.0);
                    card.child(
                        div()
                            .px(px(12.0))
                            .py(px(10.0))
                            .rounded(tokens.radius_control)
                            .bg(tokens.bg_control)
                            .border_1()
                            .border_color(tokens.line_hairline)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .text_color(tokens.text_primary)
                                            .child("Host / WSL2 Virtual Disk"),
                                    )
                                    .child(
                                        div()
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_size(px(11.0))
                                            .text_color(tokens.text_muted)
                                            .child(format!(
                                                "{} used of {} ({:.1}%)",
                                                format_bytes(host_used),
                                                format_bytes(host_total),
                                                used_pct
                                            )),
                                    ),
                            )
                            .child(StatusBadge::new(
                                format!("{} free", format_bytes(host_free)),
                                BadgeTone::Green,
                            )),
                    )
                })
                .child(if state.storage_breakdown.categories.is_empty() {
                    EmptyState::new(
                        IconName::HardDrive,
                        "No Storage Telemetry Collected",
                        "Query docker/podman system df to inspect disk usage and reclaimable layers.",
                    )
                    .into_any_element()
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .children(state.storage_breakdown.categories.iter().enumerate().map(
                            |(i, cat)| {
                                let pct = if total_used == 0 {
                                    0.0
                                } else {
                                    (cat.size_bytes as f64 / total_used as f64) * 100.0
                                };
                                let value_text = if is_percent {
                                    format!("{pct:.1}%")
                                } else {
                                    format_bytes(cat.size_bytes)
                                };
                                div()
                                    .id(("storage-cat", i))
                                    .px(px(12.0))
                                    .py(px(10.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_inset)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.0))
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                    .text_color(tokens.text_primary)
                                                    .child(cat.label.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(tokens.text_muted)
                                                    .child(format!(
                                                        "{} total ({} active)",
                                                        cat.total_count, cat.active_count
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.0))
                                            .child(StatusBadge::new(
                                                format!("Reclaimable {}", format_bytes(cat.reclaimable_bytes)),
                                                BadgeTone::Amber,
                                            ))
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .font_family("JetBrainsMono Nerd Font")
                                                    .text_color(tokens.text_primary)
                                                    .child(value_text),
                                            ),
                                    )
                            },
                        ))
                        .into_any_element()
                }),
        )
        .into_any_element()
}

fn scale_pill(
    id: &'static str,
    label: &str,
    active: bool,
    scale: StorageScale,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(26.0))
        .px(px(10.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_inset
        })
        .border_1()
        .border_color(if active {
            tokens.accent_default
        } else {
            tokens.line_hairline
        })
        .flex()
        .items_center()
        .text_size(px(11.0))
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.storage_scale = scale);
            cx.notify();
        }))
        .child(label.to_string())
}

fn filter_toggle(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(26.0))
        .px(px(10.0))
        .rounded(tokens.radius_control)
        .bg(if enabled {
            tokens.bg_selected
        } else {
            tokens.bg_inset
        })
        .border_1()
        .border_color(if enabled {
            tokens.accent_default
        } else {
            tokens.line_hairline
        })
        .flex()
        .items_center()
        .text_size(px(11.0))
        .text_color(if enabled {
            tokens.text_primary
        } else {
            tokens.text_muted
        })
        .cursor_pointer()
        .on_click(on_click)
        .child(if enabled {
            format!("✓ {label}")
        } else {
            label.to_string()
        })
}
