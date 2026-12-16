use gpui_kit::assets::IconName;
use gpui_kit::component::TitleBar;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, Window, div, px, transparent_black,
};

use crate::components::{IconButton, KeyCap};
use crate::icons::{logo_mark, lucide_icon};
use crate::state::{ActiveOverlay, AppRoute, AppState, SettingsTab};
use crate::theme::{PodpaneThemeExt, cycle_theme};

pub fn render_window_title_bar(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    let is_dark = matches!(
        cx.podpane_theme().theme.base,
        podpane_core::theme::ThemeBase::Dark
    );
    let theme_icon = if is_dark {
        IconName::Moon
    } else {
        IconName::Sun
    };
    let palette_kbd = if cfg!(target_os = "macos") {
        "⌘K"
    } else {
        "Ctrl+K"
    };
    let left_zone_width = if cfg!(target_os = "macos") {
        px(140.0)
    } else {
        px(208.0)
    };
    let sidebar_collapsed = state.sidebar_collapsed;
    let has_tasks = !state.tasks.is_empty();
    let unread_errors = state.unread_error_count();
    let unread_notifs = state.unread_notification_count();
    let active_overlay = state.active_overlay;

    let mut bar = TitleBar::new()
        .h(px(36.0))
        .bg(transparent_black())
        .border_b_0()
        .pr(px(4.0));

    if !cfg!(target_os = "macos") {
        bar = bar.pl(px(12.0));
    }

    bar.child(
        div()
            .w_full()
            .h_full()
            .flex()
            .items_center()
            .child(
                div()
                    .w(left_zone_width)
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_shrink_0()
                    .child(logo_mark(px(15.0)))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(tokens.text_primary)
                            .child(podpane_core::APP_NAME),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(tokens.text_muted)
                            .child(format!("v{}", podpane_core::APP_VERSION)),
                    )
                    .child(div().flex_1())
                    .child(
                        IconButton::new("collapse-sidebar-btn", IconName::PanelLeft)
                            .active(sidebar_collapsed)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| s.toggle_sidebar());
                                cx.notify();
                            })),
                    ),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("cmd-palette-trigger")
                    .test_support()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, window, _| {
                        window.prevent_default();
                    })
                    .w(px(260.0))
                    .h(px(24.0))
                    .pl(px(8.0))
                    .pr(px(6.0))
                    .rounded(tokens.radius_control)
                    .bg(tokens.bg_control)
                    .border_1()
                    .border_color(tokens.line_hairline)
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(tokens.bg_hover))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.state.update(cx, |s, _| {
                            s.active_overlay = ActiveOverlay::CommandPalette;
                        });
                        this.command_input.update(cx, |i, cx| {
                            i.set_value("", window, cx);
                            i.focus(window, cx);
                        });
                        cx.notify();
                    }))
                    .child(lucide_icon(IconName::Search, px(12.0), tokens.text_muted))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.0))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(tokens.text_muted)
                            .child("Search or jump..."),
                    )
                    .child(KeyCap::new(palette_kbd)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .pr(px(4.0))
                    .child(
                        div()
                            .relative()
                            .child(
                                IconButton::new("titlebar-activity-btn", IconName::Activity)
                                    .active(
                                        has_tasks
                                            || unread_notifs > 0
                                            || active_overlay == ActiveOverlay::Activity,
                                    )
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.active_overlay =
                                                if s.active_overlay == ActiveOverlay::Activity {
                                                    ActiveOverlay::None
                                                } else {
                                                    s.mark_all_notifications_read();
                                                    ActiveOverlay::Activity
                                                };
                                        });
                                        if this.state.read(cx).active_overlay
                                            == ActiveOverlay::Activity
                                        {
                                            use gpui_kit::Focusable as _;
                                            this.focus_handle(cx).focus(window, cx);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .when(
                                unread_errors > 0 || unread_notifs > 0 || has_tasks,
                                |wrap| {
                                    let dot_color = if unread_errors > 0 {
                                        tokens.status_rose
                                    } else {
                                        tokens.accent_default
                                    };
                                    wrap.child(
                                        div()
                                            .absolute()
                                            .top(px(3.0))
                                            .right(px(3.0))
                                            .w(px(6.0))
                                            .h(px(6.0))
                                            .rounded(px(99.0))
                                            .bg(dot_color),
                                    )
                                },
                            ),
                    )
                    .child(IconButton::new("titlebar-theme-btn", theme_icon).on_click(
                        |_, window: &mut Window, cx: &mut App| {
                            cycle_theme(window, cx);
                        },
                    ))
                    .child(
                        IconButton::new("titlebar-settings-btn", IconName::Settings)
                            .active(matches!(state.active_route, AppRoute::Settings(_)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.navigate(AppRoute::Settings(SettingsTab::Appearance));
                                });
                                cx.notify();
                            })),
                    ),
            ),
    )
}
