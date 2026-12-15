#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, Entity, TestAppContext, Window, px, size};
use podpane_core::model::{
    ContainerId, ContainerState, ContainerSummary, HostId, HostProfile, HostTransport, ImageId,
    ImageSummary, NetworkDriver, NetworkId, NetworkSummary, PodId, PodSummary, QuadletKind,
    QuadletUnit, RuntimeKind, SystemdScope, VolumeSummary,
};
use podpane_core::safety::WriteLockMode;
use podpane_core::theme::PodpaneTheme;
use podpane_engine::{SessionKey, SessionKind};
use podpane_ui::state::{
    ActiveOverlay, AppRoute, ContainerSortField, ContainerViewMode, DeploySubTab, PodsSubTab,
    SettingsTab,
};
use podpane_ui::theme::PodpaneThemeExt;
use podpane_ui::{AppRoot, apply_theme, bind_default_keys};

fn open_test_root(cx: &mut TestAppContext) -> (gpui_kit::WindowHandle<Root>, Entity<AppRoot>) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(PodpaneTheme::dark_obsidian(), None, cx);
        bind_default_keys(cx);
    });

    let mut root_entity = None;
    let window = cx.open_window(size(px(1440.0), px(900.0)), |window: &mut Window, cx| {
        let view = cx.new(|cx| AppRoot::new(window, cx));
        root_entity = Some(view.clone());
        Root::new(view, window, cx)
    });

    (window, root_entity.expect("AppRoot constructed"))
}

#[gpui_kit::test]
fn toggles_sidebar_and_navigates_routes(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let initial_width = window.find("sidebar").bounds().size.width;
        assert_eq!(initial_width, px(232.0));

        window.click("collapse-sidebar-btn", cx);
        assert_eq!(window.find("sidebar").bounds().size.width, px(56.0));

        window.click("collapse-sidebar-btn", cx);
        assert_eq!(window.find("sidebar").bounds().size.width, px(232.0));

        for route in AppRoute::PRIMARY_ROUTES {
            window.click(format!("nav-{}", route.id_slug()), cx);
            assert_eq!(root.read(cx).state().read(cx).active_route, route);
        }

        window.click("titlebar-settings-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_route,
            AppRoute::Settings(SettingsTab::Appearance)
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn command_palette_filters_navigates_and_closes_on_escape(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);

        window.click("cmd-palette-trigger", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::CommandPalette
        );

        window.press("escape", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );

        window.click("cmd-palette-trigger", cx);
        window.click("pal-images", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_route,
            AppRoute::Images
        );
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn cycles_themes_while_keeping_semantic_colors_locked(cx: &mut TestAppContext) {
    let (handle, _) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        let dark_green = cx.podpane_theme().palette.status_green.clone();
        assert_eq!(cx.podpane_theme().theme.name, "Dark Obsidian");

        window.click("titlebar-theme-btn", cx);
        assert_eq!(cx.podpane_theme().theme.name, "Smoked Gray Matte");
        assert_eq!(cx.podpane_theme().palette.status_green, dark_green);

        window.click("titlebar-theme-btn", cx);
        assert_eq!(cx.podpane_theme().theme.name, "Clean Light");

        window.click("titlebar-theme-btn", cx);
        assert_eq!(cx.podpane_theme().theme.name, "Teal Indigo Matte");
        assert_eq!(cx.podpane_theme().palette.status_green, dark_green);
    })
    .unwrap();
}

