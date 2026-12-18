#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, Entity, TestAppContext, Window, px, size};
use podpane_core::diagnostics::CrashReport;
use podpane_core::model::{
    ContainerId, ContainerState, ContainerSummary, DiskUsageCategory, EngineEvent, EventSeverity,
    HostId, HostProfile, HostTransport, ImageId, ImageSummary, NetworkDriver, NetworkId,
    NetworkSummary, PodId, PodSummary, PortBinding, ProcessEntry, QuadletKind, QuadletUnit,
    RuntimeKind, SshAuthMethod, SystemdScope, VolumeSummary,
};
use podpane_core::safety::WriteLockMode;
use podpane_core::theme::{BackdropStyle, PodpaneTheme};
use podpane_engine::{SessionKey, SessionKind, TopologyMode};
use podpane_platform::AppPaths;
use podpane_ui::state::{
    ActiveOverlay, ActivityTab, AppRoute, ContainerSortField, ContainerViewMode, DeploySubTab,
    ImageFilter, ImageSortField, MetricsWindow, MonitoringSubTab, NotificationSeverity,
    PendingContainerOp, PodsSubTab, SettingsTab, StackFileItem, StackFolderItem, StackSourceKind,
    format_utc_hms, strip_ansi_codes,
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

#[gpui_kit::test]
fn deploy_hub_7_tabs_clone_git_and_from_cli(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.write_lock = WriteLockMode::UnlockedSession;
                s.stack_folders.push(StackFolderItem {
                    name: "web-stack".to_string(),
                    directory: "/srv/stacks/web-stack".to_string(),
                    branch: Some("main".to_string()),
                    source_kind: StackSourceKind::LocalFolder,
                    running: true,
                    files: vec![
                        StackFileItem {
                            path: "docker-compose.yml".to_string(),
                            size_bytes: 32,
                            content: "services:\n  api:\n    image: nginx\n".to_string(),
                            is_binary: false,
                            modified: false,
                        },
                        StackFileItem {
                            path: "README.md".to_string(),
                            size_bytes: 16,
                            content: "# web-stack\n".to_string(),
                            is_binary: false,
                            modified: false,
                        },
                    ],
                });
                s.selected_stack_folder = Some("web-stack".to_string());
                s.selected_stack_file = Some("README.md".to_string());
            });
        });

        window.render_frame(cx);
        window.click("nav-deploy", cx);
        assert_eq!(
            root.read(cx).state().read(cx).deploy_sub_tab,
            DeploySubTab::Compose
        );

        window.click("stack-readme-toggle", cx);
        assert!(root.read(cx).state().read(cx).stack_readme_raw_mode);

        window.click("deploy-entry-clone-git", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::CloneGitRepo
        );
        window.click("clone-git-submit", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );
        assert_eq!(root.read(cx).state().read(cx).stack_folders.len(), 2);

        window.click("deploy-tab-container", cx);
        assert_eq!(
            root.read(cx).state().read(cx).deploy_sub_tab,
            DeploySubTab::ContainerBuilder
        );
        window.click("deploy-tab-zip", cx);
        assert_eq!(
            root.read(cx).state().read(cx).deploy_sub_tab,
            DeploySubTab::BuildZip
        );
        window.click("zip-runtime-caddy", cx);
        assert!(
            root.read(cx)
                .state()
                .read(cx)
                .zip_dockerfile_preview
                .contains("caddy:2-alpine")
        );

        window.click("deploy-tab-cli", cx);
        assert_eq!(
            root.read(cx).state().read(cx).deploy_sub_tab,
            DeploySubTab::FromCli
        );
        window.click("cli-preset-redis", cx);
        assert!(
            root.read(cx)
                .state()
                .read(cx)
                .cli_import_compose_preview
                .contains("redis:7-alpine")
        );

        window.click("deploy-tab-secrets", cx);
        assert_eq!(
            root.read(cx).state().read(cx).deploy_sub_tab,
            DeploySubTab::Secrets
        );
        window.click("secret-create-sample", cx);
        assert_eq!(root.read(cx).state().read(cx).host_secrets.len(), 1);
    })
    .unwrap();
}

