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

pub fn render_pull_image_modal(
    _state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let image_input = inputs.pull_image_input.clone();
    let platform_input = inputs.pull_platform_input.clone();

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(480.0))
                .id("pull-image-modal")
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
                                .child("Pull Image"),
                        )
                        .child(IconButton::new("close-pull-image", IconName::X).on_click(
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
                                        .child("Image Reference"),
                                )
                                .child(Input::new(&image_input)),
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
                                        .child("Platform (optional)"),
                                )
                                .child(Input::new(&platform_input)),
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
                            PaneButton::new("pull-image-cancel", "Cancel")
                                .secondary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("pull-image-submit", "Pull Image")
                                .primary()
                                .icon(IconName::Download)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let image_ref =
                                        this.pull_image_input.read(cx).value().trim().to_string();
                                    let platform = this
                                        .pull_platform_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_string();
                                    if !image_ref.is_empty() {
                                        let opt_plat = (!platform.is_empty()).then_some(platform);
                                        this.state.update(cx, |s, _| {
                                            s.pull_image_now(image_ref, opt_plat);
                                        });
                                        cx.notify();
                                    }
                                })),
                        ),
                ),
        )
        .into_any_element()
}
