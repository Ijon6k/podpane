use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::components::{IconButton, KeyCap, PaneButton};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+K", "Open Command Palette"),
    ("Ctrl+,", "Open Settings"),
    ("Ctrl+Shift+T", "Cycle Built-in Theme"),
    ("Ctrl+B", "Toggle Navigation Sidebar"),
    ("Ctrl+`", "Toggle Inspector & Terminal Drawer"),
    ("Escape", "Close Active Modal or Popover"),
];

pub fn render_shortcuts_modal(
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
            overlay_card_shell(cx, px(440.0))
                .id("shortcuts-modal")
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
                                .child("Keyboard Shortcuts"),
                        )
                        .child(IconButton::new("close-shortcuts", IconName::X).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| s.close_overlay());
                                cx.notify();
                            }),
                        )),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(14.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .children(SHORTCUTS.iter().map(|(keys, desc)| {
                            div()
                                .py(px(4.0))
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(tokens.text_secondary)
                                        .child(*desc),
                                )
                                .child(KeyCap::new(*keys))
                        })),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(12.0))
                        .border_t_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .justify_end()
                        .child(
                            PaneButton::new("shortcuts-done-btn", "Close")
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