#[gpui_kit::test]
fn monitoring_tabs_and_dry_run_prune_modal(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.write_lock = WriteLockMode::UnlockedSession;
                let mut dangling = ImageSummary::new(
                    ImageId("img-1".to_string()),
                    "<none>",
                    "<none>",
                    120_000_000,
                );
                dangling.dangling = true;
                s.images.push(dangling);
                s.storage_breakdown.categories.push(DiskUsageCategory {
                    label: "Images".to_string(),
                    total_count: 1,
                    active_count: 0,
                    size_bytes: 120_000_000,
                    reclaimable_bytes: 120_000_000,
                });
                s.top_processes.push(ProcessEntry {
                    container_name: "api".to_string(),
                    pid: "42".to_string(),
                    user: "1000".to_string(),
                    cpu: "2.0%".to_string(),
                    memory: "64 MB".to_string(),
                    command: "podpane-api".to_string(),
                });
                s.engine_events.push(EngineEvent {
                    timestamp_unix: 100,
                    resource_type: "container".to_string(),
                    action: "start".to_string(),
                    actor_name: "api".to_string(),
                    actor_id: "c1".to_string(),
                    severity: EventSeverity::Info,
                });
            });
        });

        window.render_frame(cx);
        window.click("nav-monitoring", cx);
        assert_eq!(
            root.read(cx).state().read(cx).monitoring_sub_tab,
            MonitoringSubTab::Workloads
        );

        window.click("mon-tab-processes", cx);
        assert_eq!(
            root.read(cx).state().read(cx).monitoring_sub_tab,
            MonitoringSubTab::Processes
        );

        window.click("mon-tab-events", cx);
        assert_eq!(
            root.read(cx).state().read(cx).monitoring_sub_tab,
            MonitoringSubTab::Events
        );
        window.click("evt-filter-network", cx);
        assert_eq!(root.read(cx).state().read(cx).event_type_filter, "network");

        window.click("mon-tab-storage", cx);
        assert_eq!(
            root.read(cx).state().read(cx).monitoring_sub_tab,
            MonitoringSubTab::StoragePrune
        );
        window.click("mon-open-prune-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::DryRunPrune
        );
        window.click("prune-confirm-execute", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );
        assert!(root.read(cx).state().read(cx).images.is_empty());
    })
    .unwrap();
}

