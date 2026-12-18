use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::component::text::TextView;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_engine::ComposeAction;

use crate::components::{
    BadgeTone, EmptyState, IconButton, PaneButton, StatusBadge, StatusDot, StatusTone,
};
use crate::icons::lucide_icon;
use crate::overlays::dry_run_prune::format_bytes;
use crate::state::{ActiveOverlay, AppState, StackFileItem, StackFolderItem, StackSourceKind};
use crate::theme::PodpaneThemeExt;

pub fn render_compose_hub(
    state: &AppState,
    stack_editor: &Entity<TextareaState>,
    compose_new_file_input: &Entity<InputState>,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let selected_folder = state
        .selected_stack_folder
        .as_ref()
        .and_then(|name| state.stack_folders.iter().find(|s| &s.name == name));

    if let Some(folder) = selected_folder {
        render_compose_workspace(state, folder, stack_editor, compose_new_file_input, cx)
    } else {
        render_compose_entry_hub(state, cx)
    }
}

fn render_compose_entry_hub(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let host_label = state
        .active_host()
        .map_or_else(|| "your host".to_string(), |h| h.label.clone());
    let browse_subtitle = format!("Browse directories directly inside {host_label} or remote SSH");
    let import_title = if cfg!(windows) {
        "Import Windows Folder"
    } else {
        "Import Local Folder"
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .grid()
                .grid_cols(4)
                .gap(px(10.0))
                .child(figma_entry_card(
                    "deploy-entry-new-stack",
                    "New Compose Stack",
                    "Create compose.yml + .env from template in any host folder".to_string(),
                    IconName::Plus,
                    cx.listener(|this, _, window, cx| {
                        this.open_new_compose_stack_modal(window, cx);
                    }),
                    cx,
                ))
                .child(figma_entry_card(
                    "deploy-entry-open-host-folder",
                    "Open Host Folder (WSL / SSH)",
                    browse_subtitle,
                    IconName::FolderOpen,
                    cx.listener(|this, _, window, cx| {
                        this.state.update(cx, |s, _| {
                            s.host_browser_pick_parent_for_new_stack = false;
                        });
                        this.trigger_browse_host_dir(None, window, cx);
                    }),
                    cx,
                ))
                .child(figma_entry_card(
                    "deploy-entry-open-folder",
                    import_title,
                    "Upload or sync a local folder containing compose.yml & .env".to_string(),
                    IconName::Upload,
                    cx.listener(|this, _, window, cx| {
                        this.trigger_import_local_folder_to_host(window, cx);
                    }),
                    cx,
                ))
                .child(figma_entry_card(
                    "deploy-entry-clone-git",
                    "Clone Git Repo",
                    "Clone repository to host folder and open Compose & .env".to_string(),
                    IconName::GitBranch,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.active_overlay = ActiveOverlay::CloneGitRepo;
                        });
                        cx.notify();
                    }),
                    cx,
                )),
        )
        .when_some(state.compose_busy_message.as_ref(), |col, msg| {
            col.child(
                div()
                    .px(px(14.0))
                    .py(px(9.0))
                    .rounded(tokens.radius_control)
                    .bg(tokens.accent_soft)
                    .border_1()
                    .border_color(tokens.accent_default)
                    .text_size(px(12.0))
                    .text_color(tokens.accent_fg)
                    .child(msg.clone()),
            )
        })
        .child(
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
                        .h(px(40.0))
                        .px(px(16.0))
                        .border_b_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .child("Recent Stack Folders"),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(tokens.text_muted)
                                .child("Click any stack to open Mini Explorer & Editor"),
                        ),
                )
                .child(if state.stack_folders.is_empty() {
                    div()
                        .p(px(18.0))
                        .child(
                            EmptyState::new(
                                IconName::FolderOpen,
                                "No Compose Stack Folders Opened Yet",
                                "Create a new Compose stack with .env, browse an existing folder inside WSL2 or Remote SSH, or clone a Git repository.",
                            )
                            .action(
                                PaneButton::new("compose-empty-new-btn", "New Compose Stack")
                                    .primary()
                                    .icon(IconName::Plus)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_new_compose_stack_modal(window, cx);
                                    })),
                            )
                            .action(
                                PaneButton::new("compose-empty-browse-btn", "Browse Host Folder")
                                    .secondary()
                                    .icon(IconName::FolderOpen)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.host_browser_pick_parent_for_new_stack = false;
                                        });
                                        this.trigger_browse_host_dir(None, window, cx);
                                    })),
                            ),
                        )
                        .into_any_element()
                } else {
                    let has_engine = state.engine.is_some();
                    let host_connected = state
                        .active_host()
                        .is_some_and(|h| matches!(h.status, podpane_core::model::HostStatus::Connected { .. }));
                    div()
                        .flex()
                        .flex_col()
                        .children(state.stack_folders.iter().enumerate().map(|(idx, folder)| {
                            let name_click = folder.name.clone();
                            let dir_click = folder.directory.clone();
                            let has_files = !folder.files.is_empty();
                            let should_refresh_host = !folder.directory.is_empty()
                                && (!has_files || (has_engine && host_connected));
                            let name_btn = name_click.clone();
                            let dir_btn = dir_click.clone();

                            let file_summary = if folder.files.is_empty() {
                                "Click to load files from host".to_string()
                            } else {
                                let names: Vec<&str> = folder
                                    .files
                                    .iter()
                                    .filter(|f| !f.is_blocked())
                                    .take(4)
                                    .map(|f| f.path.as_str())
                                    .collect();
                                if names.is_empty() {
                                    format!("{} files", folder.files.len())
                                } else {
                                    names.join(" · ")
                                }
                            };

                            let (running_cnt, total_cnt) = state.stack_workload_counts(folder);
                            let (dot_tone, status_text, status_color) =
                                if total_cnt > 0 && running_cnt > 0 {
                                    (
                                        StatusTone::Green,
                                        format!("{running_cnt}/{total_cnt} running"),
                                        tokens.status_green,
                                    )
                                } else {
                                    (
                                        StatusTone::Muted,
                                        "Stopped".to_string(),
                                        tokens.text_muted,
                                    )
                                };

                            div()
                                .id(("stack-folder", idx))
                                .test_support()
                                .h(px(54.0))
                                .px(px(16.0))
                                .border_b_1()
                                .border_color(tokens.line_hairline)
                                .flex()
                                .items_center()
                                .gap(px(14.0))
                                .cursor_pointer()
                                .hover(|s| s.bg(tokens.bg_hover))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    if has_files {
                                        this.state.update(cx, |s, _| {
                                            s.select_stack_folder_in_ui(&name_click);
                                        });
                                        this.sync_stack_editor_from_state(window, cx);
                                        cx.notify();
                                    }
                                    if should_refresh_host {
                                        this.trigger_open_host_stack(dir_click.clone(), window, cx);
                                    }
                                }))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(lucide_icon(
                                                    IconName::Folder,
                                                    px(15.0),
                                                    tokens.accent_fg,
                                                ))
                                                .child(
                                                    div()
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                        .text_color(tokens.text_primary)
                                                        .truncate()
                                                        .child(folder.name.clone()),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .font_family("JetBrainsMono Nerd Font")
                                                .text_size(px(11.0))
                                                .text_color(tokens.text_muted)
                                                .truncate()
                                                .child(folder.directory.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(tokens.text_secondary)
                                        .child(file_summary),
                                )
                                .child(
                                    div()
                                        .w(px(110.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(StatusDot::new(dot_tone))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .text_color(status_color)
                                                .child(status_text),
                                        ),
                                )
                                .child(
                                    PaneButton::new(
                                        format!("stack-open-editor-{idx}"),
                                        "Open Editor",
                                    )
                                    .secondary()
                                    .compact_height()
                                    .icon(IconName::FileCode)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        if has_files {
                                            this.state.update(cx, |s, _| {
                                                s.select_stack_folder_in_ui(&name_btn);
                                            });
                                            this.sync_stack_editor_from_state(window, cx);
                                            cx.notify();
                                        }
                                        if should_refresh_host {
                                            this.trigger_open_host_stack(
                                                dir_btn.clone(),
                                                window,
                                                cx,
                                            );
                                        }
                                    })),
                                )
                        }))
                        .into_any_element()
                }),
        )
        .into_any_element()
}

