use gpui_kit::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

use crate::components::{PaneButton, SectionCard};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::setting_toggle_row;

pub fn render_terminal_logs(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let term = &state.settings.terminal;

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            SectionCard::new("Embedded Terminal & Log Stream")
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
                                    "Shell Fallback Chain: {}",
                                    term.shell_fallback_chain.join(" -> ")
                                )),
                        )
                        .child(
                            PaneButton::new("term-shell-cycle", "Toggle Fish Priority")
                                .ghost()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        if s.settings
                                            .terminal
                                            .shell_fallback_chain
                                            .first()
                                            .map(String::as_str)
                                            == Some("/bin/fish")
                                        {
                                            s.settings.terminal.shell_fallback_chain = vec![
                                                "/bin/bash".to_string(),
                                                "/bin/sh".to_string(),
                                                "/bin/ash".to_string(),
                                            ];
                                        } else {
                                            s.settings.terminal.shell_fallback_chain = vec![
                                                "/bin/fish".to_string(),
                                                "/bin/bash".to_string(),
                                                "/bin/sh".to_string(),
                                            ];
                                        }
                                        s.persist_settings();
                                    });
                                    cx.notify();
                                })),
                        ),
                )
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
                                    "Scrollback: {} lines · Font Size: {}px (JetBrains Mono)",
                                    term.scrollback_lines, term.font_size_px
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(
                                    PaneButton::new("term-scrollback-cycle", "Cycle Scrollback")
                                        .secondary()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.settings.terminal.scrollback_lines =
                                                    match s.settings.terminal.scrollback_lines {
                                                        1000 => 5000,
                                                        5000 => 20_000,
                                                        _ => 1000,
                                                    };
                                                s.persist_settings();
                                            });
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    PaneButton::new("term-fontsize-cycle", "Cycle Font Size")
                                        .secondary()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.settings.terminal.font_size_px =
                                                    match s.settings.terminal.font_size_px {
                                                        11 => 12,
                                                        12 => 13,
                                                        _ => 11,
                                                    };
                                                s.persist_settings();
                                            });
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .child(setting_toggle_row(
                    "term-toggle-timestamps",
                    "Show ISO timestamps in log viewer",
                    "Prefix container and journald log lines with localized timestamps.",
                    term.show_log_timestamps,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.terminal.show_log_timestamps =
                                !s.settings.terminal.show_log_timestamps;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                ))
                .child(setting_toggle_row(
                    "term-toggle-softwrap",
                    "Soft-wrap long log lines",
                    "Wrap long JSON or stack trace entries within the viewport width.",
                    term.soft_wrap_logs,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.terminal.soft_wrap_logs =
                                !s.settings.terminal.soft_wrap_logs;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                )),
        )
        .into_any_element()
}