#[gpui_kit::test]
fn topology_modes_zoom_and_node_highlight(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                let mut podman = HostProfile::new(
                    HostId::new("topo-podman"),
                    "Fedora-41",
                    RuntimeKind::PodmanRootless,
                    HostTransport::LocalUnixSocket {
                        path: std::path::PathBuf::from("/run/user/1000/podman/podman.sock"),
                    },
                );
                podman.status = podpane_core::model::HostStatus::Connected { rtt_ms: Some(1) };
                let mut docker = HostProfile::new(
                    HostId::new("topo-docker"),
                    "DockerHost",
                    RuntimeKind::Docker,
                    HostTransport::LocalUnixSocket {
                        path: std::path::PathBuf::from("/var/run/docker.sock"),
                    },
                );
                docker.status = podpane_core::model::HostStatus::Connected { rtt_ms: Some(1) };
                s.hosts = vec![podman, docker];
                s.select_host(HostId::new("topo-podman"));

                let mut api = ContainerSummary::new(
                    ContainerId::new("c1"),
                    "api-gateway",
                    "ghcr.io/podpane/api:1.4.2",
                    ContainerState::Running,
                );
                api.ports.push(PortBinding::new(8080, 8080, "tcp"));
                s.containers.push(api);
                s.pods.push(PodSummary::new(
                    PodId("p1".to_string()),
                    "web-pod",
                    "Running",
                ));
                s.quadlets.push(QuadletUnit::new(
                    "api.container",
                    QuadletKind::Container,
                    "api.service",
                    SystemdScope::UserRootless,
                ));
                s.rebuild_topology_cache();
            });
        });

        window.render_frame(cx);
        window.click("nav-topology", cx);
        assert_eq!(
            root.read(cx).state().read(cx).topology_mode,
            TopologyMode::Overview
        );

        window.click(("topo-node", 0_usize), cx);
        assert!(
            root.read(cx)
                .state()
                .read(cx)
                .selected_topology_node
                .is_some()
        );
        assert!(window.find("topo-detail-panel").bounds().size.width > px(0.0));

        window.click("topo-detail-close", cx);
        assert!(
            root.read(cx)
                .state()
                .read(cx)
                .selected_topology_node
                .is_none()
        );

        window.click("topo-zoom-in", cx);
        assert!((root.read(cx).state().read(cx).topology_zoom - 1.25).abs() < 0.01);

        window.click("topo-mode-pod", cx);
        assert_eq!(
            root.read(cx).state().read(cx).topology_mode,
            TopologyMode::Pod
        );

        window.click("topo-mode-quadlet", cx);
        assert_eq!(
            root.read(cx).state().read(cx).topology_mode,
            TopologyMode::Quadlet
        );

        window.click("topo-zoom-reset", cx);
        assert!((root.read(cx).state().read(cx).topology_zoom - 1.0).abs() < 0.01);

        // Switching to a Docker host resets Podman-only mode back to Overview.
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.select_host(HostId::new("topo-docker"));
            });
        });
        window.render_frame(cx);
        assert_eq!(
            root.read(cx).state().read(cx).topology_mode,
            TopologyMode::Overview
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn settings_all_6_subpages_and_theme_json_import_validation(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("titlebar-settings-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_route,
            AppRoute::Settings(SettingsTab::Appearance)
        );

        for (btn, expected_tab) in [
            ("settings-nav-safety", SettingsTab::SafetySsh),
            ("settings-nav-engines", SettingsTab::EnginesRegistries),
            ("settings-nav-terminal", SettingsTab::TerminalLogs),
            ("settings-nav-system", SettingsTab::System),
            ("settings-nav-about", SettingsTab::AboutUpdates),
            ("settings-nav-appearance", SettingsTab::Appearance),
        ] {
            window.click(btn, cx);
            assert_eq!(
                root.read(cx).state().read(cx).active_route,
                AppRoute::Settings(expected_tab)
            );
        }

        window.click("settings-import-theme-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::ImportThemeJson
        );

        window.click("import-theme-sample-invalid", cx);
        assert!(
            root.read(cx)
                .state()
                .read(cx)
                .theme_import_validation
                .is_err()
        );
        window.click("import-theme-apply-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::ImportThemeJson
        );

        window.click("import-theme-sample-valid", cx);
        assert!(
            root.read(cx)
                .state()
                .read(cx)
                .theme_import_validation
                .is_ok()
        );
        window.click("import-theme-apply-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );
        assert_eq!(cx.podpane_theme().theme.accent.as_str(), "#EC4899");
        assert_eq!(
            cx.podpane_theme().theme.backdrop.style,
            BackdropStyle::Islands
        );
        assert!(root.read(cx).state().read(cx).status_notice.is_some());
        window.click("dismiss-status-notice", cx);
        assert!(root.read(cx).state().read(cx).status_notice.is_none());

        window.click("settings-nav-about", cx);
        window.click("settings-licenses-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::ThirdPartyLicenses
        );
        window.click("licenses-done-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn crash_report_modal_renders_sanitized_summary_and_dismisses(cx: &mut TestAppContext) {
    let temp_root =
        std::env::temp_dir().join(format!("podpane-ui-crash-test-{}", std::process::id()));
    let paths = AppPaths {
        config_dir: temp_root.join("config"),
        data_dir: temp_root.join("data"),
        logs_dir: temp_root.join("logs"),
        cache_dir: temp_root.join("cache"),
        themes_dir: temp_root.join("config").join("themes"),
    };
    let report = CrashReport::new(
        "0.1.0",
        1_765_899_999,
        "/Users/alice/podpane/main.rs:12",
        "connection to 192.168.42.99 failed DATABASE_PASSWORD=supersecret",
        "frame 0",
    );
    paths.write_crash_report(&report).unwrap();

    let (handle, root) = open_test_root(cx);
    cx.update_window(handle.into(), |_, window, cx| {
        root.update(cx, |app_root, cx| {
            app_root
                .state()
                .update(cx, |s, _| s.load_persisted_settings(&paths));
        });

        window.render_frame(cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::CrashReport
        );
        let pending = root
            .read(cx)
            .state()
            .read(cx)
            .pending_crash
            .clone()
            .unwrap();
        assert!(pending.report.panic_summary.contains("[REDACTED_IP]"));
        assert!(pending.report.panic_summary.contains("[REDACTED]"));
        assert!(!pending.report.panic_summary.contains("192.168.42.99"));
        assert!(!pending.report.panic_summary.contains("supersecret"));

        window.click("crash-dismiss-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );
        assert!(root.read(cx).state().read(cx).pending_crash.is_none());
        assert!(paths.read_unread_crash().is_none());
    })
    .unwrap();

    let _ = std::fs::remove_dir_all(&temp_root);
}

#[gpui_kit::test]
fn connect_host_ssh_auth_tabs_and_remember_toggle(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.active_overlay = ActiveOverlay::ConnectHost;
                s.set_ssh_auth_method(SshAuthMethod::Auto);
                s.ssh_remember_secret = false;
            });
        });

        window.render_frame(cx);
        assert_eq!(
            root.read(cx).state().read(cx).ssh_auth_method,
            SshAuthMethod::Auto
        );

        window.click("ssh-auth-key", cx);
        assert_eq!(
            root.read(cx).state().read(cx).ssh_auth_method,
            SshAuthMethod::KeyFile
        );
        assert!(!root.read(cx).state().read(cx).ssh_remember_secret);

        window.click("ssh-remember-toggle", cx);
        assert!(root.read(cx).state().read(cx).ssh_remember_secret);

        window.click("ssh-auth-password", cx);
        assert_eq!(
            root.read(cx).state().read(cx).ssh_auth_method,
            SshAuthMethod::Password
        );

        window.click("ssh-auth-auto", cx);
        assert_eq!(
            root.read(cx).state().read(cx).ssh_auth_method,
            SshAuthMethod::Auto
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn titlebar_controls_and_podman_enable_button_respond(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);

        // Collapse sidebar button
        assert!(!root.read(cx).state().read(cx).sidebar_collapsed);
        window.click("collapse-sidebar-btn", cx);
        assert!(root.read(cx).state().read(cx).sidebar_collapsed);

        // Command palette trigger
        window.click("cmd-palette-trigger", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::CommandPalette
        );

        // Activity popover button
        window.click("titlebar-activity-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::Activity
        );

        // Theme button
        let theme_before = cx.podpane_theme().theme.name.clone();
        window.click("titlebar-theme-btn", cx);
        assert_ne!(cx.podpane_theme().theme.name, theme_before);

        // Settings button
        window.click("titlebar-settings-btn", cx);
        assert!(matches!(
            root.read(cx).state().read(cx).active_route,
            AppRoute::Settings(_)
        ));

        // Navigate back to Home and verify 1-click Enable Podman Socket button renders on SocketInactive WSL host
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.navigate(AppRoute::Home);
                let mut wsl = HostProfile::new(
                    HostId::new("wsl:FedoraLinux-44"),
                    "FedoraLinux-44",
                    RuntimeKind::PodmanRootless,
                    HostTransport::WslDistro {
                        distro_name: "FedoraLinux-44".to_string(),
                        socket_path: "/var/run/docker.sock".to_string(),
                    },
                );
                wsl.status = podpane_core::model::HostStatus::SocketInactive;
                s.hosts = vec![wsl];
                s.active_host_id = Some(HostId::new("wsl:FedoraLinux-44"));
                s.engine = None;
                s.host_loading = false;
            });
        });

        window.render_frame(cx);
        window.click("doctor-enable-podman-btn", cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn host_switcher_three_dot_menu_renames_and_deletes_host(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        let host_id = root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.add_ssh_host(
                    "homeserver".to_string(),
                    "192.168.1.44".to_string(),
                    22,
                    "pixy".to_string(),
                );
                s.hosts
                    .iter()
                    .find(|h| h.label == "homeserver")
                    .expect("homeserver host added")
                    .id
                    .clone()
            })
        });

        window.render_frame(cx);
        window.click("host-switcher-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::HostSwitcher
        );

        let menu_id = format!("host-menu-{}", host_id.as_str());
        let edit_btn_id = format!("host-edit-btn-{}", host_id.as_str());
        let save_btn_id = "connect-host-save".to_string();
        let delete_btn_id = format!("host-delete-btn-{}", host_id.as_str());

        window.click(menu_id.clone(), cx);
        assert_eq!(
            root.read(cx).state().read(cx).host_menu_open.as_ref(),
            Some(&host_id)
        );

        window.click(edit_btn_id, cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::EditHost
        );
        assert_eq!(
            root.read(cx).state().read(cx).editing_host_id.as_ref(),
            Some(&host_id)
        );
        window.render_frame(cx);

        root.update(cx, |app_root, cx| {
            app_root.host_rename_input.update(cx, |i, cx| {
                i.set_value("nas-lab", window, cx);
            });
        });
        window.render_frame(cx);
        window.click(save_btn_id, cx);

        let renamed_label = root
            .read(cx)
            .state()
            .read(cx)
            .hosts
            .iter()
            .find(|h| h.id == host_id)
            .expect("host still present after rename")
            .label
            .clone();
        assert_eq!(renamed_label, "nas-lab");
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );

        window.render_frame(cx);
        window.click("host-switcher-btn", cx);
        window.click(menu_id, cx);
        window.click(delete_btn_id, cx);
        assert!(
            !root
                .read(cx)
                .state()
                .read(cx)
                .hosts
                .iter()
                .any(|h| h.id == host_id)
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn deploy_compose_entry_hub_modals_and_workspace_guardrails(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.render_frame(cx);
        window.click("nav-deploy", cx);

        // 04a Entry Hub cards render when no workspace is selected
        window.click("deploy-entry-new-stack", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::NewComposeStack
        );
        window.click(("new-stack-tpl", 1usize), cx);
        window.click("new-stack-cancel-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );

        window.click("deploy-entry-open-host-folder", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::BrowseHostFolder
        );
        window.click("host-browser-cancel-btn", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::None
        );

        // Open a Compose stack workspace with both allowed text files and a blocked binary file
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.stack_folders.push(StackFolderItem {
                    name: "demo-stack".to_string(),
                    directory: "/home/pixy/stacks/demo-stack".to_string(),
                    branch: Some("main".to_string()),
                    source_kind: StackSourceKind::GitRepo,
                    running: true,
                    files: vec![
                        StackFileItem {
                            path: "compose.yml".to_string(),
                            size_bytes: 54,
                            content: "services:\n  api:\n    image: nginx:1.27-alpine\n"
                                .to_string(),
                            is_binary: false,
                            modified: false,
                        },
                        StackFileItem {
                            path: ".env".to_string(),
                            size_bytes: 14,
                            content: "APP_PORT=8080\n".to_string(),
                            is_binary: false,
                            modified: false,
                        },
                        StackFileItem {
                            path: "README.md".to_string(),
                            size_bytes: 28,
                            content: "# Demo Stack\n\nReady to deploy.\n".to_string(),
                            is_binary: false,
                            modified: false,
                        },
                        StackFileItem {
                            path: "cache.sqlite".to_string(),
                            size_bytes: 4096,
                            content: String::new(),
                            is_binary: true,
                            modified: false,
                        },
                    ],
                });
            });
        });

        window.render_frame(cx);
        window.click("stack-open-editor-0", cx);
        assert_eq!(
            root.read(cx)
                .state()
                .read(cx)
                .selected_stack_folder
                .as_deref(),
            Some("demo-stack")
        );
        assert_eq!(
            root.read(cx)
                .state()
                .read(cx)
                .selected_stack_file
                .as_deref(),
            Some("compose.yml")
        );

        // Clicking blocked binary file triggers guardrail warning rather than opening editor
        window.click(("stack-file", 3usize), cx);
        assert!(
            root.read(cx)
                .state()
                .read(cx)
                .status_notice
                .as_deref()
                .is_some_and(|n| n.contains("guardrail"))
        );

        // Back button returns cleanly to 04a Entry Hub
        window.click("compose-back-hub-btn", cx);
        assert_eq!(root.read(cx).state().read(cx).selected_stack_folder, None);
    })
    .unwrap();
}