#[gpui_kit::test]
fn safe_mode_unlocks_on_remote_ssh_host(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.add_ssh_host(
                    "prod-sgp-01".to_string(),
                    "198.51.100.10".to_string(),
                    22,
                    "deploy".to_string(),
                );
            });
        });

        window.render_frame(cx);
        assert_eq!(
            root.read(cx).state().read(cx).write_lock,
            WriteLockMode::ReadOnly
        );

        window.click("header-write-lock-pill", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::SafeModeUnlock
        );

        window.click("safe-mode-confirm-unlock-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).write_lock,
            WriteLockMode::UnlockedSession
        );
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn pty_sessions_persist_across_route_navigation(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        let host_id = HostId::new("local");
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.open_session(
                    SessionKey::new(host_id.clone(), SessionKind::ContainerShell, "web"),
                    "web (sh)",
                );
                s.open_session(
                    SessionKey::new(host_id.clone(), SessionKind::ContainerLogs, "web"),
                    "Logs · web",
                );
                s.open_session(
                    SessionKey::new(host_id, SessionKind::HostShell, "host"),
                    "Host Shell",
                );
            });
        });

        window.render_frame(cx);
        assert_eq!(root.read(cx).state().read(cx).sessions.len(), 3);

        for route in [
            AppRoute::Containers,
            AppRoute::Images,
            AppRoute::Monitoring,
            AppRoute::Home,
        ] {
            window.click(format!("nav-{}", route.id_slug()), cx);
            assert_eq!(root.read(cx).state().read(cx).sessions.len(), 3);
        }
        window.click("titlebar-settings-btn", cx);
        assert_eq!(root.read(cx).state().read(cx).sessions.len(), 3);

        window.click("drawer-close-all", cx);
        assert_eq!(root.read(cx).state().read(cx).sessions.len(), 0);
    })
    .unwrap();
}

