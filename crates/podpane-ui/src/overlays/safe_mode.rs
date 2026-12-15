use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::components::PaneButton;
use crate::icons::lucide_icon;
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

pub fn render_safe_mode_unlock(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let host_name = state
        .active_host()
        .map_or("this host", |h| h.label.as_str())
        .to_string();

    div()
        .absolute()
        .inset_0()
        .pt(px(86.0))
        .pr(px(110.0))
        .flex()
        .items_start()
        .justify_end()
        .child(
            overlay_card_shell(cx, px(300.0))
                .id("safe-mode-unlock-popover")
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(14.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(lucide_icon(
                                    IconName::ShieldAlert,
                                    px(16.0),
                                    tokens.status_amber,
                                ))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(tokens.text_primary)
                                        .child("Unlock Safe Mode"),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .line_height(px(16.0))
                                .text_color(tokens.text_secondary)
                                .child(format!(
                                    "Allow stop, restart, remove, and prune actions on {host_name} for this session."
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    PaneButton::new("safe-mode-cancel-btn", "Cancel")
                                        .secondary()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| s.close_overlay());
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    PaneButton::new("safe-mode-confirm-unlock-btn", "Unlock")
                                        .danger()
                                        .icon(IconName::LockOpen)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| s.unlock_safe_mode());
                                            cx.notify();
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}