#[test]
fn utf8_sort_labels_ansi_stripper_and_utc_formatter_work_cleanly() {
    assert_eq!(ContainerSortField::CpuDesc.label(), "CPU ↓");
    assert_eq!(ContainerSortField::NameAsc.label(), "Name A–Z");
    assert_eq!(ImageSortField::SizeDesc.label(), "Size ↓");

    let dirty = "\x1b[4m>>>> Executing compose\x1b[0m\r\n\x1b[31mERROR\x1b[0m";
    assert_eq!(strip_ansi_codes(dirty), ">>>> Executing compose\nERROR");
    assert_eq!(format_utc_hms(1_700_000_000), "22:13:20 UTC");
}

#[gpui_kit::test]
fn notifications_monitoring_tree_host_shell_and_confirm_dependents_work(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                let mut c1 = ContainerSummary::new(
                    ContainerId::new("c1"),
                    "n8n",
                    "n8nio/n8n:latest",
                    ContainerState::Running,
                );
                c1.stack = Some("n8n".to_string());
                c1.cpu_percent = 12.4;
                c1.memory_bytes = 256 * 1024 * 1024;
                c1.net_rx_bytes = 4096;
                c1.net_tx_bytes = 2048;
                c1.pids = 18;
                s.containers.push(c1);

                s.push_notification(
                    NotificationSeverity::Error,
                    "Compose failed",
                    "exit status 1",
                );
                s.push_notification(NotificationSeverity::Info, "Host ready", "Connected");
            });
        });

        window.render_frame(cx);
        assert_eq!(
            root.read(cx).state().read(cx).unread_notification_count(),
            2
        );
        assert_eq!(root.read(cx).state().read(cx).unread_error_count(), 1);

        // Open Notification history from toast bar -> marks unread as read
        window.click("notice-view-history", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::Activity
        );
        assert_eq!(
            root.read(cx).state().read(cx).unread_notification_count(),
            0
        );
        window.click("activity-tab-tasks", cx);
        assert_eq!(
            root.read(cx).state().read(cx).activity_tab,
            ActivityTab::Tasks
        );
        window.click("activity-tab-notifs", cx);
        window.click("activity-clear-notifs", cx);
        assert!(root.read(cx).state().read(cx).notifications.is_empty());
        window.press("escape", cx);

        // Monitoring Tree / Flat / Anomalies / 1m window
        window.click("nav-monitoring", cx);
        window.click("mon-win-1m", cx);
        assert_eq!(
            root.read(cx).state().read(cx).metrics_window,
            MetricsWindow::Min1
        );
        window.click("mon-mode-flat", cx);
        assert!(!root.read(cx).state().read(cx).monitoring_tree_mode);
        window.click("mon-mode-tree", cx);
        assert!(root.read(cx).state().read(cx).monitoring_tree_mode);
        window.click("mon-filter-anomalies", cx);
        assert!(root.read(cx).state().read(cx).monitoring_anomalies_only);
        window.click("mon-filter-anomalies", cx);

        // Host shell button opens real PTY terminal surface (no bottom input box)
        window.click("drawer-host-shell-btn", cx);
        assert!(root.read(cx).state().read(cx).drawer_expanded);
        assert!(window.find("terminal-surface").bounds().size.width > px(0.0));

        // Confirm remove dependents checkbox toggles cleanly
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.pending_confirm = Some(podpane_ui::state::ConfirmActionKind::RemoveContainer {
                    id: ContainerId::new("c1"),
                    name: "n8n".to_string(),
                });
                s.active_overlay = ActiveOverlay::ConfirmAction;
            });
        });
        window.render_frame(cx);
        assert!(root.read(cx).state().read(cx).remove_dependents_checked);
        window.click("confirm-dependents-toggle", cx);
        assert!(!root.read(cx).state().read(cx).remove_dependents_checked);
    })
    .unwrap();
}

