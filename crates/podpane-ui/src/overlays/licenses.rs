use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::components::{BadgeTone, IconButton, PaneButton, StatusBadge};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

const THIRD_PARTY_LICENSES: &str =
    include_str!("../../../../assets/licenses/THIRD_PARTY_LICENSES.txt");

pub fn render_licenses_modal(
    _state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(620.0))
                .id("licenses-modal")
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
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(tokens.text_primary)
                                        .child("Third-Party Open-Source Licenses"),
                                )
                                .child(StatusBadge::new(
                                    "GPL-3.0 + Dependencies",
                                    BadgeTone::Accent,
                                )),
                        )
                        .child(IconButton::new("close-licenses", IconName::X).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| s.close_overlay());
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    div()
                        .id("licenses-scroll-body")
                        .h(px(360.0))
                        .overflow_y_scrollbar()
                        .px(px(18.0))
                        .py(px(14.0))
                        .bg(tokens.bg_inset)
                        .text_size(px(11.0))
                        .font_family("JetBrainsMono Nerd Font")
                        .text_color(tokens.text_secondary)
                        .child(THIRD_PARTY_LICENSES),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(12.0))
                        .border_t_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(tokens.text_muted)
                                .child("Generated from verified Cargo.lock dependency metadata"),
                        )
                        .child(
                            PaneButton::new("licenses-done-btn", "Close")
                                .secondary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
}
