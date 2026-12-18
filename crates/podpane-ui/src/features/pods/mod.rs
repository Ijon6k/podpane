pub mod pods_tab;
pub mod quadlet_tab;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};

use crate::components::{EmptyState, PaneButton};
use crate::state::{ActiveOverlay, AppRoute, AppState, DeploySubTab, PodsSubTab};
use crate::theme::PodpaneThemeExt;

pub fn render_pods(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    if !state.is_active_host_podman() {
        return div()
            .id("pods-docker-empty")
            .test_support()
            .flex_1()
            .w_full()
            .child(
                EmptyState::new(
                    IconName::Boxes,
                    "Pods & Quadlets are available on Podman hosts",
                    "The active host is running Docker Engine. Switch to a local Podman machine, WSL2 Podman distro, or remote Podman SSH host to manage pods, Quadlet units, and systemd services.",
                )
                .action(
                    PaneButton::new("pods-switch-host-btn", "Switch Podman Host")
                        .primary()
                        .icon(IconName::Server)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| {
                                s.active_overlay = ActiveOverlay::HostSwitcher;
                            });
                            cx.notify();
                        })),
                ),
            )
            .into_any_element();
    }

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
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(sub_tab(
                            "pods-tab-pods",
                            format!("Pods ({})", state.pods.len()),
                            state.pods_sub_tab == PodsSubTab::Pods,
                            PodsSubTab::Pods,
                            cx,
                        ))
                        .child(sub_tab(
                            "pods-tab-quadlets",
                            format!("Quadlet & Systemd ({})", state.quadlets.len()),
                            state.pods_sub_tab == PodsSubTab::Quadlets,
                            PodsSubTab::Quadlets,
                            cx,
                        ))
                        .child(sub_tab(
                            "pods-tab-logs",
                            "Systemd Logs".to_string(),
                            state.pods_sub_tab == PodsSubTab::SystemdLogs,
                            PodsSubTab::SystemdLogs,
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            PaneButton::new("pods-play-kube-btn", "Play Kube YAML")
                                .secondary()
                                .compact_height()
                                .icon(IconName::FileCode)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.deploy_sub_tab = DeploySubTab::PodKube;
                                        s.navigate(AppRoute::Deploy);
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("pods-create-btn", "Create Pod")
                                .primary()
                                .compact_height()
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.active_overlay = ActiveOverlay::CreatePod;
                                    });
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .child(match state.pods_sub_tab {
            PodsSubTab::Pods => pods_tab::render_pods_tab(state, cx),
            PodsSubTab::Quadlets => quadlet_tab::render_quadlet_tab(state, cx),
            PodsSubTab::SystemdLogs => quadlet_tab::render_systemd_logs_only(state, cx),
        })
        .when_some(state.exported_kube_yaml.as_ref(), |col, yaml| {
            let tokens = &cx.podpane_theme().tokens;
            col.child(
                div()
                    .p(px(12.0))
                    .rounded(tokens.radius_card)
                    .bg(tokens.bg_inset)
                    .border_1()
                    .border_color(tokens.line_hairline)
                    .font_family("JetBrainsMono Nerd Font")
                    .text_size(px(11.0))
                    .text_color(tokens.text_secondary)
                    .child(yaml.clone()),
            )
        })
        .into_any_element()
}

fn sub_tab(
    id: &'static str,
    label: String,
    active: bool,
    tab: PodsSubTab,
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
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.pods_sub_tab = tab);
            cx.notify();
        }))
        .child(label)
}