#[test]
fn terminal_keystroke_encoding_handles_interactive_prompts_and_controls() {
    use podpane_ui::shell::terminal_view::encode_keystroke_to_pty_bytes;

    assert_eq!(
        encode_keystroke_to_pty_bytes("y", Some("y"), false, false, false),
        Some(b"y".to_vec())
    );
    assert_eq!(
        encode_keystroke_to_pty_bytes("n", Some("n"), false, false, false),
        Some(b"n".to_vec())
    );
    assert_eq!(
        encode_keystroke_to_pty_bytes("enter", None, false, false, false),
        Some(b"\r".to_vec())
    );
    assert_eq!(
        encode_keystroke_to_pty_bytes("backspace", None, false, false, false),
        Some(vec![0x7f])
    );
    assert_eq!(
        encode_keystroke_to_pty_bytes("tab", None, false, false, false),
        Some(b"\t".to_vec())
    );
    assert_eq!(
        encode_keystroke_to_pty_bytes("c", None, true, false, false),
        Some(vec![0x03])
    );
    assert_eq!(
        encode_keystroke_to_pty_bytes("up", None, false, false, false),
        Some(b"\x1b[A".to_vec())
    );
    assert_eq!(
        encode_keystroke_to_pty_bytes("space", None, false, false, false),
        Some(b" ".to_vec())
    );
}