#[gpui_kit::test]
fn inspector_drawer_resizes_maximizes_and_snaps_to_collapse(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        assert!(!root.read(cx).state().read(cx).drawer_expanded);
        assert_eq!(
            window.find("inspector-drawer").bounds().size.height,
            px(36.0)
        );

        // Pull upward to a tall IDE-like height (e.g. 640px inside a 900px viewport).
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.set_drawer_height_clamped(640.0, 900.0);
            });
        });
        window.render_frame(cx);
        assert!(root.read(cx).state().read(cx).drawer_expanded);
        assert_eq!(
            window.find("inspector-drawer").bounds().size.height,
            px(640.0)
        );

        // Dragging past max clamps safely below viewport top bar.
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.set_drawer_height_clamped(1500.0, 900.0);
            });
        });
        window.render_frame(cx);
        assert_eq!(
            window.find("inspector-drawer").bounds().size.height,
            px(780.0)
        );

        // Maximize button toggles maximized height and restores cleanly.
        window.click("drawer-maximize-btn", cx);
        assert!(root.read(cx).state().read(cx).drawer_maximized);
        window.click("drawer-maximize-btn", cx);
        assert!(!root.read(cx).state().read(cx).drawer_maximized);

        // Dragging below 80px snaps back to collapsed 36px bar.
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.set_drawer_height_clamped(60.0, 900.0);
            });
        });
        window.render_frame(cx);
        assert!(!root.read(cx).state().read(cx).drawer_expanded);
        assert_eq!(
            window.find("inspector-drawer").bounds().size.height,
            px(36.0)
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn containers_view_handles_500_items_with_stable_selection_across_sorts(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.containers = (0..520)
                    .map(|idx| {
                        let mut c = ContainerSummary::new(
                            ContainerId::new(format!("ctr-{idx:04}")),
                            format!("svc-{:03}", 520 - idx),
                            "nginx:alpine",
                            if idx % 2 == 0 {
                                ContainerState::Running
                            } else {
                                ContainerState::Exited {
                                    exit_code: 0,
                                    oom_killed: false,
                                }
                            },
                        );
                        c.cpu_percent = f64::from(idx);
                        c
                    })
                    .collect();
                s.navigate(AppRoute::Containers);
            });
        });

        window.render_frame(cx);
        window.click("ctr-check-ctr-0519", cx);
        assert!(
            root.read(cx)
                .state()
                .read(cx)
                .selected_containers
                .contains("ctr-0519")
        );

        // Change sort order -> selection keyed by ContainerId remains intact.
        window.click("ctr-sort-btn", cx);
        window.click("ctr-sort-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).container_sort,
            ContainerSortField::NameAsc
        );
        assert!(
            root.read(cx)
                .state()
                .read(cx)
                .selected_containers
                .contains("ctr-0519")
        );

        // Switch List <-> Grid cleanly.
        window.click("ctr-view-grid", cx);
        assert_eq!(
            root.read(cx).state().read(cx).container_view_mode,
            ContainerViewMode::Grid
        );
        window.click("ctr-view-list", cx);
        assert_eq!(
            root.read(cx).state().read(cx).container_view_mode,
            ContainerViewMode::List
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn images_volumes_networks_routes_render_and_open_modals(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.images.push(ImageSummary::new(
                    ImageId("sha256:demo01".to_string()),
                    "nginx",
                    "alpine",
                    24_000_000,
                ));
                s.volumes.push(VolumeSummary::new(
                    "app_vol",
                    "local",
                    "/var/lib/volumes/app_vol",
                ));
                s.networks.push(NetworkSummary::new(
                    NetworkId("net-1".to_string()),
                    "app_net",
                    NetworkDriver::Bridge,
                ));
            });
        });

        window.render_frame(cx);

        window.click("nav-images", cx);
        window.click("images-pull-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::PullImage
        );
        window.press("escape", cx);

        window.click("nav-volumes", cx);
        window.click("volumes-create-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::CreateVolume
        );
        window.press("escape", cx);

        window.click("nav-networks", cx);
        window.click("networks-create-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::CreateNetwork
        );
        window.press("escape", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn pods_view_shows_honest_empty_state_on_docker_and_full_tabs_on_podman(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        let docker_host = HostProfile::new(
            HostId::new("docker-local"),
            "Docker Local",
            RuntimeKind::Docker,
            HostTransport::WindowsNamedPipe {
                pipe_name: r"\\.\pipe\docker_engine".to_string(),
            },
        );
        let podman_host = HostProfile::new(
            HostId::new("podman-rootless"),
            "Fedora Podman",
            RuntimeKind::PodmanRootless,
            HostTransport::WslDistro {
                distro_name: "Fedora-41".to_string(),
                socket_path: "/run/user/1000/podman/podman.sock".to_string(),
            },
        );

        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.hosts = vec![docker_host.clone(), podman_host.clone()];
                s.active_host_id = Some(docker_host.id.clone());
                s.pods.push(PodSummary::new(
                    PodId("pod-1".to_string()),
                    "web-pod",
                    "Running",
                ));
                s.quadlets.push(QuadletUnit::new(
                    "api.container",
                    QuadletKind::Container,
                    "api.service",
                    SystemdScope::UserRootless,
                ));
            });
        });

        window.render_frame(cx);
        window.click("nav-pods-quadlets", cx);
        let _ = window.find("pods-docker-empty");

        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.select_host(podman_host.id.clone());
            });
        });
        window.render_frame(cx);
        assert_eq!(
            root.read(cx).state().read(cx).pods_sub_tab,
            PodsSubTab::Pods
        );

        window.click("pods-tab-quadlets", cx);
        assert_eq!(
            root.read(cx).state().read(cx).pods_sub_tab,
            PodsSubTab::Quadlets
        );

        window.click("quadlet-scope-system", cx);
        assert_eq!(
            root.read(cx).state().read(cx).quadlet_scope,
            SystemdScope::SystemRootful
        );

        window.click("quadlet-new-unit", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_route,
            AppRoute::Deploy
        );
        assert_eq!(
            root.read(cx).state().read(cx).deploy_sub_tab,
            DeploySubTab::NewQuadlet
        );

        window.click("deploy-tab-kube", cx);
        assert_eq!(
            root.read(cx).state().read(cx).deploy_sub_tab,
            DeploySubTab::PodKube
        );
    })
    .unwrap();
}
