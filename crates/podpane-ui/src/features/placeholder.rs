use gpui_kit::assets::IconName;
use gpui_kit::{AnyElement, Context, IntoElement};

use crate::components::{EmptyState, PaneButton};
use crate::state::{ActiveOverlay, AppRoute, AppState};

pub fn render_route_placeholder(
    route: AppRoute,
    _state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let (icon, title, description) = match route {
        AppRoute::Containers => (
            IconName::Box,
            "No containers loaded",
            "Connect an active Docker, Podman, WSL2, or remote SSH engine to manage containers.",
        ),
        AppRoute::PodsQuadlets => (
            IconName::Boxes,
            "Pods & Quadlets",
            "Manage Podman pods, kube play manifests, and systemd user/system Quadlet units.",
        ),
        AppRoute::Deploy => (
            IconName::Rocket,
            "Deploy Workspace",
            "Create Compose stacks, import docker/podman CLI commands, or deploy from Git.",
        ),
        AppRoute::Images => (
            IconName::Layers,
            "No images loaded",
            "Pull, inspect, and manage OCI images across connected runtimes.",
        ),
        AppRoute::Volumes => (
            IconName::Database,
            "No volumes loaded",
            "Browse volume contents read-only and create .tar.gz backups.",
        ),
        AppRoute::Networks => (
            IconName::Network,
            "No networks loaded",
            "Inspect bridge, overlay, and IPAM subnets across connected engines.",
        ),
        AppRoute::Monitoring => (
            IconName::Activity,
            "Monitoring & Storage",
            "Inspect live workload CPU/RAM trends, storage breakdown, and safe dry-run prune.",
        ),
        AppRoute::Topology => (
            IconName::Share2,
            "Topology Canvas",
            "Interactive dependency graph for Compose stacks, Podman pods, and Quadlet units.",
        ),
        AppRoute::Settings(_) => (
            IconName::Settings,
            "Settings",
            "Configure appearance presets, Theme JSON import/export, Safe Mode, and SSH transport.",
        ),
        AppRoute::Home => (IconName::LayoutDashboard, "Home", ""),
    };

    EmptyState::new(icon, title, description)
        .action(
            PaneButton::new("placeholder-connect-btn", "Connect Host")
                .secondary()
                .icon(IconName::Server)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.state.update(cx, |s, _| {
                        s.active_overlay = ActiveOverlay::ConnectHost;
                    });
                    cx.notify();
                })),
        )
        .into_any_element()
}