fn render_compose_workspace(
    state: &AppState,
    folder: &StackFolderItem,
    stack_editor: &Entity<TextareaState>,
    compose_new_file_input: &Entity<InputState>,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let selected_file: Option<&StackFileItem> = state
        .selected_stack_file
        .as_ref()
        .and_then(|path| folder.files.iter().find(|f| &f.path == path))
        .or_else(|| folder.files.first());

    let is_git = folder.source_kind == StackSourceKind::GitRepo || folder.branch.is_some();
    let folder_dir_for_switch = folder.directory.clone();
    let folder_dir_for_reload = folder.directory.clone();

    // Ensure open tabs include the active file if tabs weren't explicitly populated (e.g. from test fixture).
    let mut visible_tabs = state.open_stack_tabs.clone();
    if let Some(sf) = selected_file
        && !visible_tabs.iter().any(|t| t == &sf.path)
    {
        visible_tabs.push(sf.path.clone());
    }

    let has_env_file = folder
        .files
        .iter()
        .any(|f| f.path == ".env" || f.path.starts_with(".env."));

    let live_editor_text = stack_editor.read(cx).value().to_string();
    let compose_text_for_validation = selected_file
        .filter(|sf| is_compose_yaml_name(&sf.path) && !sf.is_blocked())
        .map(|sf| {
            if live_editor_text.is_empty() && !sf.content.is_empty() {
                sf.content.clone()
            } else {
                live_editor_text.clone()
            }
        })
        .or_else(|| {
            folder
                .files
                .iter()
                .find(|f| is_compose_yaml_name(&f.path) && !f.is_blocked())
                .map(|f| f.content.clone())
        });

    let validation = compose_text_for_validation
        .as_deref()
        .map(|txt| validate_compose_yaml_summary(txt, has_env_file));

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .child(
            div()
                .px(px(12.0))
                .py(px(8.0))
                .rounded(tokens.radius_card)
                .bg(tokens.bg_elevated)
                .border_1()
                .border_color(tokens.line_hairline)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            PaneButton::new("compose-back-hub-btn", "All Stacks")
                                .secondary()
                                .compact_height()
                                .icon(IconName::ArrowLeft)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.selected_stack_folder = None;
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .child(folder.name.clone()),
                        )
                        .when_some(folder.branch.as_ref(), |row, br| {
                            row.child(StatusBadge::new(format!("git:{br}"), BadgeTone::Accent))
                        })
                        .when_some(state.compose_busy_message.as_ref(), |row, busy| {
                            row.child(StatusBadge::new(busy.clone(), BadgeTone::Accent))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .flex_wrap()
                        .child(
                            PaneButton::new("deploy-entry-new-stack", "New Stack")
                                .secondary()
                                .compact_height()
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.open_new_compose_stack_modal(window, cx);
                                })),
                        )
                        .child(
                            PaneButton::new("deploy-entry-clone-git", "Clone Git")
                                .secondary()
                                .compact_height()
                                .icon(IconName::GitBranch)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.active_overlay = ActiveOverlay::CloneGitRepo;
                                    });
                                    cx.notify();
                                })),
                        )
                        .when(is_git, |row| {
                            row.child(
                                PaneButton::new("compose-pull-rebuild-btn", "Git Pull & Rebuild")
                                    .secondary()
                                    .compact_height()
                                    .icon(IconName::RotateCw)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.trigger_pull_rebuild_stack(window, cx);
                                    })),
                            )
                        })
                        .child(
                            PaneButton::new("compose-up-btn", "Deploy Stack")
                                .primary()
                                .compact_height()
                                .icon(IconName::Play)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.trigger_compose_action(ComposeAction::Up, cx);
                                })),
                        )
                        .child(
                            PaneButton::new("compose-down-btn", "Down")
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.trigger_compose_action(ComposeAction::Down, cx);
                                })),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(
                    // Left MiniFileExplorer (Figma 04b: 250px wide)
                    div()
                        .w(px(254.0))
                        .flex_shrink_0()
                        .rounded(tokens.radius_card)
                        .bg(tokens.bg_elevated)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .h(px(36.0))
                                .px(px(10.0))
                                .border_b_1()
                                .border_color(tokens.line_hairline)
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_size(px(11.0))
                                        .text_color(tokens.text_primary)
                                        .truncate()
                                        .child(folder.directory.clone()),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(2.0))
                                        .child(
                                            IconButton::new(
                                                "compose-new-file-btn",
                                                IconName::Plus,
                                            )
                                            .active(state.compose_new_file_open)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.state.update(cx, |s, _| {
                                                    s.compose_new_file_open =
                                                        !s.compose_new_file_open;
                                                });
                                                this.compose_new_file_input.update(cx, |i, cx| {
                                                    i.set_value(".env", window, cx);
                                                    i.focus(window, cx);
                                                });
                                                cx.notify();
                                            })),
                                        )
                                        .child(
                                            IconButton::new(
                                                "compose-reload-folder-btn",
                                                IconName::RefreshCw,
                                            )
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                if !folder_dir_for_reload.is_empty() {
                                                    this.trigger_open_host_stack(
                                                        folder_dir_for_reload.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            })),
                                        )
                                        .child(
                                            IconButton::new(
                                                "compose-switch-folder-btn",
                                                IconName::FolderOpen,
                                            )
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.state.update(cx, |s, _| {
                                                    s.host_browser_pick_parent_for_new_stack = false;
                                                });
                                                let initial = (!folder_dir_for_switch.is_empty())
                                                    .then(|| folder_dir_for_switch.clone());
                                                this.trigger_browse_host_dir(initial, window, cx);
                                            })),
                                        ),
                                ),
                        )
                        .when(state.compose_new_file_open, |panel| {
                            panel.child(
                                div()
                                    .p(px(8.0))
                                    .border_b_1()
                                    .border_color(tokens.line_hairline)
                                    .bg(tokens.bg_inset)
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(Input::new(compose_new_file_input)),
                                    )
                                    .child(
                                        PaneButton::new("compose-new-file-submit", "Add")
                                            .primary()
                                            .compact_height()
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.trigger_create_stack_file(window, cx);
                                            })),
                                    ),
                            )
                        })
                        .child(
                            div()
                                .p(px(8.0))
                                .min_h(px(380.0))
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .h(px(28.0))
                                        .px(px(8.0))
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(lucide_icon(
                                            IconName::FolderOpen,
                                            px(15.0),
                                            tokens.accent_fg,
                                        ))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .text_color(tokens.text_secondary)
                                                .truncate()
                                                .child(folder.name.clone()),
                                        ),
                                )
                                .children(folder.files.iter().enumerate().map(|(i, file)| {
                                    let fpath = file.path.clone();
                                    let fpath_click = fpath.clone();
                                    let blocked = file.is_blocked();
                                    let badge_label = file.guardrail_badge();
                                    let active =
                                        selected_file.is_some_and(|sf| sf.path == file.path);
                                    let is_last = i + 1 == folder.files.len();
                                    let connector = if is_last { "└" } else { "├" };
                                    let icon = file_tree_icon(&file.path, blocked);
                                    let icon_color = if blocked {
                                        tokens.text_muted
                                    } else if active {
                                        tokens.accent_fg
                                    } else {
                                        tokens.text_secondary
                                    };
                                    let right_meta = badge_label.map_or_else(
                                        || format_bytes(file.size_bytes as u64),
                                        str::to_string,
                                    );

                                    div()
                                        .id(("stack-file", i))
                                        .test_support()
                                        .h(px(28.0))
                                        .px(px(8.0))
                                        .rounded(tokens.radius_control)
                                        .bg(if active {
                                            tokens.bg_selected
                                        } else {
                                            gpui_kit::transparent_black()
                                        })
                                        .when(blocked, |el| el.opacity(0.42))
                                        .cursor_pointer()
                                        .hover(|s| if active { s } else { s.bg(tokens.bg_hover) })
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if blocked {
                                                this.state.update(cx, |s, _| {
                                                    s.selected_stack_file =
                                                        Some(fpath_click.clone());
                                                    s.status_notice = Some(format!(
                                                        "'{}' is blocked by guardrail (binary or >256 KB files are never loaded into memory)",
                                                        fpath_click
                                                    ));
                                                });
                                                cx.notify();
                                            } else {
                                                this.state.update(cx, |s, _| {
                                                    s.open_stack_file_tab(&fpath_click);
                                                });
                                                this.sync_stack_editor_from_state(window, cx);
                                                cx.notify();
                                            }
                                        }))
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .font_family("JetBrainsMono Nerd Font")
                                                .text_size(px(11.0))
                                                .text_color(tokens.text_muted)
                                                .child(connector),
                                        )
                                        .child(lucide_icon(icon, px(14.0), icon_color))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w_0()
                                                .text_size(px(12.0))
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .text_color(if active {
                                                    tokens.text_primary
                                                } else {
                                                    tokens.text_secondary
                                                })
                                                .truncate()
                                                .child(fpath),
                                        )
                                        .child(
                                            div()
                                                .font_family("JetBrainsMono Nerd Font")
                                                .text_size(px(10.0))
                                                .text_color(tokens.text_muted)
                                                .child(right_meta),
                                        )
                                }))
                                .when(folder.files.is_empty(), |col| {
                                    let dir_retry = folder.directory.clone();
                                    col.child(
                                        div()
                                            .px(px(10.0))
                                            .py(px(14.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(tokens.text_muted)
                                                    .child("No readable files loaded in this stack folder."),
                                            )
                                            .when(!dir_retry.is_empty(), |box_el| {
                                                box_el.child(
                                                    PaneButton::new("compose-empty-reload-btn", "Reload from Host")
                                                        .secondary()
                                                        .compact_height()
                                                        .icon(IconName::RefreshCw)
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.trigger_open_host_stack(
                                                                dir_retry.clone(),
                                                                window,
                                                                cx,
                                                            );
                                                        })),
                                                )
                                            }),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(12.0))
                                .border_t_1()
                                .border_color(tokens.line_hairline)
                                .bg(tokens.bg_control)
                                .flex()
                                .items_center()
                                .text_size(px(11.0))
                                .text_color(tokens.text_muted)
                                .child("Text files only (.yml, .env, .md, .txt, .conf)"),
                        ),
                )
                .child(
                    // Right EditorPane (Figma 04b & 04c)
                    div()
                        .flex_1()
                        .min_w_0()
                        .rounded(tokens.radius_card)
                        .bg(tokens.bg_elevated)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .h(px(36.0))
                                .px(px(12.0))
                                .border_b_1()
                                .border_color(tokens.line_hairline)
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.0))
                                        .overflow_hidden()
                                        .children(visible_tabs.into_iter().enumerate().map(
                                            |(tab_idx, tab_path)| {
                                                let is_active_tab = selected_file
                                                    .is_some_and(|sf| sf.path == tab_path);
                                                let click_tab = tab_path.clone();
                                                let close_tab = tab_path.clone();
                                                div()
                                                    .id(("compose-open-tab", tab_idx))
                                                    .test_support()
                                                    .h(px(24.0))
                                                    .px(px(8.0))
                                                    .rounded(px(5.0))
                                                    .bg(if is_active_tab {
                                                        tokens.bg_selected
                                                    } else {
                                                        gpui_kit::transparent_black()
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .cursor_pointer()
                                                    .hover(|s| {
                                                        if is_active_tab {
                                                            s
                                                        } else {
                                                            s.bg(tokens.bg_hover)
                                                        }
                                                    })
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.state.update(cx, |s, _| {
                                                                s.selected_stack_file =
                                                                    Some(click_tab.clone());
                                                            });
                                                            this.sync_stack_editor_from_state(
                                                                window, cx,
                                                            );
                                                            cx.notify();
                                                        },
                                                    ))
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .font_weight(
                                                                gpui_kit::FontWeight::MEDIUM,
                                                            )
                                                            .text_color(if is_active_tab {
                                                                tokens.text_primary
                                                            } else {
                                                                tokens.text_secondary
                                                            })
                                                            .child(tab_path),
                                                    )
                                                    .child(
                                                        div()
                                                            .id(("compose-close-tab", tab_idx))
                                                            .p(px(2.0))
                                                            .rounded(px(4.0))
                                                            .cursor_pointer()
                                                            .hover(|s| s.bg(tokens.bg_hover))
                                                            .on_click(cx.listener(
                                                                move |this, _, window, cx| {
                                                                    cx.stop_propagation();
                                                                    this.state.update(
                                                                        cx,
                                                                        |s, _| {
                                                                            s.close_stack_file_tab(
                                                                                &close_tab,
                                                                            );
                                                                        },
                                                                    );
                                                                    this.sync_stack_editor_from_state(
                                                                        window, cx,
                                                                    );
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child(lucide_icon(
                                                                IconName::X,
                                                                px(11.0),
                                                                tokens.text_muted,
                                                            )),
                                                    )
                                            },
                                        )),
                                )
                                .child(
                                    div().flex().items_center().gap(px(6.0)).when_some(
                                        selected_file,
                                        |bar, file| {
                                            if file.is_blocked() {
                                                return bar.child(StatusBadge::new(
                                                    file.guardrail_badge().unwrap_or("blocked"),
                                                    BadgeTone::Amber,
                                                ));
                                            }
                                            let lower = file.path.to_ascii_lowercase();
                                            let is_md = lower.ends_with(".md")
                                                || lower.ends_with(".markdown");
                                            let show_source =
                                                !is_md || state.stack_readme_raw_mode;

                                            bar.when(is_md, |b| {
                                                b.child(
                                                    div()
                                                        .id("stack-readme-toggle")
                                                        .test_support()
                                                        .h(px(24.0))
                                                        .p(px(2.0))
                                                        .rounded(px(5.0))
                                                        .bg(tokens.bg_control)
                                                        .border_1()
                                                        .border_color(tokens.line_hairline)
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(2.0))
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                this.state.update(cx, |s, _| {
                                                                    s.stack_readme_raw_mode =
                                                                        !s.stack_readme_raw_mode;
                                                                });
                                                                this.sync_stack_editor_from_state(
                                                                    window, cx,
                                                                );
                                                                cx.notify();
                                                            },
                                                        ))
                                                        .child(
                                                            div()
                                                                .h(px(18.0))
                                                                .px(px(8.0))
                                                                .rounded(px(4.0))
                                                                .bg(if !state.stack_readme_raw_mode
                                                                {
                                                                    tokens.bg_selected
                                                                } else {
                                                                    gpui_kit::transparent_black()
                                                                })
                                                                .flex()
                                                                .items_center()
                                                                .text_size(px(11.0))
                                                                .font_weight(
                                                                    gpui_kit::FontWeight::MEDIUM,
                                                                )
                                                                .text_color(
                                                                    if !state.stack_readme_raw_mode
                                                                    {
                                                                        tokens.text_primary
                                                                    } else {
                                                                        tokens.text_muted
                                                                    },
                                                                )
                                                                .child("Preview"),
                                                        )
                                                        .child(
                                                            div()
                                                                .h(px(18.0))
                                                                .px(px(8.0))
                                                                .rounded(px(4.0))
                                                                .bg(if state.stack_readme_raw_mode {
                                                                    tokens.bg_selected
                                                                } else {
                                                                    gpui_kit::transparent_black()
                                                                })
                                                                .flex()
                                                                .items_center()
                                                                .text_size(px(11.0))
                                                                .font_weight(
                                                                    gpui_kit::FontWeight::MEDIUM,
                                                                )
                                                                .text_color(
                                                                    if state.stack_readme_raw_mode {
                                                                        tokens.text_primary
                                                                    } else {
                                                                        tokens.text_muted
                                                                    },
                                                                )
                                                                .child("Source"),
                                                        ),
                                                )
                                            })
                                            .when(show_source, |b| {
                                                b.child(
                                                    PaneButton::new("compose-format-btn", "Format")
                                                        .ghost()
                                                        .compact_height()
                                                        .on_click(cx.listener(
                                                            |this, _, window, cx| {
                                                                let current = this
                                                                    .stack_editor_textarea
                                                                    .read(cx)
                                                                    .value()
                                                                    .to_string();
                                                                let formatted =
                                                                    format_stack_text(&current);
                                                                this.stack_editor_textarea.update(
                                                                    cx,
                                                                    |ta, cx| {
                                                                        ta.set_value(
                                                                            formatted, window, cx,
                                                                        );
                                                                    },
                                                                );
                                                                cx.notify();
                                                            },
                                                        )),
                                                )
                                                .child(
                                                    PaneButton::new(
                                                        "stack-save-file-btn",
                                                        if cfg!(target_os = "macos") {
                                                            "Save ⌘S"
                                                        } else {
                                                            "Save Ctrl+S"
                                                        },
                                                    )
                                                    .secondary()
                                                    .compact_height()
                                                    .on_click(cx.listener(
                                                        |this, _, window, cx| {
                                                            this.trigger_save_stack_file(
                                                                window, cx,
                                                            );
                                                        },
                                                    )),
                                                )
                                            })
                                        },
                                    ),
                                ),
                        )
                        .child(match selected_file {
                            None => div()
                                .h(px(420.0))
                                .bg(tokens.bg_inset)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(EmptyState::new(
                                    IconName::FileCode,
                                    "No File Selected",
                                    "Select compose.yml, .env, or README.md from the Mini Explorer, or click '+' to add a new config file.",
                                ))
                                .into_any_element(),
                            Some(file) if file.is_blocked() => div()
                                .h(px(420.0))
                                .bg(tokens.bg_inset)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(EmptyState::new(
                                    IconName::Database,
                                    format!("'{}' Protected by Guardrail", file.path),
                                    "Binary, archive, private key, and >256 KB files are never streamed into Podpane's editor.",
                                ))
                                .into_any_element(),
                            Some(file)
                                if (file.path.to_ascii_lowercase().ends_with(".md")
                                    || file.path.to_ascii_lowercase().ends_with(".markdown"))
                                    && !state.stack_readme_raw_mode =>
                            {
                                div()
                                    .id("compose-readme-scroll")
                                    .h(px(420.0))
                                    .bg(tokens.bg_inset)
                                    .overflow_y_scrollbar()
                                    .px(px(24.0))
                                    .py(px(18.0))
                                    .child(TextView::markdown(
                                        "compose-readme-md-view",
                                        file.content.clone(),
                                    ))
                                    .into_any_element()
                            }
                            Some(_) => div()
                                .bg(tokens.bg_inset)
                                .p(px(8.0))
                                .font_family("JetBrainsMono Nerd Font")
                                .child(Textarea::new(stack_editor).w_full().h(px(404.0)))
                                .into_any_element(),
                        })
                        .when_some(validation, |pane, (is_valid, summary)| {
                            let (bg, fg, icon) = if is_valid {
                                (
                                    tokens.status_green_soft,
                                    tokens.status_green,
                                    IconName::Check,
                                )
                            } else {
                                (
                                    tokens.status_amber_soft,
                                    tokens.status_amber,
                                    IconName::TriangleAlert,
                                )
                            };
                            pane.child(
                                div()
                                    .h(px(30.0))
                                    .px(px(14.0))
                                    .bg(bg)
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(lucide_icon(icon, px(14.0), fg))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(fg)
                                            .child(summary),
                                    ),
                            )
                        }),
                ),
        )
        .into_any_element()
}

