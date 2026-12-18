use gpui_kit::assets::IconName;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};
use podpane_engine::{MAX_ZIP_BYTES, MAX_ZIP_FILES, StaticRuntime, validate_zip_entry_path};

use crate::components::{BadgeTone, PaneButton, SectionCard, StatusBadge};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

pub fn render_build_zip(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let sample_valid = validate_zip_entry_path("dist/index.html").is_ok();
    let sample_traversal_blocked = validate_zip_entry_path("../../etc/passwd").is_err();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            SectionCard::new("Static Web Archive Containerizer (ZIP → Image)")
                .header_right(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            PaneButton::new("zip-runtime-nginx", "Nginx Alpine")
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.update_zip_preview(
                                            StaticRuntime::NginxAlpine,
                                            s.zip_app_port,
                                            s.zip_spa_fallback,
                                        );
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("zip-runtime-caddy", "Caddy Alpine")
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.update_zip_preview(
                                            StaticRuntime::CaddyAlpine,
                                            s.zip_app_port,
                                            s.zip_spa_fallback,
                                        );
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("zip-spa-toggle", "Toggle SPA Fallback")
                                .primary()
                                .compact_height()
                                .icon(IconName::FileCode)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.update_zip_preview(
                                            s.zip_runtime,
                                            s.zip_app_port,
                                            !s.zip_spa_fallback,
                                        );
                                    });
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(StatusBadge::new(
                            format!(
                                "Max {} MB / {} files",
                                MAX_ZIP_BYTES / (1024 * 1024),
                                MAX_ZIP_FILES
                            ),
                            BadgeTone::Accent,
                        ))
                        .child(StatusBadge::new(
                            if sample_valid && sample_traversal_blocked {
                                "Zip-Slip Path Traversal Guard: Active"
                            } else {
                                "Guard Inactive"
                            },
                            BadgeTone::Green,
                        )),
                )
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
                                .child("Generated Dockerfile Preview"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font_family("JetBrainsMono Nerd Font")
                                .text_color(tokens.text_secondary)
                                .child(state.zip_dockerfile_preview.clone()),
                        ),
                ),
        )
        .into_any_element()
}
