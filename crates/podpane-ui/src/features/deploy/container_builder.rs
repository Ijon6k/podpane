use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};

use crate::components::{BadgeTone, PaneButton, SectionCard, StatusBadge};
use crate::state::{AppState, ContainerBuilderMode};
use crate::theme::PodpaneThemeExt;

pub fn render_container_builder(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let is_form = state.container_builder_mode == ContainerBuilderMode::Form;

    let raw_cmd = format!(
        "docker run -d --name {} -p {} -e {} -v {} --network {} --restart {} {}",
        state.builder_name,
        state.builder_ports,
        state.builder_env.replace('\n', " -e "),
        state.builder_volumes.replace('\n', " -v "),
        state.builder_network,
        state.builder_restart,
        state.builder_image
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            SectionCard::new("Custom Container Builder")
                .header_right(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(mode_pill(
                            "builder-mode-form",
                            "Form Mode",
                            is_form,
                            ContainerBuilderMode::Form,
                            cx,
                        ))
                        .child(mode_pill(
                            "builder-mode-raw",
                            "Raw CLI",
                            !is_form,
                            ContainerBuilderMode::Raw,
                            cx,
                        ))
                        .child(
                            PaneButton::new("builder-create-btn", "Create & Start")
                                .primary()
                                .compact_height()
                                .icon(IconName::Play)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.create_builder_container());
                                    cx.notify();
                                })),
                        ),
                )
                .child(if is_form {
                    div()
                        .grid()
                        .grid_cols(2)
                        .gap(px(10.0))
                        .child(field_box(cx, "Container Name", &state.builder_name))
                        .child(field_box(cx, "Image", &state.builder_image))
                        .child(field_box(cx, "Published Ports", &state.builder_ports))
                        .child(field_box(
                            cx,
                            "Network & Restart",
                            &format!("{} ({})", state.builder_network, state.builder_restart),
                        ))
                        .child(field_box(cx, "Environment", &state.builder_env))
                        .child(field_box(cx, "Volume Mounts", &state.builder_volumes))
                        .into_any_element()
                } else {
                    div()
                        .p(px(12.0))
                        .rounded(tokens.radius_control)
                        .bg(tokens.bg_inset)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(StatusBadge::new(
                            "Generated Equivalent CLI",
                            BadgeTone::Accent,
                        ))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_family("JetBrainsMono Nerd Font")
                                .text_color(tokens.text_primary)
                                .child(raw_cmd),
                        )
                        .into_any_element()
                }),
        )
        .into_any_element()
}

fn mode_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    mode: ContainerBuilderMode,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(26.0))
        .px(px(10.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_inset
        })
        .border_1()
        .border_color(if active {
            tokens.accent_default
        } else {
            tokens.line_hairline
        })
        .flex()
        .items_center()
        .text_size(px(12.0))
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| {
                s.container_builder_mode = mode;
            });
            cx.notify();
        }))
        .child(label)
}

fn field_box(cx: &gpui_kit::App, label: &str, value: &str) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .p(px(10.0))
        .rounded(tokens.radius_control)
        .bg(tokens.bg_inset)
        .border_1()
        .border_color(tokens.line_hairline)
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(tokens.text_muted)
                .child(label.to_string()),
        )
        .child(
            div()
                .text_size(px(12.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_color(tokens.text_primary)
                .child(value.to_string()),
        )
}
