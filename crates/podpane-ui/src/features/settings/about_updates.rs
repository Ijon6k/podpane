use gpui_kit::assets::IconName;
use gpui_kit::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};
use podpane_core::settings::ReleaseChannel;

use crate::components::{BadgeTone, PaneButton, SectionCard, StatusBadge};
use crate::icons::lucide_icon;
use crate::overlays::{open_url_or_copy, reveal_dir_or_copy};
use crate::state::{ActiveOverlay, AppState};
use crate::theme::PodpaneThemeExt;

use super::setting_toggle_row;

pub fn render_about_updates(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let updates = &state.settings.updates;
    let channel_label = match updates.channel {
        ReleaseChannel::Stable => "Stable",
        ReleaseChannel::Beta => "Beta",
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            SectionCard::new("Podpane Desktop & Updates")
                .header_right(StatusBadge::new(
                    format!("v{}", podpane_core::APP_VERSION),
                    BadgeTone::Accent,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_size(px(13.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(tokens.text_primary)
                                        .child(state.update_check_status.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(tokens.text_muted)
                                        .child(format!(
                                            "Native Rust + GPUI client · Channel: {channel_label}"
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    PaneButton::new(
                                        "about-channel-btn",
                                        format!("Channel: {channel_label}"),
                                    )
                                    .secondary()
                                    .compact_height()
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.settings.updates.channel = match s
                                                    .settings
                                                    .updates
                                                    .channel
                                                {
                                                    ReleaseChannel::Stable => ReleaseChannel::Beta,
                                                    ReleaseChannel::Beta => ReleaseChannel::Stable,
                                                };
                                                s.persist_settings();
                                            });
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    PaneButton::new(
                                        "settings-check-updates-btn",
                                        if state.update_checking {
                                            "Checking..."
                                        } else {
                                            "Check for Updates"
                                        },
                                    )
                                    .primary()
                                    .compact_height()
                                    .disabled(state.update_checking)
                                    .icon(IconName::RotateCw)
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.trigger_update_check(cx);
                                        },
                                    )),
                                )
                                .children(state.latest_release_url.clone().map(|url| {
                                    PaneButton::new("about-download-update-btn", "Download Update")
                                        .secondary()
                                        .compact_height()
                                        .icon(IconName::Download)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            open_url_or_copy(
                                                &url,
                                                "Opened release download page",
                                                &this.state,
                                                cx,
                                            );
                                            cx.notify();
                                        }))
                                })),
                        ),
                )
                .child(setting_toggle_row(
                    "about-auto-updates-toggle",
                    "Auto-check updates on startup",
                    "Disabled by default for zero background network traffic unless opted in.",
                    updates.auto_check_updates,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.updates.auto_check_updates =
                                !s.settings.updates.auto_check_updates;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                )),
        )
        .child(
            SectionCard::new("Open Source & Community")
                .header_right(StatusBadge::new("GPL-3.0", BadgeTone::Green))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(lucide_icon(
                                    IconName::Globe,
                                    px(15.0),
                                    tokens.text_secondary,
                                ))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_color(tokens.text_primary)
                                        .child("github.com/ijon6k/podpane"),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(
                                    PaneButton::new("about-report-issue-btn", "Report Issue")
                                        .secondary()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            open_url_or_copy(
                                                "https://github.com/ijon6k/podpane/issues/new",
                                                "Opened GitHub issue page",
                                                &this.state,
                                                cx,
                                            );
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    PaneButton::new("about-star-github-btn", "Star on GitHub")
                                        .ghost()
                                        .compact_height()
                                        .icon(IconName::ExternalLink)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            open_url_or_copy(
                                                "https://github.com/ijon6k/podpane",
                                                "Opened Podpane repository",
                                                &this.state,
                                                cx,
                                            );
                                            cx.notify();
                                        })),
                                ),
                        ),
                ),
        )
        .child(
            SectionCard::new("Diagnostics & Support")
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .child(
                            PaneButton::new("settings-copy-sysinfo-btn", "Copy System Info")
                                .secondary()
                                .compact_height()
                                .icon(IconName::Copy)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let text = this.state.read(cx).sanitized_system_info();
                                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                        text,
                                    ));
                                    this.state.update(cx, |s, _| {
                                        s.status_notice = Some(
                                            "Copied sanitized system info to clipboard".to_string(),
                                        );
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("settings-open-logs-btn", "Open Logs Folder")
                                .secondary()
                                .compact_height()
                                .icon(IconName::FolderOpen)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let logs_dir = this
                                        .state
                                        .read(cx)
                                        .app_paths
                                        .as_ref()
                                        .map(|p| p.logs_dir.clone());
                                    if let Some(dir) = logs_dir {
                                        reveal_dir_or_copy(
                                            &dir,
                                            "Opened local logs folder",
                                            &this.state,
                                            cx,
                                        );
                                    } else {
                                        this.state.update(cx, |s, _| {
                                            s.status_notice = Some(
                                                "Unable to locate logs directory on this platform"
                                                    .to_string(),
                                            );
                                        });
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("settings-open-config-btn", "Open Config Folder")
                                .secondary()
                                .compact_height()
                                .icon(IconName::FolderOpen)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let config_dir = this
                                        .state
                                        .read(cx)
                                        .app_paths
                                        .as_ref()
                                        .map(|p| p.config_dir.clone());
                                    if let Some(dir) = config_dir {
                                        reveal_dir_or_copy(
                                            &dir,
                                            "Opened local config folder",
                                            &this.state,
                                            cx,
                                        );
                                    } else {
                                        this.state.update(cx, |s, _| {
                                            s.status_notice = Some(
                                                "Unable to locate config directory on this platform"
                                                    .to_string(),
                                            );
                                        });
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("settings-shortcuts-btn", "Keyboard Shortcuts")
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.active_overlay = ActiveOverlay::KeyboardShortcuts;
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("settings-licenses-btn", "Third-Party Licenses")
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.active_overlay = ActiveOverlay::ThirdPartyLicenses;
                                    });
                                    cx.notify();
                                })),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(tokens.text_muted)
                        .child("Zero telemetry · 100% local · GPL-3.0"),
                ),
        )
        .into_any_element()
}