#[gpui_kit::test]
fn containers_start_stop_and_three_dot_menu_work_in_list_and_grid_views(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.click("nav-containers", cx);

        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                let mut c1 = ContainerSummary::new(
                    ContainerId::new("c1"),
                    "web-app",
                    "nginx:alpine",
                    ContainerState::Running,
                );
                c1.cpu_percent = 1.5;
                c1.memory_bytes = 32 * 1024 * 1024;
                let c2 = ContainerSummary::new(
                    ContainerId::new("c2"),
                    "worker",
                    "alpine:3.20",
                    ContainerState::Exited {
                        exit_code: 0,
                        oom_killed: false,
                    },
                );
                s.containers = vec![c1, c2];
            });
        });
        window.render_frame(cx);

        // Start/Stop icon buttons render cleanly for both running & exited containers
        assert!(window.find("ctr-stop-c1").bounds().size.width > px(0.0));
        assert!(window.find("ctr-start-c2").bounds().size.width > px(0.0));

        // 3-dot overflow menu opens in List view with Copy run & Remove...
        window.click("ctr-more-c1", cx);
        assert_eq!(
            root.read(cx).state().read(cx).container_menu_open,
            Some(ContainerId::new("c1"))
        );
        assert!(window.find("ctr-menu-copy-run-c1").bounds().size.width > px(0.0));
        assert!(window.find("ctr-menu-rm-c1").bounds().size.width > px(0.0));

        // Clicking Copy run closes menu and sets clipboard notice
        window.click("ctr-menu-copy-run-c1", cx);
        assert_eq!(root.read(cx).state().read(cx).container_menu_open, None);

        // Switch to Grid view and verify Start/Stop & 3-dot menu work there too
        window.click("ctr-view-grid", cx);
        assert!(window.find("ctr-card-start-c2").bounds().size.width > px(0.0));
        window.click("ctr-card-more-c1", cx);
        assert_eq!(
            root.read(cx).state().read(cx).container_menu_open,
            Some(ContainerId::new("c1"))
        );
        assert!(window.find("ctr-menu-rm-c1").bounds().size.width > px(0.0));
        window.click("ctr-menu-rm-c1", cx);
        assert_eq!(
            root.read(cx).state().read(cx).active_overlay,
            ActiveOverlay::ConfirmAction
        );
        window.press("escape", cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn containers_row_click_disabled_optimistic_toast_image_unused_and_ssh_prompt_work(
    cx: &mut TestAppContext,
) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, window, cx| {
        window.click("nav-containers", cx);
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.containers = vec![ContainerSummary::new(
                    ContainerId::new("c1"),
                    "web-app",
                    "nginx:alpine",
                    ContainerState::Running,
                )];
                s.images = vec![
                    {
                        let mut img = ImageSummary::new(
                            ImageId("img-used".to_string()),
                            "nginx",
                            "alpine",
                            12_000,
                        );
                        img.in_use = true;
                        img
                    },
                    ImageSummary::new(ImageId("img-unused".to_string()), "ubuntu", "24.04", 24_000),
                    {
                        let mut img = ImageSummary::new(
                            ImageId("img-dang".to_string()),
                            "<none>",
                            "<none>",
                            8_000,
                        );
                        img.dangling = true;
                        img
                    },
                ];
            });
        });
        window.render_frame(cx);

        // Search bar renders on Containers page
        assert!(window.find("ctr-search-input").bounds().size.width > px(0.0));

        // Clicking row does NOT open inspect anymore
        window.click("ctr-row-c1", cx);
        assert!(root.read(cx).state().read(cx).inspected_container.is_none());

        // Inspect is accessible via the 3-dot overflow menu
        window.click("ctr-more-c1", cx);
        window.click("ctr-menu-inspect-c1", cx);
        assert!(root.read(cx).state().read(cx).inspected_container.is_some());
        window.click("ctr-back-btn", cx);

        // Optimistic pending operation disables row actions and ToastStack renders & dismisses
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.pending_container_ops
                    .insert(ContainerId::new("c1"), PendingContainerOp::Stopping);
                s.start_background_task("t-stop-c1", "Stopping web-app", "Executing on local...");
                s.finish_background_task_success("t-stop-c1", "Stopped web-app", None);
            });
        });
        window.render_frame(cx);
        assert!(window.find("toast-t-stop-c1").bounds().size.width > px(0.0));
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.pending_container_ops.clear();
                s.dismiss_toast("t-stop-c1");
            });
        });
        window.render_frame(cx);
        assert!(root.read(cx).state().read(cx).toasts.is_empty());

        // Images page has Unused filter tab + SearchFilterBar
        window.click("nav-images", cx);
        assert!(window.find("img-search-input").bounds().size.width > px(0.0));
        window.click("img-filter-unused", cx);
        assert_eq!(
            root.read(cx).state().read(cx).image_filter,
            ImageFilter::Unused
        );
        assert_eq!(root.read(cx).state().read(cx).filtered_images().len(), 1);
        assert_eq!(
            root.read(cx).state().read(cx).filtered_images()[0].id,
            ImageId("img-unused".to_string())
        );

        // SSH password prompt overlay renders for saved SSH hosts
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                s.hosts.push(HostProfile::new(
                    HostId::new("ssh-saved"),
                    "homeserver",
                    RuntimeKind::Docker,
                    HostTransport::RemoteSsh {
                        alias: "homeserver".to_string(),
                        hostname: "192.168.1.44".to_string(),
                        port: 22,
                        user: "pixy".to_string(),
                        auth_method: SshAuthMethod::Password,
                        identity_file: None,
                        proxy_jump: None,
                        socket_path: None,
                    },
                ));
                s.ssh_password_prompt_host_id = Some(HostId::new("ssh-saved"));
                s.active_overlay = ActiveOverlay::SshPasswordPrompt;
            });
        });
        window.render_frame(cx);
        assert!(window.find("ssh-password-prompt-modal").bounds().size.width > px(0.0));
        window.press("escape", cx);
    })
    .unwrap();
}