fn figma_entry_card(
    id: &'static str,
    title: &'static str,
    subtitle: String,
    icon: IconName,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .px(px(18.0))
        .py(px(16.0))
        .rounded(tokens.radius_card)
        .bg(tokens.bg_elevated)
        .border_1()
        .border_color(tokens.line_hairline)
        .cursor_pointer()
        .hover(|s| s.border_color(tokens.accent_default).bg(tokens.bg_hover))
        .on_click(on_click)
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .size(px(32.0))
                .rounded(tokens.radius_control)
                .bg(tokens.accent_soft)
                .flex()
                .items_center()
                .justify_center()
                .child(lucide_icon(icon, px(16.0), tokens.accent_fg)),
        )
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_color(tokens.text_primary)
                .child(title),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(tokens.text_secondary)
                .child(subtitle),
        )
}

fn file_tree_icon(path: &str, blocked: bool) -> IconName {
    if blocked {
        return IconName::Database;
    }
    let lower = path.to_ascii_lowercase();
    if lower == ".env" || lower.starts_with(".env.") || lower.ends_with(".env") {
        IconName::KeyRound
    } else if lower.ends_with(".yml")
        || lower.ends_with(".yaml")
        || lower.ends_with(".conf")
        || lower.ends_with(".toml")
        || lower.ends_with(".json")
        || lower.ends_with(".ini")
        || lower.starts_with("dockerfile")
        || lower.starts_with("containerfile")
    {
        IconName::FileCode
    } else {
        IconName::FileText
    }
}

