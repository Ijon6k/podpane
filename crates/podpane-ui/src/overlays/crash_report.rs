use crate::components::{BadgeTone, IconButton, PaneButton, StatusBadge};
use crate::icons::lucide_icon;
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;
use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use super::{open_url_or_copy, overlay_card_shell, reveal_dir_or_copy};

pub fn render_crash_report_modal(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let pending = state.pending_crash.clone();
    let file_name = pending
        .as_ref()
        .map_or_else(|| "crash-report.log".to_string(), |c| c.file_name.clone());
    let summary_lines = pending.as_ref().map_or_else(
        || "panic: unexpected runtime termination".to_string(),
        |c| {
            format!(
                "panic: {}\nat: {}\npodpane {} · {} ({})",
                c.report.panic_summary,
                c.report.location,
                c.report.app_version,
                c.report.os,
                c.report.arch
            )
        },
    );
    let logs_dir = pending
        .as_ref()
        .and_then(|c| c.file_path.parent().map(std::path::Path::to_path_buf));

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(480.0))
                .id("crash-report-modal")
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
                                .child(lucide_icon(
                                    IconName::TriangleAlert,
                                    px(16.0),
                                    tokens.status_amber,
                                ))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(tokens.text_primary)
                                        .child("Podpane closed unexpectedly"),
                                ),
                        )
                        .child(IconButton::new("close-crash-report", IconName::X).on_click(
                            cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| s.dismiss_crash_report());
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
                                .text_size(px(13.0))
                                .text_color(tokens.text_secondary)
                                .child("A local crash log was saved when the previous session exited."),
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
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_family("JetBrainsMono Nerd Font")
                                                .text_color(tokens.text_primary)
                                                .child(file_name),
                                        )
                                        .child(StatusBadge::new("Sanitized", BadgeTone::Green)),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_color(tokens.text_secondary)
                                        .child(summary_lines),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(lucide_icon(IconName::Lock, px(13.0), tokens.status_green))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(tokens.text_muted)
                                        .child("Nothing is uploaded automatically. Hosts and secrets are stripped."),
                                ),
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
                        .justify_between()
                        .child(
                            PaneButton::new("crash-open-log-btn", "Open Log Folder")
                                .ghost()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(dir) = &logs_dir {
                                        reveal_dir_or_copy(
                                            dir,
                                            "Opened local logs directory",
                                            &this.state,
                                            cx,
                                        );
                                    } else {
                                        this.state.update(cx, |s, _| {
                                            s.status_notice = Some(
                                                "Unable to determine crash log folder".to_string(),
                                            );
                                        });
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    PaneButton::new("crash-dismiss-btn", "Dismiss")
                                        .secondary()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| s.dismiss_crash_report());
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    PaneButton::new("crash-report-github-btn", "Report on GitHub")
                                        .primary()
                                        .icon(IconName::ExternalLink)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| s.dismiss_crash_report());
                                            open_url_or_copy(
                                                "https://github.com/ijon6k/podpane/issues/new",
                                                "Opened GitHub crash issue form",
                                                &this.state,
                                                cx,
                                            );
                                            cx.notify();
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}
