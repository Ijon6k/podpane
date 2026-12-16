use gpui_kit::assets::IconName;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

use crate::components::{PaneButton, SectionCard};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::setting_toggle_row;

pub fn render_system(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let sys = &state.settings.system;

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            SectionCard::new("Telemetry & Resource Retention")
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(tokens.text_secondary)
                                .child(format!(
                                    "Polling Cadence: {}s · Log Retention: {} days",
                                    sys.telemetry_interval_secs, sys.log_retention_days
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(
                                    PaneButton::new("sys-poll-cycle", "Cycle Poll Rate")
                                        .secondary()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.settings.system.telemetry_interval_secs =
                                                    match s.settings.system.telemetry_interval_secs
                                                    {
                                                        1 => 2,
                                                        2 => 5,
                                                        _ => 1,
                                                    };
                                                s.persist_settings();
                                            });
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    PaneButton::new("sys-retention-cycle", "Cycle Retention")
                                        .secondary()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.settings.system.log_retention_days =
                                                    match s.settings.system.log_retention_days {
                                                        7 => 14,
                                                        14 => 30,
                                                        _ => 7,
                                                    };
                                                s.persist_settings();
                                            });
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .child(setting_toggle_row(
                    "sys-toggle-pause-unfocused",
                    "Pause telemetry when minimized/unfocused",
                    "Stops periodic stats polling when the desktop window is inactive.",
                    sys.pause_when_unfocused,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.system.pause_when_unfocused =
                                !s.settings.system.pause_when_unfocused;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                ))
                .child(setting_toggle_row(
                    "sys-toggle-reduced-motion",
                    "Prefer Reduced Motion",
                    "Disable transition animations across drawers and modals.",
                    sys.reduced_motion,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.system.reduced_motion = !s.settings.system.reduced_motion;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                ))
                .child(
                    div().pt(px(4.0)).flex().justify_end().child(
                        PaneButton::new("sys-clear-cache-btn", "Clear Image Update Cache")
                            .danger()
                            .compact_height()
                            .icon(IconName::Trash)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| s.clear_metadata_cache());
                                cx.notify();
                            })),
                    ),
                ),
        )
        .into_any_element()
}