#[gpui_kit::test]
fn recent_stacks_are_host_scoped_and_persisted_in_settings(cx: &mut TestAppContext) {
    let (handle, root) = open_test_root(cx);

    cx.update_window(handle.into(), |_, _, cx| {
        root.update(cx, |app_root, cx| {
            app_root.state().update(cx, |s, _| {
                let host_a = HostProfile::new(
                    HostId::new("wsl-fedora"),
                    "Fedora",
                    RuntimeKind::PodmanRootless,
                    HostTransport::WslDistro {
                        distro_name: "Fedora".to_string(),
                        socket_path: "/run/user/1000/podman/podman.sock".to_string(),
                    },
                );
                let host_b = HostProfile::new(
                    HostId::new("ssh-debian"),
                    "Debian",
                    RuntimeKind::Docker,
                    HostTransport::RemoteSsh {
                        alias: "debian".to_string(),
                        hostname: "192.168.1.44".to_string(),
                        port: 22,
                        user: "pixy".to_string(),
                        auth_method: SshAuthMethod::Auto,
                        identity_file: None,
                        proxy_jump: None,
                        socket_path: None,
                    },
                );
                s.hosts = vec![host_a, host_b];
                s.select_host(HostId::new("wsl-fedora"));

                s.apply_host_stack_workspace(
                    podpane_engine::HostStackWorkspace {
                        name: "memos".to_string(),
                        directory: "/home/pixy/stacks/memos".to_string(),
                        branch: None,
                        files: vec![podpane_engine::HostWorkspaceFile {
                            name: "compose.yml".to_string(),
                            size_bytes: 24,
                            content: "services:\n  app:\n    image: alpine\n".to_string(),
                            guardrail: podpane_engine::StackFileGuardrail::Allowed,
                        }],
                    },
                    podpane_ui::state::StackSourceKind::LocalFolder,
                );
                assert_eq!(s.stack_folders.len(), 1);
                assert_eq!(s.settings.recent_stacks.len(), 1);
                assert_eq!(
                    s.settings.recent_stacks[0].host_id,
                    HostId::new("wsl-fedora")
                );

                // Switching to Debian hides Fedora's stack folders.
                s.select_host(HostId::new("ssh-debian"));
                assert!(s.stack_folders.is_empty());

                // Switching back to Fedora restores the persisted recent stack & cached files.
                s.select_host(HostId::new("wsl-fedora"));
                assert_eq!(s.stack_folders.len(), 1);
                assert_eq!(s.stack_folders[0].name, "memos");
                assert_eq!(s.stack_folders[0].files.len(), 1);
            });
        });
    })
    .unwrap();
}
