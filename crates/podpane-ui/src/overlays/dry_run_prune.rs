use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::components::{BadgeTone, IconButton, PaneButton, StatusBadge};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

pub fn format_bytes(bytes: u64) -> String {
    const GB: f64 = 1_000_000_000.0;
    const MB: f64 = 1_000_000.0;
    if bytes as f64 >= GB {
        format!("{:.2} GB", bytes as f64 / GB)
    } else if bytes as f64 >= MB {
        format!("{:.1} MB", bytes as f64 / MB)
    } else {
        format!("{bytes} B")
    }
}

pub fn render_dry_run_prune_modal(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let plan = state.dry_run_prune_plan.clone().unwrap_or_default();

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(500.0))
                .id("dry-run-prune-modal")
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(14.0))
                        .border_b_1()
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
                                        .text_size(px(15.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(tokens.text_primary)
                                        .child("Dry-Run Prune Preview"),
                                )
                                .child(StatusBadge::new("Safe Dry-Run", BadgeTone::Amber)),
                        )
                        .child(
                            IconButton::new("close-dry-run-prune", IconName::X).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .p(px(12.0))
                                .rounded(tokens.radius_card)
                                .bg(tokens.bg_inset)
                                .border_1()
                                .border_color(tokens.line_hairline)
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(tokens.text_secondary)
                                        .child("Estimated Reclaimable Disk Space"),
                                )
                                .child(
                                    div()
                                        .text_size(px(18.0))
                                        .font_weight(gpui_kit::FontWeight::BOLD)
                                        .text_color(tokens.status_green)
                                        .child(format_bytes(plan.reclaimable_bytes)),
                                ),
                        )
                        .child(prune_group_row(
                            cx,
                            "Target Images",
                            &plan.target_images,
                            "No dangling/unused images matched",
                        ))
                        .child(prune_group_row(
                            cx,
                            "Stopped Containers",
                            &plan.target_containers,
                            "No stopped containers matched",
                        ))
                        .child(prune_group_row(
                            cx,
                            "Unused Volumes",
                            &plan.target_volumes,
                            "Volumes preserved (not selected or in use)",
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(12.0))
                                .text_color(tokens.text_muted)
                                .child("Build cache included in estimate")
                                .child(format_bytes(plan.build_cache_bytes)),
                        ),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(12.0))
                        .border_t_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            PaneButton::new("prune-cancel", "Cancel")
                                .secondary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("prune-confirm-execute", "Confirm & Prune")
                                .danger()
                                .icon(IconName::Trash)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.confirm_execute_prune());
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
}

fn prune_group_row(
    cx: &gpui_kit::App,
    label: &str,
    items: &[String],
    empty_text: &str,
) -> AnyElement {
    let tokens = &cx.podpane_theme().tokens;
    let summary = if items.is_empty() {
        empty_text.to_string()
    } else {
        items.join(", ")
    };

    div()
        .p(px(10.0))
        .rounded(tokens.radius_control)
        .bg(tokens.bg_inset)
        .border_1()
        .border_color(tokens.line_hairline)
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(tokens.text_primary)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(tokens.text_muted)
                        .child(format!("{} items", items.len())),
                ),
        )
        .child(
            div()
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .child(summary),
        )
        .into_any_element()
}
