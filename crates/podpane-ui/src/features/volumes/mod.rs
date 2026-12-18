use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use podpane_core::model::{VolumeFileKind, VolumeSummary};

use crate::components::{
    EmptyState, IconButton, PaneButton, SectionCard, render_search_filter_bar,
};
use crate::features::containers::format_bytes_compact;
use crate::icons::lucide_icon;
use crate::state::{ActiveOverlay, AppState, ConfirmActionKind, VolumeFilter, VolumeModalTab};
use crate::theme::PodpaneThemeExt;

const MAX_RENDERED_VOLUMES: usize = 120;

pub fn render_volumes(
    state: &AppState,
    search_input: &Entity<InputState>,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    if let Some(volume_name) = &state.browsed_volume {
        return render_volume_browser(state, volume_name, cx);
    }

    let tokens = cx.podpane_theme().tokens.clone();
    let total = state.volumes.len();
    let attached = state
        .volumes
        .iter()
        .filter(|v| !v.attached_to.is_empty())
        .count();
    let unused = total.saturating_sub(attached);
    let filtered = state.filtered_volumes();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(render_search_filter_bar(
                            "vol-search-input",
                            search_input,
                            !state.volume_search.trim().is_empty(),
                            cx,
                        ))
                        .child(vol_filter_btn(
                            "vol-filter-all",
                            format!("All ({total})"),
                            state.volume_filter == VolumeFilter::All,
                            VolumeFilter::All,
                            cx,
                        ))
                        .child(vol_filter_btn(
                            "vol-filter-attached",
                            format!("Attached ({attached})"),
                            state.volume_filter == VolumeFilter::Attached,
                            VolumeFilter::Attached,
                            cx,
                        ))
                        .child(vol_filter_btn(
                            "vol-filter-unused",
                            format!("Unused ({unused})"),
                            state.volume_filter == VolumeFilter::Unused,
                            VolumeFilter::Unused,
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(render_search_filter_bar(
                            "vol-search-input",
                            search_input,
                            !state.volume_search.trim().is_empty(),
                            cx,
                        ))
                        .child(
                            PaneButton::new("volumes-restore-btn", "Restore Archive")
                                .secondary()
                                .compact_height()
                                .icon(IconName::FolderOpen)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.volume_backup_target =
                                            s.volumes.first().map(|v| v.name.clone());
                                        s.volume_modal_tab = VolumeModalTab::Restore;
                                        s.active_overlay = ActiveOverlay::VolumeBackupRestore;
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("volumes-create-btn", "Create Volume")
                                .primary()
                                .compact_height()
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.active_overlay = ActiveOverlay::CreateVolume;
                                    });
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .when(filtered.is_empty(), |col| {
            col.child(
                EmptyState::new(
                    IconName::HardDrive,
                    "No volumes found",
                    "Create a named volume or attach a host with persistent volumes.",
                )
                .action(
                    PaneButton::new("vol-empty-create", "Create Volume")
                        .primary()
                        .icon(IconName::Plus)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| {
                                s.active_overlay = ActiveOverlay::CreateVolume;
                            });
                            cx.notify();
                        })),
                ),
            )
        })
        .when(!filtered.is_empty(), |col| {
            col.child(
                div()
                    .w_full()
                    .rounded(tokens.radius_card)
                    .bg(tokens.bg_elevated)
                    .border_1()
                    .border_color(tokens.line_hairline)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(32.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .text_size(px(11.0))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(tokens.text_muted)
                            .child(div().w(px(170.0)).child("Volume"))
                            .child(div().w(px(74.0)).child("Driver"))
                            .child(div().flex_1().child("Mountpoint"))
                            .child(div().w(px(80.0)).child("Size"))
                            .child(div().w(px(110.0)).child("Attached to"))
                            .child(div().w(px(120.0)).child("Actions")),
                    )
                    .children(
                        filtered
                            .into_iter()
                            .take(MAX_RENDERED_VOLUMES)
                            .map(|vol| render_volume_row(vol, cx)),
                    ),
            )
        })
        .into_any_element()
}

