pub mod about_updates;
pub mod appearance;
pub mod engines_registries;
pub mod safety_ssh;
pub mod system;
pub mod terminal_logs;

use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};

use crate::overlays::OverlayInputs;
use crate::state::{AppRoute, AppState, SettingsTab};
use crate::theme::PodpaneThemeExt;

pub fn render_settings(
    state: &AppState,
    active_tab: SettingsTab,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();

    let body = match active_tab {
        SettingsTab::Appearance => appearance::render_appearance(state, inputs, cx),
        SettingsTab::SafetySsh => safety_ssh::render_safety_ssh(state, cx),
        SettingsTab::EnginesRegistries => {
            engines_registries::render_engines_registries(state, inputs, cx)
        }
        SettingsTab::TerminalLogs => terminal_logs::render_terminal_logs(state, cx),
        SettingsTab::System => system::render_system(state, cx),
        SettingsTab::AboutUpdates => about_updates::render_about_updates(state, cx),
    };

    div()
        .w_full()
        .flex()
        .gap(px(18.0))
        .child(
            div()
                .w(px(200.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(settings_nav_item(
                    "settings-nav-appearance",
                    "Appearance",
                    active_tab == SettingsTab::Appearance,
                    SettingsTab::Appearance,
                    cx,
                ))
                .child(settings_nav_item(
                    "settings-nav-safety",
                    "Safety & SSH",
                    active_tab == SettingsTab::SafetySsh,
                    SettingsTab::SafetySsh,
                    cx,
                ))
                .child(settings_nav_item(
                    "settings-nav-engines",
                    "Engines & Registries",
                    active_tab == SettingsTab::EnginesRegistries,
                    SettingsTab::EnginesRegistries,
                    cx,
                ))
                .child(settings_nav_item(
                    "settings-nav-terminal",
                    "Terminal & Logs",
                    active_tab == SettingsTab::TerminalLogs,
                    SettingsTab::TerminalLogs,
                    cx,
                ))
                .child(settings_nav_item(
                    "settings-nav-system",
                    "System",
                    active_tab == SettingsTab::System,
                    SettingsTab::System,
                    cx,
                ))
                .child(settings_nav_item(
                    "settings-nav-about",
                    "About & Updates",
                    active_tab == SettingsTab::AboutUpdates,
                    SettingsTab::AboutUpdates,
                    cx,
                )),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .border_l_1()
                .border_color(tokens.line_hairline)
                .pl(px(18.0))
                .child(body),
        )
        .into_any_element()
}

fn settings_nav_item(
    id: &'static str,
    label: &'static str,
    active: bool,
    tab: SettingsTab,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(30.0))
        .px(px(10.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_shell
        })
        .flex()
        .items_center()
        .text_size(px(13.0))
        .font_weight(if active {
            gpui_kit::FontWeight::SEMIBOLD
        } else {
            gpui_kit::FontWeight::MEDIUM
        })
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| {
                s.navigate(AppRoute::Settings(tab));
            });
            cx.notify();
        }))
        .child(label)
}

pub(crate) fn setting_toggle_row(
    id: &'static str,
    title: &'static str,
    description: &'static str,
    enabled: bool,
    on_toggle: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .px(px(12.0))
        .py(px(10.0))
        .rounded(tokens.radius_control)
        .bg(tokens.bg_inset)
        .border_1()
        .border_color(tokens.line_hairline)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(tokens.text_primary)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(tokens.text_muted)
                        .child(description),
                ),
        )
        .child(
            div()
                .id(id)
                .test_support()
                .h(px(26.0))
                .px(px(10.0))
                .rounded(tokens.radius_control)
                .bg(if enabled {
                    tokens.accent_soft
                } else {
                    tokens.bg_control
                })
                .border_1()
                .border_color(if enabled {
                    tokens.accent_default
                } else {
                    tokens.line_hairline
                })
                .flex()
                .items_center()
                .text_size(px(11.5))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(if enabled {
                    tokens.accent_fg
                } else {
                    tokens.text_muted
                })
                .cursor_pointer()
                .on_click(on_toggle)
                .child(if enabled { "Enabled" } else { "Disabled" }),
        )
        .into_any_element()
}
