use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled,
    TestSupportExt as _, div, px,
};
use podpane_core::model::{HostStatus, HostTransport, RuntimeKind};

use crate::components::{NavItem, StatusDot, StatusTone};
use crate::icons::lucide_icon;
use crate::state::{ActiveOverlay, AppRoute, AppState};
use crate::theme::PodpaneThemeExt;

pub fn render_sidebar(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    let collapsed = state.sidebar_collapsed;
    let width = if collapsed { px(56.0) } else { px(232.0) };

    let (host_name, host_subtitle, host_tone, host_icon) = match state.active_host() {
        Some(host) => {
            let tone = match host.status {
                HostStatus::Connected { .. } => StatusTone::Green,
                HostStatus::Reconnecting { .. } | HostStatus::SocketInactive => StatusTone::Amber,
                HostStatus::Stopped => StatusTone::Muted,
                HostStatus::Error(_) => StatusTone::Rose,
            };
            let transport_label = match &host.transport {
                HostTransport::LocalUnixSocket { .. } => "Local Socket",
                HostTransport::WindowsNamedPipe { .. } => "Windows Pipe",
                HostTransport::WslDistro { .. } => "WSL2",
                HostTransport::RemoteSsh { .. } => "Remote SSH",
            };
            let runtime_tag = match host.runtime {
                RuntimeKind::PodmanRootless => " · Rootless Podman",
                RuntimeKind::PodmanRootful => " · Podman",
                RuntimeKind::Docker => "",
            };
            let runtime_ver = host.runtime_version.as_deref().unwrap_or("Ready");
            let sub = format!("{transport_label}{runtime_tag} · {runtime_ver}");
            let icon = if host.is_remote_ssh() {
                IconName::Server
            } else {
                IconName::Monitor
            };
            (host.label.clone(), sub, tone, icon)
        }
        None => (
            "No Host".to_string(),
            "Click to connect".to_string(),
            StatusTone::Muted,
            IconName::Server,
        ),
    };

    div()
        .id("sidebar")
        .test_support()
        .w(width)
        .h_full()
        .px(if collapsed { px(10.0) } else { px(12.0) })
        .pt(px(12.0))
        .pb(px(10.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .flex_shrink_0()
        .child(
            div()
                .id("host-switcher-btn")
                .test_support()
                .h(px(48.0))
                .w_full()
                .px(if collapsed { px(0.0) } else { px(8.0) })
                .rounded(tokens.radius_card)
                .bg(tokens.bg_control)
                .border_1()
                .border_color(tokens.line_hairline)
                .flex()
                .items_center()
                .when(collapsed, |this| this.justify_center())
                .when(!collapsed, |this| this.gap(px(8.0)))
                .cursor_pointer()
                .hover(|s| s.bg(tokens.bg_hover))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.update(cx, |s, _| {
                        s.active_overlay = if s.active_overlay == ActiveOverlay::HostSwitcher {
                            ActiveOverlay::None
                        } else {
                            ActiveOverlay::HostSwitcher
                        };
                    });
                    cx.notify();
                }))
                .child(
                    div()
                        .size(px(30.0))
                        .rounded(tokens.radius_control)
                        .bg(tokens.bg_selected)
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(lucide_icon(host_icon, px(16.0), tokens.text_primary)),
                )
                .when(!collapsed, |this| {
                    this.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(StatusDot::new(host_tone))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .text_color(tokens.text_primary)
                                            .truncate()
                                            .child(host_name),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(tokens.text_muted)
                                    .truncate()
                                    .child(host_subtitle),
                            ),
                    )
                    .child(lucide_icon(
                        IconName::ChevronsUpDown,
                        px(15.0),
                        tokens.text_muted,
                    ))
                }),
        )
        .child(div().flex().flex_col().gap(px(2.0)).children(
            AppRoute::PRIMARY_ROUTES.into_iter().map(|route| {
                let count = match route {
                    AppRoute::Containers => Some(state.container_count),
                    AppRoute::PodsQuadlets => Some(state.pod_count),
                    AppRoute::Monitoring => Some(state.anomaly_count),
                    _ => None,
                };
                NavItem::new(
                    format!("nav-{}", route.id_slug()),
                    route.nav_label(),
                    route_icon(route),
                )
                .count(count)
                .active(state.active_route == route)
                .collapsed(collapsed)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.state.update(cx, |s, _| s.navigate(route));
                    cx.notify();
                }))
            }),
        ))
        .child(div().flex_1())
}

fn route_icon(route: AppRoute) -> IconName {
    match route {
        AppRoute::Home => IconName::LayoutDashboard,
        AppRoute::Containers => IconName::Box,
        AppRoute::PodsQuadlets => IconName::Boxes,
        AppRoute::Deploy => IconName::Rocket,
        AppRoute::Images => IconName::Layers,
        AppRoute::Volumes => IconName::Database,
        AppRoute::Networks => IconName::Network,
        AppRoute::Monitoring => IconName::Activity,
        AppRoute::Topology => IconName::Share2,
        AppRoute::Settings(_) => IconName::Settings,
    }
}
