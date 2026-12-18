use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

use crate::components::{BadgeTone, PaneButton, SectionCard, StatusBadge};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

pub fn render_from_cli(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            SectionCard::new("Import docker run / podman run Command")
                .header_right(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            PaneButton::new("cli-preset-redis", "Sample Redis CLI")
                                .ghost()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.parse_cli_import(
                                            "podman run -d --name cache --restart unless-stopped -p 127.0.0.1:6379:6379 -v redis-data:/data redis:7-alpine",
                                        );
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("cli-convert-btn", "Convert to Compose")
                                .secondary()
                                .compact_height()
                                .icon(IconName::FileCode)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let current = this.state.read(cx).cli_import_input.clone();
                                    this.state.update(cx, |s, _| s.parse_cli_import(&current));
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("cli-to-builder-btn", "Open in Builder")
                                .primary()
                                .compact_height()
                                .icon(IconName::Play)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.import_cli_into_builder());
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .p(px(10.0))
                        .rounded(tokens.radius_control)
                        .bg(tokens.bg_inset)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .text_size(px(12.0))
                        .font_family("JetBrainsMono Nerd Font")
                        .text_color(tokens.text_primary)
                        .child(state.cli_import_input.clone()),
                )
                .when_some(state.cli_import_error.as_ref(), |card, err| {
                    card.child(StatusBadge::new(err.clone(), BadgeTone::Rose))
                })
                .child(
                    div()
                        .p(px(12.0))
                        .rounded(tokens.radius_control)
                        .bg(tokens.bg_inset)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .child("Generated compose.yaml"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_family("JetBrainsMono Nerd Font")
                                .text_color(tokens.text_secondary)
                                .child(if state.cli_import_compose_preview.is_empty() {
                                    "Click 'Convert to Compose' to generate YAML".to_string()
                                } else {
                                    state.cli_import_compose_preview.clone()
                                }),
                        ),
                ),
        )
        .into_any_element()
}
