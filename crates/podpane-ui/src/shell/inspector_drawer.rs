use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, FocusHandle, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, StatefulInteractiveElement, Styled, TestSupportExt, Window, div, px,
};

use crate::components::{IconButton, PaneButton, StatusDot, StatusTone};
use crate::icons::lucide_icon;
use crate::state::{AppState, DrawerSessionKind};
use crate::theme::PodpaneThemeExt;

pub fn render_inspector_drawer(
    state: &AppState,
    terminal_focus_handle: &FocusHandle,
    window: &Window,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let expanded = state.drawer_expanded;
    let viewport_h = f32::from(window.viewport_size().height);
    let max_h = (viewport_h - 120.0).max(260.0);
    let height = if !expanded {
        px(36.0)
    } else if state.drawer_maximized {
        px(max_h)
    } else {
        px(state.drawer_height.clamp(160.0, max_h))
    };

    let active_session = state
        .active_session_id
        .as_deref()
        .and_then(|id| state.sessions.iter().find(|s| s.id == id))
        .or_else(|| state.sessions.first());

    let session_count = state.sessions.len();
    let toggle_icon = if expanded {
        IconName::ChevronDown
    } else {
        IconName::ChevronUp
    };
    let max_icon = if state.drawer_maximized {
        IconName::Minimize2
    } else {
        IconName::Maximize2
    };
    let handle_line_color = if state.drawer_resizing {
        tokens.accent_default
    } else {
        tokens.line_strong
    };

    let shell_ext_container = active_session
        .and_then(|s| (s.kind == DrawerSessionKind::Terminal).then(|| s.target_id.clone()));
    let terminal_focused = terminal_focus_handle.is_focused(window);

    div()
        .id("inspector-drawer")
        .test_support()
        .w_full()
        .h(height)
        .bg(tokens.bg_shell)
        .border_t_1()
        .border_color(tokens.line_hairline)
        .flex()
        .flex_col()
        .flex_shrink_0()
        .child(
            div()
                .id("drawer-resize-handle")
                .test_support()
                .h(px(6.0))
                .w_full()
                .cursor_row_resize()
                .flex()
                .items_center()
                .justify_center()
                .hover(|s| s.bg(tokens.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        let click_y = f32::from(event.position.y);
                        if event.click_count >= 2 {
                            this.state.update(cx, |s, _| {
                                s.drawer_resizing = false;
                                s.toggle_drawer_maximized();
                            });
                        } else {
                            this.state.update(cx, |s, _| {
                                s.drawer_resizing = true;
                                s.drawer_drag_start_y = click_y;
                                s.drawer_drag_start_height = if s.drawer_expanded {
                                    if s.drawer_maximized {
                                        max_h
                                    } else {
                                        s.drawer_height
                                    }
                                } else {
                                    36.0
                                };
                            });
                        }
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .w(px(40.0))
                        .h(px(2.0))
                        .rounded(px(2.0))
                        .bg(handle_line_color),
                ),
        )
        .child(
            div()
                .h(px(30.0))
                .w_full()
                .px(px(12.0))
                .border_b_1()
                .border_color(tokens.line_hairline)
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .children(state.sessions.iter().map(|session| {
                            let is_active = active_session.is_some_and(|a| a.id == session.id);
                            let sid = session.id.clone();
                            let close_id = session.id.clone();
                            let tab_bg = if is_active {
                                tokens.bg_selected
                            } else {
                                tokens.bg_control
                            };
                            let tab_border = if is_active {
                                tokens.line_strong
                            } else {
                                tokens.line_hairline
                            };
                            let tab_fg = if is_active {
                                tokens.text_primary
                            } else {
                                tokens.text_secondary
                            };

                            div()
                                .id(format!("drawer-tab-{}", session.id))
                                .test_support()
                                .h(px(24.0))
                                .px(px(8.0))
                                .rounded(tokens.radius_control)
                                .bg(tab_bg)
                                .border_1()
                                .border_color(tab_border)
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.active_session_id = Some(sid.clone());
                                        s.drawer_expanded = true;
                                    });
                                    cx.notify();
                                }))
                                .child(session_badge(session.kind, tokens.text_secondary))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(tab_fg)
                                        .child(session.title.clone()),
                                )
                                .child(
                                    div()
                                        .id(format!("close-tab-{}", session.id))
                                        .p(px(2.0))
                                        .rounded(px(4.0))
                                        .cursor_pointer()
                                        .hover(|s| s.bg(tokens.bg_hover))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.state.update(cx, |s, _| {
                                                s.close_session(&close_id);
                                            });
                                            cx.notify();
                                        }))
                                        .child(lucide_icon(IconName::X, px(11.0), tokens.text_muted)),
                                )
                        }))
                        .when(session_count == 0, |this| {
                            this.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(lucide_icon(
                                        IconName::Terminal,
                                        px(14.0),
                                        tokens.text_muted,
                                    ))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(tokens.text_muted)
                                            .child("Terminal & Logs"),
                                    ),
                            )
                        }),
                )
                .child(
                    div()
                        .id("drawer-host-shell-btn")
                        .test_support()
                        .h(px(22.0))
                        .px(px(8.0))
                        .rounded(tokens.radius_control)
                        .bg(tokens.bg_control)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .text_size(px(11.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(tokens.text_secondary)
                        .cursor_pointer()
                        .hover(|s| s.bg(tokens.bg_hover).text_color(tokens.text_primary))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.trigger_open_host_shell(window, cx);
                        }))
                        .child(lucide_icon(IconName::Server, px(11.0), tokens.accent_fg))
                        .child("+ Host Shell"),
                )
                .child(div().flex_1())
                .when_some(active_session, |bar, session| {
                    if matches!(
                        session.kind,
                        DrawerSessionKind::Terminal | DrawerSessionKind::HostShell
                    ) {
                        let clear_id = session.id.clone();
                        let ext_target = shell_ext_container.clone();
                        return bar
                            .child(
                                PaneButton::new("drawer-terminal-clear", "Clear")
                                    .secondary()
                                    .compact_height()
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.clear_session_lines(&clear_id);
                                        });
                                        this.trigger_terminal_bytes(&clear_id, vec![0x0c], cx);
                                        cx.notify();
                                    })),
                            )
                            .child(
                                PaneButton::new("drawer-terminal-ext", "External")
                                    .secondary()
                                    .compact_height()
                                    .icon(IconName::ExternalLink)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.trigger_open_external_terminal(ext_target.clone(), cx);
                                    })),
                            );
                    }
                    if !matches!(
                        session.kind,
                        DrawerSessionKind::Logs | DrawerSessionKind::StackLogs
                    ) {
                        return bar;
                    }
                    let pause_id = session.id.clone();
                    let follow_id = session.id.clone();
                    let clear_id = session.id.clone();
                    let pause_label = if session.paused { "Resume" } else { "Pause" };
                    let follow_label = if session.follow { "Following" } else { "Follow" };
                    bar.child(
                        div()
                            .id("drawer-log-pause")
                            .h(px(22.0))
                            .px(px(6.0))
                            .rounded(tokens.radius_kbd)
                            .text_size(px(11.0))
                            .text_color(tokens.text_secondary)
                            .cursor_pointer()
                            .hover(|s| s.bg(tokens.bg_hover))
                            .flex()
                            .items_center()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.update(cx, |s, _| s.toggle_session_pause(&pause_id));
                                cx.notify();
                            }))
                            .child(pause_label),
                    )
                    .child(
                        div()
                            .id("drawer-log-follow")
                            .h(px(22.0))
                            .px(px(6.0))
                            .rounded(tokens.radius_kbd)
                            .text_size(px(11.0))
                            .text_color(if session.follow {
                                tokens.accent_fg
                            } else {
                                tokens.text_secondary
                            })
                            .cursor_pointer()
                            .hover(|s| s.bg(tokens.bg_hover))
                            .flex()
                            .items_center()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state
                                    .update(cx, |s, _| s.toggle_session_follow(&follow_id));
                                cx.notify();
                            }))
                            .child(follow_label),
                    )
                    .child(
                        div()
                            .id("drawer-log-clear")
                            .h(px(22.0))
                            .px(px(6.0))
                            .rounded(tokens.radius_kbd)
                            .text_size(px(11.0))
                            .text_color(tokens.text_secondary)
                            .cursor_pointer()
                            .hover(|s| s.bg(tokens.bg_hover))
                            .flex()
                            .items_center()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.update(cx, |s, _| s.clear_session_lines(&clear_id));
                                cx.notify();
                            }))
                            .child("Clear"),
                    )
                })
                .when(session_count > 0, |this| {
                    this.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(tokens.text_muted)
                            .child(format!(
                                "{session_count} active {} · persistent across views",
                                if session_count == 1 {
                                    "session"
                                } else {
                                    "sessions"
                                }
                            )),
                    )
                    .child(
                        div()
                            .id("drawer-close-all")
                            .test_support()
                            .h(px(22.0))
                            .px(px(6.0))
                            .rounded(tokens.radius_kbd)
                            .flex()
                            .items_center()
                            .text_size(px(11.0))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(tokens.text_secondary)
                            .cursor_pointer()
                            .hover(|s| s.bg(tokens.bg_hover))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| s.close_all_sessions());
                                cx.notify();
                            }))
                            .child("Close all"),
                    )
                })
                .child(
                    IconButton::new("drawer-maximize-btn", max_icon).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.state.update(cx, |s, _| s.toggle_drawer_maximized());
                            this.sync_active_pty_size(window, cx);
                            cx.notify();
                        },
                    )),
                )
                .child(
                    IconButton::new("drawer-toggle-btn", toggle_icon).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.state.update(cx, |s, _| s.toggle_drawer());
                            cx.notify();
                        },
                    )),
                ),
        )
        .when(expanded, |this| {
            this.child(
                div()
                    .id("drawer-scroll-body")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .bg(tokens.bg_inset)
                    .overflow_y_scrollbar()
                    .p(px(12.0))
                    .font_family("JetBrainsMono Nerd Font")
                    .text_size(px(12.0))
                    .line_height(px(18.0))
                    .when_some(active_session, |body, session| {
                        if matches!(
                            session.kind,
                            DrawerSessionKind::Terminal | DrawerSessionKind::HostShell
                        ) {
                            return body.child(
                                crate::shell::terminal_view::render_terminal_surface(
                                    session,
                                    state.terminal_screens.get(&session.id),
                                    terminal_focus_handle,
                                    terminal_focused,
                                    cx,
                                ),
                            );
                        }
                        if session.kind == DrawerSessionKind::Env {
                            let sid = session.id.clone();
                            return body
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .children(session.env_rows.iter().map(|row| {
                                    let sess_for_click = sid.clone();
                                    let env_key = row.key.clone();
                                    let eye_icon = if row.revealed {
                                        IconName::EyeOff
                                    } else {
                                        IconName::Eye
                                    };
                                    div()
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(4.0))
                                        .bg(tokens.bg_control)
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(10.0))
                                                .child(
                                                    div()
                                                        .min_w(px(180.0))
                                                        .text_color(tokens.text_primary)
                                                        .child(row.key.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .text_color(tokens.text_secondary)
                                                        .child(row.display_value.clone()),
                                                ),
                                        )
                                        .when(row.is_secret, |r| {
                                            r.child(
                                                div()
                                                    .id(format!("env-reveal-{}", row.key))
                                                    .p(px(3.0))
                                                    .rounded(px(4.0))
                                                    .cursor_pointer()
                                                    .hover(|s| s.bg(tokens.bg_hover))
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.state.update(cx, |s, _| {
                                                            s.toggle_env_reveal(
                                                                &sess_for_click,
                                                                &env_key,
                                                            );
                                                        });
                                                        cx.notify();
                                                    }))
                                                    .child(lucide_icon(
                                                        eye_icon,
                                                        px(12.0),
                                                        tokens.text_muted,
                                                    )),
                                            )
                                        })
                                }));
                        }
                        body.flex()
                            .flex_col()
                            .gap(px(2.0))
                            .children(session.lines.iter().map(|line| {
                                let line_color = if line.starts_with("[stderr]")
                                    || line.starts_with("[error]")
                                    || line.starts_with("# error")
                                {
                                    tokens.status_rose
                                } else if line.starts_with("$ ") {
                                    tokens.accent_fg
                                } else if line.starts_with("# ") {
                                    tokens.text_muted
                                } else {
                                    tokens.text_secondary
                                };
                                div().text_color(line_color).child(line.clone())
                            }))
                    })
                    .when(active_session.is_none(), |body| {
                        body.flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .font_family("Plus Jakarta Sans")
                                    .text_size(px(13.0))
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(tokens.text_secondary)
                                    .child("No active terminal sessions"),
                            )
                            .child(
                                div()
                                    .font_family("Plus Jakarta Sans")
                                    .text_size(px(12.0))
                                    .text_color(tokens.text_muted)
                                    .child(
                                        "Click '+ Host Shell' or open a container shell / log stream to inspect output and run commands here.",
                                    ),
                            )
                    }),
            )
        })
}

fn session_badge(kind: DrawerSessionKind, color: gpui_kit::Hsla) -> gpui_kit::AnyElement {
    use gpui_kit::IntoElement as _;
    match kind {
        DrawerSessionKind::Terminal => StatusDot::new(StatusTone::Green)
            .size(px(5.0))
            .into_any_element(),
        DrawerSessionKind::Logs => {
            lucide_icon(IconName::ScrollText, px(13.0), color).into_any_element()
        }
        DrawerSessionKind::Env => lucide_icon(IconName::Key, px(13.0), color).into_any_element(),
        DrawerSessionKind::StackLogs => {
            lucide_icon(IconName::Layers, px(13.0), color).into_any_element()
        }
        DrawerSessionKind::HostShell => {
            lucide_icon(IconName::Server, px(13.0), color).into_any_element()
        }
    }
}
