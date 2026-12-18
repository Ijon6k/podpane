use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::HostTransport;
use podpane_engine::posix_join;

use crate::components::{BadgeTone, IconButton, PaneButton, StatusBadge};
use crate::state::{AppState, ComposeStackTemplate};
use crate::theme::PodpaneThemeExt;

use super::{OverlayInputs, overlay_card_shell};

pub fn render_new_compose_stack_modal(
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let name_input = inputs.new_stack_name_input.clone();
    let parent_input = inputs.new_stack_parent_input.clone();

    let host_badge = match state.active_host() {
        Some(h) => match &h.transport {
            HostTransport::WslDistro { distro_name, .. } => {
                format!("WSL2 ext4 · {distro_name}")
            }
            HostTransport::RemoteSsh { hostname, .. } => format!("SSH · {hostname}"),
            HostTransport::LocalUnixSocket { .. } | HostTransport::WindowsNamedPipe { .. } => {
                format!("Local · {}", h.label)
            }
        },
        None => "Local Workspace".to_string(),
    };

    let raw_name = name_input.read(cx).value().trim().to_string();
    let preview_name = if raw_name.is_empty() {
        "my-stack".to_string()
    } else {
        raw_name
    };
    let raw_parent = parent_input.read(cx).value().trim().to_string();
    let preview_parent = if raw_parent.is_empty() {
        "~/stacks".to_string()
    } else {
        raw_parent
    };
    let full_preview = posix_join(&preview_parent, &preview_name);
    let scaffold = state.new_stack_template.scaffold_files(&preview_name);
    let file_names: Vec<String> = scaffold.into_iter().map(|(f, _)| f).collect();

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(540.0))
                .id("new-compose-stack-modal")
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(13.0))
                        .border_b_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(tokens.text_primary)
                                        .child("New Compose Stack"),
                                )
                                .child(StatusBadge::new(host_badge, BadgeTone::Accent)),
                        )
                        .child(
                            IconButton::new("close-new-compose-stack", IconName::X).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(tokens.text_secondary)
                                        .child("Stack Directory Name"),
                                )
                                .child(Input::new(&name_input)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(tokens.text_secondary)
                                        .child("Parent Host Directory"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .child(Input::new(&parent_input)),
                                        )
                                        .child(
                                            PaneButton::new(
                                                "new-stack-browse-parent-btn",
                                                "Browse...",
                                            )
                                            .secondary()
                                            .compact_height()
                                            .icon(IconName::FolderOpen)
                                            .on_click(
                                                cx.listener(|this, _, window, cx| {
                                                    let start_dir = this
                                                        .new_stack_parent_input
                                                        .read(cx)
                                                        .value()
                                                        .trim()
                                                        .to_string();
                                                    this.state.update(cx, |s, _| {
                                                    s.host_browser_pick_parent_for_new_stack = true;
                                                });
                                                    let initial = if start_dir.is_empty()
                                                        || start_dir == "~/stacks"
                                                    {
                                                        Some("~".to_string())
                                                    } else {
                                                        Some(start_dir)
                                                    };
                                                    this.trigger_browse_host_dir(
                                                        initial, window, cx,
                                                    );
                                                }),
                                            ),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(tokens.text_secondary)
                                        .child("Starter Template"),
                                )
                                .child(div().grid().grid_cols(2).gap(px(8.0)).children(
                                    ComposeStackTemplate::ALL.into_iter().enumerate().map(
                                        |(idx, tpl)| {
                                            let selected = state.new_stack_template == tpl;
                                            div()
                                                .id(("new-stack-tpl", idx))
                                                .test_support()
                                                .px(px(10.0))
                                                .py(px(8.0))
                                                .rounded(tokens.radius_control)
                                                .bg(if selected {
                                                    tokens.bg_selected
                                                } else {
                                                    tokens.bg_inset
                                                })
                                                .border_1()
                                                .border_color(if selected {
                                                    tokens.accent_default
                                                } else {
                                                    tokens.line_hairline
                                                })
                                                .cursor_pointer()
                                                .hover(|s| {
                                                    if selected { s } else { s.bg(tokens.bg_hover) }
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.state.update(cx, |s, _| {
                                                        s.new_stack_template = tpl;
                                                    });
                                                    cx.notify();
                                                }))
                                                .flex()
                                                .flex_col()
                                                .gap(px(2.0))
                                                .child(
                                                    div()
                                                        .text_size(px(12.0))
                                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                        .text_color(tokens.text_primary)
                                                        .child(tpl.label()),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(tokens.text_muted)
                                                        .child(tpl.subtitle()),
                                                )
                                        },
                                    ),
                                )),
                        )
                        .child(
                            div()
                                .px(px(12.0))
                                .py(px(9.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_inset)
                                .border_1()
                                .border_color(tokens.line_hairline)
                                .flex()
                                .flex_col()
                                .gap(px(3.0))
                                .child(
                                    div()
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_size(px(11.0))
                                        .text_color(tokens.accent_fg)
                                        .child(full_preview),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .text_color(tokens.text_muted)
                                        .child(format!("Scaffolds: {}", file_names.join(" · "))),
                                ),
                        )
                        .when_some(state.new_stack_error.as_ref(), |col, err| {
                            col.child(
                                div()
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.status_rose_soft)
                                    .border_1()
                                    .border_color(tokens.status_rose)
                                    .text_size(px(12.0))
                                    .text_color(tokens.status_rose)
                                    .child(err.clone()),
                            )
                        }),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(12.0))
                        .border_t_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            PaneButton::new("new-stack-cancel-btn", "Cancel")
                                .secondary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("new-stack-create-btn", "Create Stack Workspace")
                                .primary()
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.trigger_create_new_stack(window, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}