fn render_volume_row(vol: &VolumeSummary, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let name_browse = vol.name.clone();
    let name_backup = vol.name.clone();
    let name_rm = vol.name.clone();
    let attached = if vol.attached_to.is_empty() {
        "Unused".to_string()
    } else {
        vol.attached_to.join(", ")
    };

    div()
        .id(format!("vol-row-{}", vol.name))
        .test_support()
        .h(tokens.row_height)
        .px(px(12.0))
        .border_t_1()
        .border_color(tokens.line_hairline)
        .flex()
        .items_center()
        .gap(px(10.0))
        .hover(|s| s.bg(tokens.bg_hover))
        .child(
            div()
                .w(px(170.0))
                .text_size(px(13.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(tokens.text_primary)
                .truncate()
                .child(vol.name.clone()),
        )
        .child(
            div()
                .w(px(74.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .child(vol.driver.clone()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_muted)
                .truncate()
                .child(vol.mountpoint.clone()),
        )
        .child(
            div()
                .w(px(80.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .child(
                    vol.size_bytes
                        .map_or_else(|| "—".to_string(), format_bytes_compact),
                ),
        )
        .child(
            div()
                .w(px(110.0))
                .text_size(px(12.0))
                .text_color(tokens.text_secondary)
                .truncate()
                .child(attached),
        )
        .child(
            div()
                .w(px(120.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    IconButton::new(format!("vol-browse-{}", vol.name), IconName::FolderOpen)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.state
                                .update(cx, |s, _| s.open_volume_browser(&name_browse));
                            cx.notify();
                        })),
                )
                .child(
                    IconButton::new(format!("vol-backup-{}", vol.name), IconName::Archive)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.state.update(cx, |s, _| {
                                s.volume_backup_target = Some(name_backup.clone());
                                s.volume_modal_tab = VolumeModalTab::Backup;
                                s.active_overlay = ActiveOverlay::VolumeBackupRestore;
                            });
                            cx.notify();
                        })),
                )
                .child(
                    IconButton::new(format!("vol-rm-{}", vol.name), IconName::Trash).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.state.update(cx, |s, _| {
                                s.pending_confirm = Some(ConfirmActionKind::RemoveVolume {
                                    name: name_rm.clone(),
                                });
                                s.active_overlay = ActiveOverlay::ConfirmAction;
                            });
                            cx.notify();
                        }),
                    ),
                ),
        )
        .into_any_element()
}

fn render_volume_browser(
    state: &AppState,
    volume_name: &str,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let active_file = state.selected_volume_file.as_deref();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    PaneButton::new("vol-back-btn", "Volumes")
                        .secondary()
                        .compact_height()
                        .icon(IconName::ArrowLeft)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| s.browsed_volume = None);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(format!("Read-Only Filesystem · {volume_name}")),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(div().w(px(280.0)).flex_shrink_0().child(
                    SectionCard::new("Entries").children(state.volume_files.iter().map(|node| {
                        let selected = active_file == Some(node.path.as_str());
                        let node_path = node.path.clone();
                        div()
                            .id(format!("vol-node-{}", node.path))
                            .test_support()
                            .px(px(8.0))
                            .py(px(6.0))
                            .rounded(tokens.radius_control)
                            .bg(if selected {
                                tokens.bg_selected
                            } else {
                                gpui_kit::transparent_black()
                            })
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(6.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state
                                    .update(cx, |s, _| s.select_volume_file(&node_path));
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(lucide_icon(
                                        match node.kind {
                                            VolumeFileKind::Directory => IconName::Folder,
                                            VolumeFileKind::File => IconName::FileText,
                                            VolumeFileKind::Symlink => IconName::Link,
                                        },
                                        px(13.0),
                                        tokens.text_secondary,
                                    ))
                                    .child(
                                        div()
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_size(px(12.0))
                                            .child(node.name.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family("JetBrainsMono Nerd Font")
                                    .text_size(px(11.0))
                                    .text_color(tokens.text_muted)
                                    .child(format_bytes_compact(node.size_bytes)),
                            )
                    })),
                ))
                .child(
                    div().flex_1().min_w_0().child(
                        SectionCard::new("Preview").child(match &state.volume_file_preview {
                            Some(text) => div()
                                .p(px(10.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_inset)
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(12.0))
                                .text_color(tokens.text_secondary)
                                .child(text.clone())
                                .into_any_element(),
                            None => div()
                                .p(px(14.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_inset)
                                .text_size(px(12.0))
                                .text_color(tokens.text_muted)
                                .child("Binary file preview disabled (read-only metadata only).")
                                .into_any_element(),
                        }),
                    ),
                ),
        )
        .into_any_element()
}

fn vol_filter_btn(
    id: &'static str,
    label: String,
    active: bool,
    filter: VolumeFilter,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(28.0))
        .px(px(10.0))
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
        .flex()
        .items_center()
        .text_size(px(12.0))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.volume_filter = filter);
            cx.notify();
        }))
        .child(label)
}
