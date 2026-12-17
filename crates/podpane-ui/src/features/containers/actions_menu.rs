use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::{ContainerState, ContainerSummary};

use crate::icons::lucide_icon;
use crate::shell::ContainerBulkAction;
use crate::state::{ActiveOverlay, AppState, ConfirmActionKind, NotificationSeverity};
use crate::theme::PodpaneThemeExt;

pub fn render_start_stop_icon_btn(
    id: impl Into<ElementId>,
    ctr_id: podpane_core::model::ContainerId,
    is_running: bool,
    disabled: bool,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let (bg, border) = if is_running {
        (tokens.status_rose_soft, tokens.status_rose)
    } else {
        (tokens.status_green_soft, tokens.status_green)
    };

    div()
        .id(id)
        .test_support()
        .w(px(26.0))
        .h(px(26.0))
        .rounded(tokens.radius_control)
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .items_center()
        .justify_center()
        .when(disabled, |d| d.opacity(0.45))
        .when(!disabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.opacity(0.85))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    let action = if is_running {
                        ContainerBulkAction::Stop
                    } else {
                        ContainerBulkAction::Start
                    };
                    this.trigger_containers_action(vec![ctr_id.clone()], action, cx);
                }))
        })
        .child(if disabled {
            lucide_icon(IconName::LoaderCircle, px(12.0), tokens.text_muted).into_any_element()
        } else if is_running {
            div()
                .w(px(9.0))
                .h(px(9.0))
                .rounded(px(2.0))
                .bg(tokens.status_rose)
                .into_any_element()
        } else {
            lucide_icon(IconName::Play, px(12.0), tokens.status_green).into_any_element()
        })
        .into_any_element()
}

pub fn render_more_menu_trigger(
    id: impl Into<ElementId>,
    ctr_id: podpane_core::model::ContainerId,
    is_open: bool,
    disabled: bool,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .w(px(26.0))
        .h(px(26.0))
        .rounded(tokens.radius_control)
        .bg(if is_open {
            tokens.bg_selected
        } else {
            tokens.bg_control
        })
        .border_1()
        .border_color(if is_open {
            tokens.line_strong
        } else {
            tokens.line_hairline
        })
        .flex()
        .items_center()
        .justify_center()
        .when(disabled, |d| d.opacity(0.45))
        .when(!disabled, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(tokens.bg_hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.state.update(cx, |s, _| {
                        if s.container_menu_open.as_ref() == Some(&ctr_id) {
                            s.container_menu_open = None;
                        } else {
                            s.container_menu_open = Some(ctr_id.clone());
                        }
                    });
                    cx.notify();
                }))
        })
        .child(lucide_icon(
            IconName::EllipsisVertical,
            px(13.0),
            if is_open {
                tokens.text_primary
            } else {
                tokens.text_secondary
            },
        ))
        .into_any_element()
}

