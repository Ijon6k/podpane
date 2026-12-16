use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::components::{IconButton, PaneButton};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::{OverlayInputs, overlay_card_shell};

pub fn render_clone_git_modal(
    _state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let url_input = inputs.git_url_input.clone();
    let branch_input = inputs.git_branch_input.clone();
    let target_input = inputs.git_target_dir_input.clone();

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(480.0))
                .id("clone-git-modal")
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(14.0))
                        .border_b_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .child("Clone Git Repository"),
                        )
                        .child(IconButton::new("close-clone-git", IconName::X).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| s.close_overlay());
                                cx.notify();
                            }),
                        )),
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
                                        .child("Repository URL (HTTPS or SSH)"),
                                )
                                .child(Input::new(&url_input)),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .text_color(tokens.text_secondary)
                                                .child("Branch (optional)"),
                                        )
                                        .child(Input::new(&branch_input)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .text_color(tokens.text_secondary)
                                                .child("Target Directory"),
                                        )
                                        .child(Input::new(&target_input)),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.0))
                                .text_color(tokens.text_muted)
                                .child("All git clone arguments are validated and shell-escaped before SSH execution. Requires Write Lock unlocked."),
                        ),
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
                            PaneButton::new("clone-git-cancel", "Cancel")
                                .secondary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("clone-git-submit", "Clone & Detect Stack")
                                .primary()
                                .icon(IconName::Download)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let url = this.git_url_input.read(cx).value().trim().to_string();
                                    let branch =
                                        this.git_branch_input.read(cx).value().trim().to_string();
                                    let target = this
                                        .git_target_dir_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_string();
                                    let final_url = if url.is_empty() {
                                        "https://github.com/podpane/example-stack.git".to_string()
                                    } else {
                                        url
                                    };
                                    let final_target = if target.is_empty() {
                                        "/srv/stacks/cloned-stack".to_string()
                                    } else {
                                        target
                                    };
                                    this.state.update(cx, |s, _| {
                                        s.clone_git_stack(
                                            &final_url,
                                            if branch.is_empty() {
                                                None
                                            } else {
                                                Some(branch.as_str())
                                            },
                                            &final_target,
                                        );
                                    });
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
}
