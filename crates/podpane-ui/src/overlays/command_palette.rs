use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, Window, div, px,
};

use crate::components::KeyCap;
use crate::icons::lucide_icon;
use crate::state::{ActiveOverlay, AppRoute, AppState, SettingsTab};
use crate::theme::{PodpaneThemeExt, cycle_theme};

use super::overlay_card_shell;

enum PaletteAction {
    Navigate(AppRoute),
    ToggleSidebar,
    ToggleDrawer,
    OpenConnectHost,
    CycleTheme,
}

struct PaletteEntry {
    id: &'static str,
    group: &'static str,
    label: &'static str,
    hint: &'static str,
    icon: IconName,
    action: PaletteAction,
}

pub fn render_command_palette(
    _state: &AppState,
    command_input: &Entity<InputState>,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let query = command_input.read(cx).value().trim().to_ascii_lowercase();

    let all_entries = vec![
        PaletteEntry {
            id: "pal-home",
            group: "Navigation",
            label: "Go to Home",
            hint: "Dashboard",
            icon: IconName::LayoutDashboard,
            action: PaletteAction::Navigate(AppRoute::Home),
        },
        PaletteEntry {
            id: "pal-containers",
            group: "Navigation",
            label: "Go to Containers",
            hint: "Workloads",
            icon: IconName::Box,
            action: PaletteAction::Navigate(AppRoute::Containers),
        },
        PaletteEntry {
            id: "pal-pods",
            group: "Navigation",
            label: "Go to Pods & Quadlets",
            hint: "Podman",
            icon: IconName::Boxes,
            action: PaletteAction::Navigate(AppRoute::PodsQuadlets),
        },
        PaletteEntry {
            id: "pal-deploy",
            group: "Navigation",
            label: "Go to Deploy",
            hint: "Compose & Builder",
            icon: IconName::Rocket,
            action: PaletteAction::Navigate(AppRoute::Deploy),
        },
        PaletteEntry {
            id: "pal-images",
            group: "Navigation",
            label: "Go to Images",
            hint: "Registry",
            icon: IconName::Layers,
            action: PaletteAction::Navigate(AppRoute::Images),
        },
        PaletteEntry {
            id: "pal-volumes",
            group: "Navigation",
            label: "Go to Volumes",
            hint: "Storage",
            icon: IconName::Database,
            action: PaletteAction::Navigate(AppRoute::Volumes),
        },
        PaletteEntry {
            id: "pal-networks",
            group: "Navigation",
            label: "Go to Networks",
            hint: "IPAM",
            icon: IconName::Network,
            action: PaletteAction::Navigate(AppRoute::Networks),
        },
        PaletteEntry {
            id: "pal-monitoring",
            group: "Navigation",
            label: "Go to Monitoring",
            hint: "Stats & Prune",
            icon: IconName::Activity,
            action: PaletteAction::Navigate(AppRoute::Monitoring),
        },
        PaletteEntry {
            id: "pal-topology",
            group: "Navigation",
            label: "Go to Topology",
            hint: "Graph",
            icon: IconName::Share2,
            action: PaletteAction::Navigate(AppRoute::Topology),
        },
        PaletteEntry {
            id: "pal-settings",
            group: "Navigation",
            label: "Open Settings",
            hint: "Appearance & SSH",
            icon: IconName::Settings,
            action: PaletteAction::Navigate(AppRoute::Settings(SettingsTab::Appearance)),
        },
        PaletteEntry {
            id: "pal-connect",
            group: "Actions",
            label: "Connect Host",
            hint: "Remote SSH or WSL2",
            icon: IconName::Server,
            action: PaletteAction::OpenConnectHost,
        },
        PaletteEntry {
            id: "pal-sidebar",
            group: "Actions",
            label: "Toggle Sidebar",
            hint: "Collapse / Expand",
            icon: IconName::PanelLeft,
            action: PaletteAction::ToggleSidebar,
        },
        PaletteEntry {
            id: "pal-drawer",
            group: "Actions",
            label: "Toggle Terminal Drawer",
            hint: "Inspector",
            icon: IconName::Terminal,
            action: PaletteAction::ToggleDrawer,
        },
        PaletteEntry {
            id: "pal-theme",
            group: "Actions",
            label: "Switch Theme Preset",
            hint: "Dark / Smoked / Light / Islands",
            icon: IconName::Moon,
            action: PaletteAction::CycleTheme,
        },
    ];

    let filtered: Vec<PaletteEntry> = all_entries
        .into_iter()
        .filter(|entry| {
            query.is_empty()
                || entry.label.to_ascii_lowercase().contains(&query)
                || entry.hint.to_ascii_lowercase().contains(&query)
                || entry.group.to_ascii_lowercase().contains(&query)
        })
        .take(9)
        .collect();

    let tokens = cx.podpane_theme().tokens.clone();
    let command_input = command_input.clone();

    div()
        .absolute()
        .inset_0()
        .pt(px(84.0))
        .flex()
        .justify_center()
        .items_start()
        .child(
            overlay_card_shell(cx, px(540.0))
                .id("command-palette-modal")
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(10.0))
                        .border_b_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(lucide_icon(IconName::Search, px(15.0), tokens.text_muted))
                        .child(
                            div()
                                .flex_1()
                                .child(Input::new(&command_input).appearance(false)),
                        )
                        .child(KeyCap::new("Esc")),
                )
                .child(
                    div()
                        .p(px(8.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .when(filtered.is_empty(), |this| {
                            this.child(
                                div()
                                    .py(px(24.0))
                                    .flex()
                                    .justify_center()
                                    .text_size(px(12.0))
                                    .text_color(tokens.text_muted)
                                    .child("No matching commands or routes"),
                            )
                        })
                        .children(filtered.into_iter().map(|entry| {
                            let action = entry.action;
                            div()
                                .id(entry.id)
                                .test_support()
                                .h(px(34.0))
                                .px(px(10.0))
                                .rounded(tokens.radius_control)
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(tokens.bg_hover))
                                .on_click(cx.listener(move |this, _, window: &mut Window, cx| {
                                    match action {
                                        PaletteAction::Navigate(route) => {
                                            this.state.update(cx, |s, _| s.navigate(route));
                                        }
                                        PaletteAction::ToggleSidebar => {
                                            this.state.update(cx, |s, _| {
                                                s.toggle_sidebar();
                                                s.close_overlay();
                                            });
                                        }
                                        PaletteAction::ToggleDrawer => {
                                            this.state.update(cx, |s, _| {
                                                s.toggle_drawer();
                                                s.close_overlay();
                                            });
                                        }
                                        PaletteAction::OpenConnectHost => {
                                            this.state.update(cx, |s, _| {
                                                s.active_overlay = ActiveOverlay::ConnectHost;
                                            });
                                        }
                                        PaletteAction::CycleTheme => {
                                            cycle_theme(window, cx);
                                            this.state.update(cx, |s, _| s.close_overlay());
                                        }
                                    }
                                    cx.notify();
                                }))
                                .child(lucide_icon(entry.icon, px(15.0), tokens.text_secondary))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(13.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(tokens.text_primary)
                                        .child(entry.label),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(tokens.text_muted)
                                        .child(entry.hint),
                                )
                        })),
                ),
        )
        .into_any_element()
}
