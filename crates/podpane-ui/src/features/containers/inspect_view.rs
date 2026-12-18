use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::{ContainerInspect, ContainerState, WritableDiffKind};

use crate::components::{PaneButton, SectionCard};
use crate::shell::ContainerBulkAction;
use crate::state::{AppState, ContainerInspectTab};
use crate::theme::PodpaneThemeExt;

pub fn render_container_inspect(
    state: &AppState,
    inspect: &ContainerInspect,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let cid = inspect.summary.id.clone();
    let is_running = matches!(inspect.summary.state, ContainerState::Running);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            PaneButton::new("ctr-back-btn", "Containers")
                                .secondary()
                                .compact_height()
                                .icon(IconName::ArrowLeft)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.inspected_container = None);
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .child(inspect.summary.name.clone()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            PaneButton::new(
                                "ctr-insp-toggle",
                                if is_running { "Stop" } else { "Start" },
                            )
                            .secondary()
                            .compact_height()
                            .on_click(cx.listener({
                                let id = cid.clone();
                                move |this, _, _, cx| {
                                    let action = if is_running {
                                        ContainerBulkAction::Stop
                                    } else {
                                        ContainerBulkAction::Start
                                    };
                                    this.trigger_containers_action(vec![id.clone()], action, cx);
                                }
                            })),
                        )
                        .child(
                            PaneButton::new("ctr-insp-shell", "Shell")
                                .secondary()
                                .compact_height()
                                .icon(IconName::Terminal)
                                .on_click(cx.listener({
                                    let id = cid.clone();
                                    let name = inspect.summary.name.clone();
                                    move |this, _, window, cx| {
                                        this.trigger_open_container_shell(
                                            id.clone(),
                                            name.clone(),
                                            is_running,
                                            window,
                                            cx,
                                        );
                                    }
                                })),
                        )
                        .child(
                            PaneButton::new("ctr-insp-copy-run", "Copy run")
                                .secondary()
                                .compact_height()
                                .icon(IconName::Copy)
                                .on_click(cx.listener({
                                    let id = cid;
                                    move |this, _, _, cx| {
                                        let cmd =
                                            this.state.read(cx).reconstruct_cli_for_container(&id);
                                        cx.write_to_clipboard(ClipboardItem::new_string(cmd));
                                    }
                                })),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(6.0))
                .child(inspect_tab_btn(
                    "ctr-tab-overview",
                    "Overview",
                    state.inspected_container_tab == ContainerInspectTab::Overview,
                    ContainerInspectTab::Overview,
                    cx,
                ))
                .child(inspect_tab_btn(
                    "ctr-tab-mounts",
                    "Mounts",
                    state.inspected_container_tab == ContainerInspectTab::Mounts,
                    ContainerInspectTab::Mounts,
                    cx,
                ))
                .child(inspect_tab_btn(
                    "ctr-tab-env",
                    "Env",
                    state.inspected_container_tab == ContainerInspectTab::Env,
                    ContainerInspectTab::Env,
                    cx,
                ))
                .child(inspect_tab_btn(
                    "ctr-tab-diff",
                    "Writable Diff",
                    state.inspected_container_tab == ContainerInspectTab::WritableDiff,
                    ContainerInspectTab::WritableDiff,
                    cx,
                )),
        )
        .child(
            SectionCard::new("Container Details").child(match state.inspected_container_tab {
                ContainerInspectTab::Overview => div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .font_family("JetBrainsMono Nerd Font")
                    .text_size(px(12.0))
                    .child(format!("ID: {}", inspect.summary.id.as_str()))
                    .child(format!("Image: {}", inspect.summary.image))
                    .child(format!("WorkingDir: {}", inspect.working_dir))
                    .child(format!("RestartPolicy: {}", inspect.restart_policy))
                    .child(format!("Command: {:?}", inspect.command))
                    .into_any_element(),
                ContainerInspectTab::Mounts => div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(inspect.mounts.iter().map(|m| {
                        div()
                            .font_family("JetBrainsMono Nerd Font")
                            .text_size(px(12.0))
                            .child(format!("{} -> {} ({})", m.source, m.destination, m.mode))
                    }))
                    .into_any_element(),
                ContainerInspectTab::Env => div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .children(inspect.env.iter().map(|(k, v)| {
                        div()
                            .font_family("JetBrainsMono Nerd Font")
                            .text_size(px(12.0))
                            .child(format!("{k}={v}"))
                    }))
                    .into_any_element(),
                ContainerInspectTab::WritableDiff => div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .children(state.inspected_container_diff.iter().map(|entry| {
                        let (badge, color) = match entry.kind {
                            WritableDiffKind::Added => ("A", tokens.status_green),
                            WritableDiffKind::Modified => ("C", tokens.status_amber),
                            WritableDiffKind::Deleted => ("D", tokens.status_rose),
                        };
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .font_family("JetBrainsMono Nerd Font")
                            .text_size(px(12.0))
                            .child(div().text_color(color).child(badge))
                            .child(
                                div()
                                    .text_color(tokens.text_secondary)
                                    .child(entry.path.clone()),
                            )
                    }))
                    .into_any_element(),
            }),
        )
        .into_any_element()
}

fn inspect_tab_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    tab: ContainerInspectTab,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .px(px(10.0))
        .py(px(5.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_control
        })
        .border_1()
        .border_color(if active {
            tokens.line_strong
        } else {
            tokens.line_hairline
        })
        .text_size(px(12.0))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state
                .update(cx, |s, _| s.inspected_container_tab = tab);
            cx.notify();
        }))
        .child(label)
}
