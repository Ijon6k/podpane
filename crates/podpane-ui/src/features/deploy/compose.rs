use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_engine::{ComposeAction, FileEditability, check_stack_file_editable};

use crate::components::{BadgeTone, EmptyState, PaneButton, SectionCard, StatusBadge};
use crate::icons::lucide_icon;
use crate::state::{ActiveOverlay, AppState, StackFolderItem, StackSourceKind};
use crate::theme::PodpaneThemeExt;

pub fn render_compose_hub(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let selected_folder: Option<&StackFolderItem> = state
        .selected_stack_folder
        .as_ref()
        .and_then(|name| state.stack_folders.iter().find(|s| &s.name == name))
        .or_else(|| state.stack_folders.first());

    let selected_file = selected_folder.and_then(|folder| {
        state
            .selected_stack_file
            .as_ref()
            .and_then(|path| folder.files.iter().find(|f| &f.path == path))
            .or_else(|| folder.files.first())
    });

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
                .child(entry_card(
                    "deploy-entry-open-folder",
                    "Open Folder",
                    "Mount local compose workspace",
                    IconName::FolderOpen,
                    cx.listener(|_this, _, _, cx| {
                        let rx = cx.prompt_for_paths(gpui_kit::PathPromptOptions {
                            files: false,
                            directories: true,
                            multiple: false,
                            prompt: Some("Select Compose Stack Folder".into()),
                        });
                        cx.spawn(async move |this, cx| {
                            if let Ok(Ok(Some(paths))) = rx.await
                                && let Some(dir) = paths.into_iter().next()
                            {
                                let _ = this.update(cx, |app_root, cx| {
                                    app_root.state.update(cx, |s, _| {
                                        s.add_local_stack_folder(dir);
                                    });
                                    cx.notify();
                                });
                            }
                        })
                        .detach();
                    }),
                    cx,
                ))
                .child(entry_card(
                    "deploy-entry-clone-git",
                    "Clone Git Repo",
                    "Import HTTPS or SSH stack repo",
                    IconName::Download,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.active_overlay = ActiveOverlay::CloneGitRepo;
                        });
                        cx.notify();
                    }),
                    cx,
                ))
                .child(entry_card(
                    "deploy-entry-connect-ssh",
                    "Connect SSH",
                    "Browse remote compose stacks",
                    IconName::Terminal,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.active_overlay = ActiveOverlay::ConnectHost;
                        });
                        cx.notify();
                    }),
                    cx,
                ))
                .child(entry_card(
                    "deploy-entry-paste-compose",
                    "Paste Compose",
                    "Convert docker run via From CLI",
                    IconName::FileCode,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.deploy_sub_tab = crate::state::DeploySubTab::FromCli;
                        });
                        cx.notify();
                    }),
                    cx,
                )),
        )
        .child(if state.stack_folders.is_empty() {
            EmptyState::new(
                IconName::FolderOpen,
                "No Compose Stack Folders Opened",
                "Clone a Git repository or switch to dev fixtures to browse compose files, .env values, and README previews.",
            )
            .action(
                PaneButton::new("compose-empty-clone-btn", "Clone Git Repo")
                    .primary()
                    .icon(IconName::Download)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.active_overlay = ActiveOverlay::CloneGitRepo;
                        });
                        cx.notify();
                    })),
            )
            .into_any_element()
        } else {
            div()
                .flex()
                .gap(px(14.0))
                .child(
                    div()
                        .w(px(280.0))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            SectionCard::new("Recent Stack Folders")
                                .children(state.stack_folders.iter().enumerate().map(|(i, folder)| {
                                    let name_for_click = folder.name.clone();
                                    let is_selected =
                                        selected_folder.is_some_and(|s| s.name == folder.name);
                                    let badge = match folder.source_kind {
                                        StackSourceKind::GitRepo => "Git",
                                        StackSourceKind::RemoteSsh => "SSH",
                                        StackSourceKind::LocalFolder => "Local",
                                    };
                                    div()
                                        .id(("stack-folder", i))
                                        .test_support()
                                        .px(px(10.0))
                                        .py(px(8.0))
                                        .rounded(tokens.radius_control)
                                        .bg(if is_selected {
                                            tokens.bg_selected
                                        } else {
                                            tokens.bg_elevated
                                        })
                                        .border_1()
                                        .border_color(if is_selected {
                                            tokens.accent_default
                                        } else {
                                            tokens.line_hairline
                                        })
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.selected_stack_folder =
                                                    Some(name_for_click.clone());
                                                s.selected_stack_file = s
                                                    .stack_folders
                                                    .iter()
                                                    .find(|f| f.name == name_for_click)
                                                    .and_then(|f| f.files.first())
                                                    .map(|f| f.path.clone());
                                            });
                                            cx.notify();
                                        }))
                                        .flex()
                                        .flex_col()
                                        .gap(px(3.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                        .text_color(tokens.text_primary)
                                                        .child(folder.name.clone()),
                                                )
                                                .child(StatusBadge::new(
                                                    badge,
                                                    if folder.running {
                                                        BadgeTone::Green
                                                    } else {
                                                        BadgeTone::Neutral
                                                    },
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(tokens.text_muted)
                                                .child(folder.directory.clone()),
                                        )
                                })),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .when_some(selected_folder, |col, folder| {
                            let is_git = folder.source_kind == StackSourceKind::GitRepo;
                            col.child(
                                SectionCard::new("Stack Workspace")
                                    .header_right(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                PaneButton::new("compose-up-btn", "Up")
                                                    .primary()
                                                    .compact_height()
                                                    .icon(IconName::Play)
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.state.update(cx, |s, _| {
                                                            s.deploy_compose_stack(ComposeAction::Up);
                                                        });
                                                        cx.notify();
                                                    })),
                                            )
                                            .child(
                                                PaneButton::new("compose-down-btn", "Down")
                                                    .secondary()
                                                    .compact_height()
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.state.update(cx, |s, _| {
                                                            s.deploy_compose_stack(
                                                                ComposeAction::Down,
                                                            );
                                                        });
                                                        cx.notify();
                                                    })),
                                            )
                                            .when(is_git, |row| {
                                                row.child(
                                                    PaneButton::new(
                                                        "compose-pull-rebuild-btn",
                                                        "Pull & Rebuild",
                                                    )
                                                    .secondary()
                                                    .compact_height()
                                                    .icon(IconName::RotateCw)
                                                    .on_click(cx.listener(|this, _, _, cx| {
                                                        this.state.update(cx, |s, _| {
                                                            s.pull_rebuild_stack();
                                                        });
                                                        cx.notify();
                                                    })),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .gap(px(10.0))
                                            .child(
                                                div()
                                                    .w(px(190.0))
                                                    .flex_shrink_0()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(4.0))
                                                    .children(folder.files.iter().enumerate().map(|(i, file)| {
                                                        let fpath = file.path.clone();
                                                        let fpath_click = fpath.clone();
                                                        let active = selected_file
                                                            .is_some_and(|sf| sf.path == file.path);
                                                        div()
                                                            .id(("stack-file", i))
                                                            .test_support()
                                                            .px(px(8.0))
                                                            .py(px(6.0))
                                                            .rounded(tokens.radius_control)
                                                            .bg(if active {
                                                                tokens.bg_selected
                                                            } else {
                                                                tokens.bg_inset
                                                            })
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    this.state.update(cx, |s, _| {
                                                                        s.selected_stack_file =
                                                                            Some(
                                                                                fpath_click.clone(),
                                                                            );
                                                                    });
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .flex()
                                                            .items_center()
                                                            .justify_between()
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.0))
                                                                    .text_color(tokens.text_primary)
                                                                    .child(fpath),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(10.0))
                                                                    .text_color(tokens.text_muted)
                                                                    .child(format!(
                                                                        "{} B",
                                                                        file.size_bytes
                                                                    )),
                                                            )
                                                    })),
                                            )
                                            .when_some(selected_file, |pane, file| {
                                                let editability = check_stack_file_editable(
                                                    file.content.as_bytes(),
                                                );
                                                let is_readme = file
                                                    .path
                                                    .to_ascii_lowercase()
                                                    .ends_with(".md");
                                                let content = file.content.clone();
                                                let content_save = content.clone();
                                                let mode_label = if is_readme {
                                                    if state.stack_readme_raw_mode {
                                                        "Rendered"
                                                    } else {
                                                        "Source"
                                                    }
                                                } else {
                                                    match editability {
                                                        FileEditability::Editable => "512 KB Editable",
                                                        FileEditability::TooLarge { .. } => "Read-only (>512 KB)",
                                                        FileEditability::BinaryOrInvalidUtf8 => "Binary",
                                                    }
                                                };

                                                pane.child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .p(px(10.0))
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
                                                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                                        .text_color(tokens.text_primary)
                                                                        .child(file.path.clone()),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .flex()
                                                                        .items_center()
                                                                        .gap(px(6.0))
                                                                        .when(is_readme, |r| {
                                                                            r.child(
                                                                                PaneButton::new(
                                                                                    "stack-readme-toggle",
                                                                                    mode_label,
                                                                                )
                                                                                .ghost()
                                                                                .compact_height()
                                                                                .on_click(cx.listener(|this, _, _, cx| {
                                                                                    this.state.update(cx, |s, _| {
                                                                                        s.stack_readme_raw_mode = !s.stack_readme_raw_mode;
                                                                                    });
                                                                                    cx.notify();
                                                                                })),
                                                                            )
                                                                        })
                                                                        .when(!is_readme, |r| {
                                                                            r.child(StatusBadge::new(
                                                                                mode_label,
                                                                                BadgeTone::Accent,
                                                                            ))
                                                                            .child(
                                                                                PaneButton::new(
                                                                                    "stack-save-file-btn",
                                                                                    "Save",
                                                                                )
                                                                                .secondary()
                                                                                .compact_height()
                                                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                                                    let payload = content_save.clone();
                                                                                    this.state.update(cx, |s, _| {
                                                                                        s.save_selected_stack_file(payload);
                                                                                    });
                                                                                    cx.notify();
                                                                                })),
                                                                            )
                                                                        }),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(12.0))
                                                                .font_family("JetBrains Mono")
                                                                .text_color(tokens.text_secondary)
                                                                .child(content),
                                                        ),
                                                )
                                            }),
                                    ),
                            )
                        }),
                )
                .into_any_element()
        })
        .into_any_element()
}

fn entry_card(
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    icon: IconName,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .p(px(12.0))
        .rounded(tokens.radius_card)
        .bg(tokens.bg_elevated)
        .border_1()
        .border_color(tokens.line_hairline)
        .cursor_pointer()
        .hover(|s| s.border_color(tokens.accent_default))
        .on_click(on_click)
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(lucide_icon(icon, px(15.0), tokens.accent_default))
                .child(
                    div()
                        .text_size(px(13.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .text_color(tokens.text_primary)
                        .child(title),
                ),
        )
        .child(
            div()
                .text_size(px(11.0))
                .text_color(tokens.text_muted)
                .child(subtitle),
        )
}
