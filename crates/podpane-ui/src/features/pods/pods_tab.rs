use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use podpane_core::model::PodSummary;
use podpane_engine::PodAction;

use crate::components::{
    BadgeTone, EmptyState, IconButton, PaneButton, StatusBadge, StatusDot, StatusTone,
};
use crate::icons::lucide_icon;
use crate::state::{ActiveOverlay, AppState, ConfirmActionKind};
use crate::theme::PodpaneThemeExt;

pub fn render_pods_tab(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    if state.pods.is_empty() {
        return EmptyState::new(
            IconName::Boxes,
            "No Podman pods on this host",
            "Create a Pod to share loopback networking & IPC namespaces across containers, or play a Kubernetes YAML.",
        )
        .action(
            PaneButton::new("pods-empty-create", "Create Pod")
                .primary()
                .icon(IconName::Plus)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.update(cx, |s, _| {
                        s.active_overlay = ActiveOverlay::CreatePod;
                    });
                    cx.notify();
                })),
        )
        .into_any_element();
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .children(state.pods.iter().map(|pod| render_pod_card(pod, state, cx)))
        .into_any_element()
}

fn render_pod_card(
    pod: &PodSummary,
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let expanded = state.expanded_pods.contains(&pod.id.0);
    let is_running = pod.status.eq_ignore_ascii_case("running");
    let tone = if is_running {
        StatusTone::Green
    } else if pod.status.eq_ignore_ascii_case("degraded") {
        StatusTone::Amber
    } else {
        StatusTone::Muted
    };

    let pod_toggle_id = pod.id.0.clone();
    let pod_action_id = pod.id.clone();
    let pod_restart_id = pod.id.clone();
    let pod_kube_id = pod.id.clone();
    let pod_rm_id = pod.id.clone();
    let pod_rm_name = pod.name.clone();

    div()
        .id(format!("pod-card-{}", pod.id.0))
        .test_support()
        .w_full()
        .rounded(tokens.radius_card)
        .bg(tokens.bg_elevated)
        .border_1()
        .border_color(tokens.line_hairline)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .id(format!("pod-hdr-{}", pod.id.0))
                .test_support()
                .px(px(14.0))
                .py(px(10.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state
                        .update(cx, |s, _| s.toggle_pod_expanded(&pod_toggle_id));
                    cx.notify();
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(lucide_icon(
                            if expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            },
                            px(13.0),
                            tokens.text_muted,
                        ))
                        .child(StatusDot::new(tone))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .child(pod.name.clone()),
                        )
                        .child(StatusBadge::new(
                            format!("shared {}", pod.shared_namespaces.join(" · ")),
                            BadgeTone::Neutral,
                        ))
                        .when(!pod.ports.is_empty(), |row| {
                            row.child(
                                div()
                                    .font_family("JetBrainsMono Nerd Font")
                                    .text_size(px(11.0))
                                    .text_color(tokens.text_muted)
                                    .child(pod.ports.join(", ")),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            PaneButton::new(
                                format!("pod-toggle-{}", pod.id.0),
                                if is_running { "Stop Pod" } else { "Start Pod" },
                            )
                            .secondary()
                            .compact_height()
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    let action = if is_running {
                                        PodAction::Stop
                                    } else {
                                        PodAction::Start
                                    };
                                    this.state.update(cx, |s, _| {
                                        s.run_pod_action(&pod_action_id, action)
                                    });
                                    cx.notify();
                                },
                            )),
                        )
                        .child(
                            PaneButton::new(format!("pod-restart-{}", pod.id.0), "Restart")
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.state.update(cx, |s, _| {
                                        s.run_pod_action(&pod_restart_id, PodAction::Restart);
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new(format!("pod-kube-{}", pod.id.0), "Export Kube YAML")
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    let yaml = this
                                        .state
                                        .update(cx, |s, _| s.export_pod_kube_yaml(&pod_kube_id));
                                    cx.write_to_clipboard(ClipboardItem::new_string(yaml));
                                    cx.notify();
                                })),
                        )
                        .child(
                            IconButton::new(format!("pod-rm-{}", pod.id.0), IconName::Trash)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.state.update(cx, |s, _| {
                                        s.pending_confirm = Some(ConfirmActionKind::RemovePod {
                                            id: pod_rm_id.clone(),
                                            name: pod_rm_name.clone(),
                                        });
                                        s.active_overlay = ActiveOverlay::ConfirmAction;
                                    });
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .when(expanded, |card| {
            card.child(
                div()
                    .border_t_1()
                    .border_color(tokens.line_hairline)
                    .px(px(14.0))
                    .py(px(10.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .gap(px(10.0))
                            .text_size(px(11.0))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(tokens.text_muted)
                            .child(div().w(px(160.0)).child("Container"))
                            .child(div().w(px(80.0)).child("Role"))
                            .child(div().flex_1().child("Image"))
                            .child(div().w(px(120.0)).child("Loopback")),
                    )
                    .when_some(pod.infra_id.as_ref(), |tbl, infra_id| {
                        tbl.child(
                            div()
                                .py(px(5.0))
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(160.0))
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_size(px(12.0))
                                        .child(infra_id.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(80.0))
                                        .child(StatusBadge::new("Infra", BadgeTone::Neutral)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_size(px(11.0))
                                        .text_color(tokens.text_muted)
                                        .child("localhost/podman-pause"),
                                )
                                .child(
                                    div()
                                        .w(px(120.0))
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_size(px(11.0))
                                        .text_color(tokens.text_secondary)
                                        .child("shared netns"),
                                ),
                        )
                    })
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(tokens.text_muted)
                            .child(format!("{} member containers in pod.", pod.container_count)),
                    ),
            )
        })
        .into_any_element()
}
