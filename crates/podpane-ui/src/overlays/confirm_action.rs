use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};

use crate::components::{IconButton, PaneButton};
use crate::icons::lucide_icon;
use crate::state::{AppState, ConfirmActionKind};
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

pub fn render_confirm_action_modal(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let Some(action) = state.pending_confirm.as_ref() else {
        return div().into_any_element();
    };

    let is_container_remove = matches!(
        action,
        ConfirmActionKind::RemoveContainer { .. } | ConfirmActionKind::BulkRemoveContainers { .. }
    );
    let (title, detail) = match action {
        ConfirmActionKind::RemoveContainer { name, .. } => (
            format!("Remove \"{name}\"?"),
            "This stops and permanently removes the container and its writable layer.".to_string(),
        ),
        ConfirmActionKind::BulkRemoveContainers { ids } => (
            format!("Remove {} selected containers?", ids.len()),
            "Selected containers and their writable layers will be permanently deleted."
                .to_string(),
        ),
        ConfirmActionKind::RemoveImage { label, .. } => (
            format!("Remove image \"{label}\"?"),
            "Any stopped containers referencing this image may block deletion unless forced."
                .to_string(),
        ),
        ConfirmActionKind::RemoveVolume { name } => (
            format!("Remove volume \"{name}\"?"),
            "All files stored in this volume will be permanently deleted.".to_string(),
        ),
        ConfirmActionKind::RemoveNetwork { name, .. } => (
            format!("Remove network \"{name}\"?"),
            "Containers must be disconnected before removing a custom network.".to_string(),
        ),
        ConfirmActionKind::RemovePod { name, .. } => (
            format!("Remove pod \"{name}\"?"),
            "Stops the pod and removes its infra container and member bindings.".to_string(),
        ),
    };

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(440.0))
                .id("confirm-action-modal")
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
                                .child(lucide_icon(
                                    IconName::TriangleAlert,
                                    px(16.0),
                                    tokens.status_rose,
                                ))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(tokens.text_primary)
                                        .child(title),
                                ),
                        )
                        .child(
                            IconButton::new("close-confirm-modal", IconName::X).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.pending_confirm = None;
                                        s.close_overlay();
                                    });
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
                                .text_size(px(13.0))
                                .text_color(tokens.text_secondary)
                                .child(detail),
                        )
                        .when(is_container_remove, |col| {
                            let checked = state.remove_dependents_checked;
                            col.child(
                                div()
                                    .id("confirm-dependents-toggle")
                                    .test_support()
                                    .px(px(10.0))
                                    .py(px(8.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_inset)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.remove_dependents_checked =
                                                !s.remove_dependents_checked;
                                        });
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .w(px(16.0))
                                            .h(px(16.0))
                                            .rounded(px(4.0))
                                            .bg(if checked {
                                                tokens.accent_default
                                            } else {
                                                tokens.bg_control
                                            })
                                            .border_1()
                                            .border_color(if checked {
                                                tokens.accent_default
                                            } else {
                                                tokens.line_strong
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(checked, |b| {
                                                b.child(lucide_icon(
                                                    IconName::Check,
                                                    px(10.0),
                                                    tokens.text_on_accent,
                                                ))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(tokens.text_secondary)
                                            .child("Also remove dependent containers (Podman)"),
                                    ),
                            )
                        }),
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
                            PaneButton::new("confirm-cancel-btn", "Cancel")
                                .secondary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.pending_confirm = None;
                                        s.close_overlay();
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("confirm-destructive-btn", "Remove")
                                .primary()
                                .icon(IconName::Trash)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.trigger_confirmed_action(cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}
