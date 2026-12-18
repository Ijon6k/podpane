use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use podpane_core::safety::WriteLockMode;

use crate::components::{IconButton, PaneButton};
use crate::state::{ActiveOverlay, AppState, VolumeModalTab};
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

pub fn render_volume_backup_modal(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let target = state
        .volume_backup_target
        .clone()
        .unwrap_or_else(|| "selected volume".to_string());
    let is_restore = state.volume_modal_tab == VolumeModalTab::Restore;

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(500.0))
                .id("volume-backup-modal")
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
                                .child(format!("Volume Snapshot · {target}")),
                        )
                        .child(
                            IconButton::new("close-volume-backup", IconName::X).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(14.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(tab_btn(
                                    "vol-tab-backup",
                                    "Backup (.tar.gz)",
                                    !is_restore,
                                    VolumeModalTab::Backup,
                                    cx,
                                ))
                                .child(tab_btn(
                                    "vol-tab-restore",
                                    "Restore (.tar.gz)",
                                    is_restore,
                                    VolumeModalTab::Restore,
                                    cx,
                                )),
                        )
                        .when(is_restore, |body| {
                            body.child(
                                div()
                                    .p(px(10.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.status_amber_soft)
                                    .border_1()
                                    .border_color(tokens.status_amber_line)
                                    .text_size(px(12.0))
                                    .text_color(tokens.status_amber)
                                    .child(format!(
                                        "Restoring an archive overwrites matching files inside '{target}' and requires Unlocked Session."
                                    )),
                            )
                        })
                        .child(
                            div()
                                .p(px(12.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_inset)
                                .border_1()
                                .border_color(tokens.line_hairline)
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(12.0))
                                .text_color(tokens.text_secondary)
                                .child(if is_restore {
                                    format!("Target: {target} <- <archive>.tar.gz")
                                } else {
                                    format!("Output: {target}-snapshot.tar.gz")
                                }),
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
                            PaneButton::new("vol-modal-cancel", "Cancel")
                                .secondary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new(
                                "vol-modal-run",
                                if is_restore { "Restore Archive" } else { "Start Backup" },
                            )
                            .primary()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    if is_restore && s.write_lock == WriteLockMode::ReadOnly {
                                        s.active_overlay = ActiveOverlay::SafeModeUnlock;
                                        return;
                                    }
                                    s.status_notice = Some(if is_restore {
                                        format!("Volume restore queued for {target}")
                                    } else {
                                        format!("Volume backup archive queued for {target}")
                                    });
                                    s.close_overlay();
                                });
                                cx.notify();
                            })),
                        ),
                ),
        )
        .into_any_element()
}

fn tab_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    tab: VolumeModalTab,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .px(px(10.0))
        .py(px(5.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_control
        })
        .border_1()
        .border_color(if active {
            tokens.line_strong
        } else {
            tokens.line_hairline
        })
        .text_size(px(12.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.volume_modal_tab = tab);
            cx.notify();
        }))
        .child(label)
}
