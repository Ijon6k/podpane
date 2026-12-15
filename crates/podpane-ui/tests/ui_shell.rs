#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gpui_kit::base::Root;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, Entity, TestAppContext, Window, px, size};
use podpane_core::model::HostId;
use podpane_core::safety::WriteLockMode;
use podpane_core::theme::PodpaneTheme;
use podpane_engine::{SessionKey, SessionKind};
use podpane_ui::state::{ActiveOverlay, AppRoute, SettingsTab};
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