fn is_compose_yaml_name(path: &str) -> bool {
    matches!(
        path.to_ascii_lowercase().as_str(),
        "compose.yml" | "compose.yaml" | "docker-compose.yml" | "docker-compose.yaml"
    )
}

fn format_stack_text(raw: &str) -> String {
    let mut out: String = raw
        .lines()
        .map(|l| l.trim_end_matches([' ', '\t', '\r']))
        .collect::<Vec<_>>()
        .join("\n");
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

pub fn validate_compose_yaml_summary(content: &str, has_env_file: bool) -> (bool, String) {
    if content.trim().is_empty() {
        return (
            false,
            "Compose file is empty — define a 'services:' section".to_string(),
        );
    }
    if content.lines().any(|l| l.starts_with('\t')) {
        return (
            false,
            "YAML indentation warning: leading tab characters detected (use spaces)".to_string(),
        );
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum TopSection {
        Other,
        Services,
        Volumes,
        Networks,
    }

    let mut section = TopSection::Other;
    let mut has_services_key = false;
    let mut services_count = 0_usize;
    let mut volumes_count = 0_usize;
    let mut networks_count = 0_usize;

    for line in content.lines() {
        let code = line.split('#').next().unwrap_or("").trim_end();
        if code.trim().is_empty() {
            continue;
        }
        let indent = code.chars().take_while(|c| *c == ' ').count();
        let trimmed = code.trim();
        if indent == 0 && trimmed.ends_with(':') {
            section = match trimmed.trim_end_matches(':') {
                "services" => {
                    has_services_key = true;
                    TopSection::Services
                }
                "volumes" => TopSection::Volumes,
                "networks" => TopSection::Networks,
                _ => TopSection::Other,
            };
        } else if indent == 2
            && (trimmed.ends_with(':') || trimmed.contains(": "))
            && !trimmed.starts_with('-')
        {
            match section {
                TopSection::Services => services_count += 1,
                TopSection::Volumes => volumes_count += 1,
                TopSection::Networks => networks_count += 1,
                TopSection::Other => {}
            }
        }
    }

    if !has_services_key {
        return (
            false,
            "Missing top-level 'services:' block in Compose manifest".to_string(),
        );
    }
    if services_count == 0 {
        return (
            false,
            "No service entries found under 'services:' (indent service names by 2 spaces)"
                .to_string(),
        );
    }

    let svc_word = if services_count == 1 {
        "1 service".to_string()
    } else {
        format!("{services_count} services")
    };
    let mut parts = vec![format!("Valid Compose · {svc_word}")];
    if volumes_count > 0 {
        parts.push(if volumes_count == 1 {
            "1 volume".to_string()
        } else {
            format!("{volumes_count} volumes")
        });
    }
    if networks_count > 0 {
        parts.push(if networks_count == 1 {
            "1 network".to_string()
        } else {
            format!("{networks_count} networks")
        });
    }
    if has_env_file {
        parts.push(".env linked".to_string());
    }

    (true, parts.join(", "))
}