pub fn render_container_overflow_menu(
    ctr: &ContainerSummary,
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let is_running = matches!(ctr.state, ContainerState::Running);
    let run_label = if state.is_active_host_podman() {
        "Copy podman run"
    } else {
        "Copy docker run"
    };

    let cid = ctr.id.clone();
    let cname = ctr.name.clone();
    let id_inspect = cid.clone();
    let id_restart = cid.clone();
    let id_shell = cid.clone();
    let name_shell = cname.clone();
    let id_logs = cid.clone();
    let name_logs = cname.clone();
    let id_copy_run = cid.clone();
    let name_copy_run = cname.clone();
    let id_copy_id = cid.clone();
    let id_remove = cid;
    let name_remove = cname;

    div()
        .id(format!("ctr-menu-{}", ctr.id.as_str()))
        .test_support()
        .occlude()
        .absolute()
        .top(px(32.0))
        .right(px(0.0))
        .w(px(196.0))
        .p(px(4.0))
        .rounded(tokens.radius_card)
        .bg(tokens.bg_elevated)
        .border_1()
        .border_color(tokens.line_strong)
        .shadow_lg()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(menu_row(
            format!("ctr-menu-inspect-{}", ctr.id.as_str()),
            IconName::Box,
            "Inspect Container",
            tokens.text_primary,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.state.update(cx, |s, _| s.container_menu_open = None);
                this.trigger_container_inspect(id_inspect.clone(), cx);
            }),
            cx,
        ))
        .when(is_running, |menu| {
            menu.child(menu_row(
                format!("ctr-menu-restart-{}", ctr.id.as_str()),
                IconName::RotateCw,
                "Restart",
                tokens.text_primary,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.state.update(cx, |s, _| s.container_menu_open = None);
                    this.trigger_containers_action(
                        vec![id_restart.clone()],
                        ContainerBulkAction::Restart,
                        cx,
                    );
                }),
                cx,
            ))
        })
        .child(menu_row(
            format!("ctr-menu-shell-{}", ctr.id.as_str()),
            IconName::Terminal,
            "Open Interactive Shell",
            tokens.text_primary,
            cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.state.update(cx, |s, _| s.container_menu_open = None);
                this.trigger_open_container_shell(
                    id_shell.clone(),
                    name_shell.clone(),
                    is_running,
                    window,
                    cx,
                );
            }),
            cx,
        ))
        .child(menu_row(
            format!("ctr-menu-logs-{}", ctr.id.as_str()),
            IconName::ScrollText,
            "View Logs",
            tokens.text_primary,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.state.update(cx, |s, _| s.container_menu_open = None);
                this.trigger_container_logs(id_logs.clone(), name_logs.clone(), cx);
            }),
            cx,
        ))
        .child(
            div()
                .my(px(2.0))
                .h(px(1.0))
                .w_full()
                .bg(tokens.line_hairline),
        )
        .child(menu_row(
            format!("ctr-menu-copy-run-{}", ctr.id.as_str()),
            IconName::Copy,
            run_label,
            tokens.text_secondary,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                let cmd = this
                    .state
                    .read(cx)
                    .reconstruct_cli_for_container(&id_copy_run);
                cx.write_to_clipboard(ClipboardItem::new_string(cmd));
                this.state.update(cx, |s, _| {
                    s.container_menu_open = None;
                    s.push_notification(
                        NotificationSeverity::Info,
                        format!("Copied CLI command for {name_copy_run}"),
                        "",
                    );
                });
                cx.notify();
            }),
            cx,
        ))
        .child(menu_row(
            format!("ctr-menu-copy-id-{}", ctr.id.as_str()),
            IconName::Copy,
            "Copy Container ID",
            tokens.text_secondary,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                cx.write_to_clipboard(ClipboardItem::new_string(id_copy_id.as_str().to_string()));
                this.state.update(cx, |s, _| {
                    s.container_menu_open = None;
                    s.push_notification(
                        NotificationSeverity::Info,
                        "Copied Container ID",
                        id_copy_id.as_str(),
                    );
                });
                cx.notify();
            }),
            cx,
        ))
        .child(
            div()
                .my(px(2.0))
                .h(px(1.0))
                .w_full()
                .bg(tokens.line_hairline),
        )
        .child(menu_row(
            format!("ctr-menu-rm-{}", ctr.id.as_str()),
            IconName::Trash,
            "Remove...",
            tokens.status_rose,
            cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.state.update(cx, |s, _| {
                    s.container_menu_open = None;
                    s.pending_confirm = Some(ConfirmActionKind::RemoveContainer {
                        id: id_remove.clone(),
                        name: name_remove.clone(),
                    });
                    s.active_overlay = ActiveOverlay::ConfirmAction;
                });
                cx.notify();
            }),
            cx,
        ))
        .into_any_element()
}

fn menu_row(
    id: impl Into<ElementId>,
    icon: IconName,
    label: &str,
    fg: gpui_kit::Hsla,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    cx: &gpui_kit::App,
) -> AnyElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(28.0))
        .px(px(8.0))
        .rounded(tokens.radius_control)
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(12.0))
        .text_color(fg)
        .cursor_pointer()
        .hover(|s| s.bg(tokens.bg_hover))
        .on_click(on_click)
        .child(lucide_icon(icon, px(13.0), fg))
        .child(label.to_string())
        .into_any_element()
}
