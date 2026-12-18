use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::HostTransport;

use crate::components::{BadgeTone, EmptyState, IconButton, PaneButton, StatusBadge};
use crate::icons::lucide_icon;
use crate::overlays::dry_run_prune::format_bytes;
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::{OverlayInputs, overlay_card_shell};

pub fn render_browse_host_folder_modal(
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let path_input = inputs.host_browser_path_input.clone();
    let mkdir_input = inputs.host_browser_mkdir_input.clone();
    let pick_parent = state.host_browser_pick_parent_for_new_stack;

    let (host_badge, transport_hint) = match state.active_host() {
        Some(h) => {
            let kind = match &h.transport {
                HostTransport::WslDistro { distro_name, .. } => format!("WSL2 · {distro_name}"),
                HostTransport::RemoteSsh { hostname, .. } => format!("SSH · {hostname}"),
                HostTransport::LocalUnixSocket { .. } => "Local Socket".to_string(),
                HostTransport::WindowsNamedPipe { .. } => "Local Host".to_string(),
            };
            (format!("{} ({kind})", h.label), kind)
        }
        None => ("Local Filesystem".to_string(), "Local".to_string()),
    };

    let current_path = state
        .host_browser_listing
        .as_ref()
        .map_or_else(|| "~".to_string(), |l| l.current_path.clone());
    let parent_path = state
        .host_browser_listing
        .as_ref()
        .and_then(|l| l.parent_path.clone());
    let current_for_select = current_path.clone();

    let title = if pick_parent {
        "Select Parent Host Directory"
    } else {
        "Open Host Folder"
    };
    let select_label = if pick_parent {
        "Use Parent Folder"
    } else {
        "Open Stack Folder"
    };

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(660.0))
                .id("browse-host-folder-modal")
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(13.0))
                        .border_b_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .text_size(px(15.0))
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .text_color(tokens.text_primary)
                                        .child(title),
                                )
                                .child(StatusBadge::new(host_badge, BadgeTone::Accent)),
                        )
                        .child(
                            IconButton::new("close-browse-host-folder", IconName::X).on_click(
                                cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.host_browser_pick_parent_for_new_stack = false;
                                        s.close_overlay();
                                    });
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .px(px(16.0))
                        .py(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    PaneButton::new("host-browser-up-btn", "Up")
                                        .secondary()
                                        .compact_height()
                                        .icon(IconName::ArrowUp)
                                        .disabled(parent_path.is_none())
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            if let Some(p) = parent_path.clone() {
                                                this.trigger_browse_host_dir(Some(p), window, cx);
                                            }
                                        })),
                                )
                                .child(
                                    PaneButton::new("host-browser-home-btn", "~")
                                        .secondary()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.trigger_browse_host_dir(
                                                Some("~".to_string()),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(
                                    PaneButton::new("host-browser-stacks-btn", "~/stacks")
                                        .secondary()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.trigger_browse_host_dir(
                                                Some("~/stacks".to_string()),
                                                window,
                                                cx,
                                            );
                                        })),
                                )
                                .child(div().flex_1().min_w_0().child(Input::new(&path_input)))
                                .child(
                                    PaneButton::new("host-browser-go-btn", "Go")
                                        .secondary()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            let typed = this
                                                .host_browser_path_input
                                                .read(cx)
                                                .value()
                                                .trim()
                                                .to_string();
                                            let target = (!typed.is_empty()).then_some(typed);
                                            this.trigger_browse_host_dir(target, window, cx);
                                        })),
                                )
                                .child(
                                    PaneButton::new("host-browser-mkdir-toggle", "New Folder")
                                        .secondary()
                                        .compact_height()
                                        .icon(IconName::Plus)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.host_browser_mkdir_open =
                                                    !s.host_browser_mkdir_open;
                                            });
                                            this.host_browser_mkdir_input.update(cx, |i, cx| {
                                                i.set_value("", window, cx);
                                                i.focus(window, cx);
                                            });
                                            cx.notify();
                                        })),
                                ),
                        )
                        .when(state.host_browser_mkdir_open, |col| {
                            col.child(
                                div()
                                    .px(px(10.0))
                                    .py(px(8.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_inset)
                                    .border_1()
                                    .border_color(tokens.line_strong)
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(tokens.text_secondary)
                                            .child("New directory:"),
                                    )
                                    .child(div().flex_1().min_w_0().child(Input::new(&mkdir_input)))
                                    .child(
                                        PaneButton::new("host-browser-mkdir-submit", "Create")
                                            .primary()
                                            .compact_height()
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.trigger_mkdir_in_browser(window, cx);
                                            })),
                                    )
                                    .child(
                                        PaneButton::new("host-browser-mkdir-cancel", "Cancel")
                                            .secondary()
                                            .compact_height()
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.state.update(cx, |s, _| {
                                                    s.host_browser_mkdir_open = false;
                                                });
                                                cx.notify();
                                            })),
                                    ),
                            )
                        })
                        .when_some(state.host_browser_error.as_ref(), |col, err| {
                            col.child(
                                div()
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.status_rose_soft)
                                    .border_1()
                                    .border_color(tokens.status_rose)
                                    .text_size(px(12.0))
                                    .text_color(tokens.status_rose)
                                    .child(err.clone()),
                            )
                        })
                        .child(if state.host_browser_loading {
                            div()
                                .h(px(300.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(EmptyState::new(
                                    IconName::Loader,
                                    format!("Listing directories on {transport_hint}..."),
                                    "Reading directory metadata without streaming binary files.",
                                ))
                                .into_any_element()
                        } else if let Some(listing) = &state.host_browser_listing {
                            div()
                                .h(px(300.0))
                                .flex()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .h_full()
                                        .rounded(tokens.radius_control)
                                        .bg(tokens.bg_inset)
                                        .border_1()
                                        .border_color(tokens.line_hairline)
                                        .flex()
                                        .flex_col()
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h(px(30.0))
                                                .px(px(10.0))
                                                .border_b_1()
                                                .border_color(tokens.line_hairline)
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                        .text_color(tokens.text_secondary)
                                                        .child("Directories"),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(tokens.text_muted)
                                                        .child(format!(
                                                            "{} folders",
                                                            listing.directories.len()
                                                        )),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id("host-browser-dirs-scroll")
                                                .flex_1()
                                                .min_h_0()
                                                .overflow_y_scrollbar()
                                                .p(px(6.0))
                                                .flex()
                                                .flex_col()
                                                .gap(px(3.0))
                                                .when(listing.directories.is_empty(), |d| {
                                                    d.child(
                                                        div()
                                                            .p(px(12.0))
                                                            .text_size(px(12.0))
                                                            .text_color(tokens.text_muted)
                                                            .child("No subdirectories here. Click 'Open Stack Folder' to use this folder or create a new folder."),
                                                    )
                                                })
                                                .children(
                                                    listing.directories.iter().enumerate().map(
                                                        |(idx, dir)| {
                                                            let nav_path = dir.path.clone();
                                                            div()
                                                                .id(("host-browser-dir", idx))
                                                                .test_support()
                                                                .h(px(30.0))
                                                                .px(px(8.0))
                                                                .rounded(tokens.radius_control)
                                                                .flex()
                                                                .items_center()
                                                                .justify_between()
                                                                .gap(px(8.0))
                                                                .cursor_pointer()
                                                                .hover(|s| s.bg(tokens.bg_hover))
                                                                .on_click(cx.listener(
                                                                    move |this, _, window, cx| {
                                                                        this.trigger_browse_host_dir(
                                                                            Some(nav_path.clone()),
                                                                            window,
                                                                            cx,
                                                                        );
                                                                    },
                                                                ))
                                                                .child(
                                                                    div()
                                                                        .flex()
                                                                        .items_center()
                                                                        .gap(px(8.0))
                                                                        .min_w_0()
                                                                        .child(lucide_icon(
                                                                            IconName::Folder,
                                                                            px(14.0),
                                                                            if dir.has_compose {
                                                                                tokens.accent_fg
                                                                            } else {
                                                                                tokens.text_secondary
                                                                            },
                                                                        ))
                                                                        .child(
                                                                            div()
                                                                                .text_size(px(12.0))
                                                                                .font_weight(
                                                                                    gpui_kit::FontWeight::MEDIUM,
                                                                                )
                                                                                .text_color(
                                                                                    tokens.text_primary,
                                                                                )
                                                                                .truncate()
                                                                                .child(dir.name.clone()),
                                                                        ),
                                                                )
                                                                .when(dir.has_compose, |row| {
                                                                    row.child(StatusBadge::new(
                                                                        "compose",
                                                                        BadgeTone::Green,
                                                                    ))
                                                                })
                                                        },
                                                    ),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .w(px(236.0))
                                        .flex_shrink_0()
                                        .h_full()
                                        .rounded(tokens.radius_control)
                                        .bg(tokens.bg_inset)
                                        .border_1()
                                        .border_color(tokens.line_hairline)
                                        .flex()
                                        .flex_col()
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h(px(30.0))
                                                .px(px(10.0))
                                                .border_b_1()
                                                .border_color(tokens.line_hairline)
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                        .text_color(tokens.text_secondary)
                                                        .child("Files in Folder"),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(tokens.text_muted)
                                                        .child(format!("{}", listing.files.len())),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .id("host-browser-files-scroll")
                                                .flex_1()
                                                .min_h_0()
                                                .overflow_y_scrollbar()
                                                .p(px(6.0))
                                                .flex()
                                                .flex_col()
                                                .gap(px(3.0))
                                                .when(listing.files.is_empty(), |f| {
                                                    f.child(
                                                        div()
                                                            .p(px(10.0))
                                                            .text_size(px(11.0))
                                                            .text_color(tokens.text_muted)
                                                            .child("Empty folder"),
                                                    )
                                                })
                                                .children(listing.files.iter().map(|file| {
                                                    let allowed = file.guardrail.is_allowed();
                                                    let right_label = file
                                                        .guardrail
                                                        .badge_label()
                                                        .map_or_else(
                                                            || format_bytes(file.size_bytes),
                                                            str::to_string,
                                                        );
                                                    div()
                                                        .h(px(26.0))
                                                        .px(px(8.0))
                                                        .rounded(tokens.radius_control)
                                                        .when(!allowed, |el| el.opacity(0.45))
                                                        .flex()
                                                        .items_center()
                                                        .justify_between()
                                                        .gap(px(6.0))
                                                        .child(
                                                            div()
                                                                .flex()
                                                                .items_center()
                                                                .gap(px(6.0))
                                                                .min_w_0()
                                                                .child(lucide_icon(
                                                                    if allowed {
                                                                        IconName::FileText
                                                                    } else {
                                                                        IconName::Database
                                                                    },
                                                                    px(13.0),
                                                                    tokens.text_muted,
                                                                ))
                                                                .child(
                                                                    div()
                                                                        .text_size(px(11.0))
                                                                        .text_color(
                                                                            tokens.text_secondary,
                                                                        )
                                                                        .truncate()
                                                                        .child(file.name.clone()),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_family("JetBrainsMono Nerd Font")
                                                                .text_size(px(10.0))
                                                                .text_color(tokens.text_muted)
                                                                .child(right_label),
                                                        )
                                                })),
                                        )
                                        .child(
                                            div()
                                                .h(px(26.0))
                                                .px(px(10.0))
                                                .border_t_1()
                                                .border_color(tokens.line_hairline)
                                                .bg(tokens.bg_control)
                                                .flex()
                                                .items_center()
                                                .text_size(px(10.0))
                                                .text_color(tokens.text_muted)
                                                .child("Guardrail: text ≤ 256 KB only"),
                                        ),
                                )
                                .into_any_element()
                        } else {
                            div()
                                .h(px(220.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(EmptyState::new(
                                    IconName::FolderOpen,
                                    "Enter a directory path",
                                    "Type a path such as ~/stacks or /srv/stacks and click Go.",
                                ))
                                .into_any_element()
                        }),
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
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(11.0))
                                .text_color(tokens.text_muted)
                                .truncate()
                                .child(format!("Selected: {current_path}")),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    PaneButton::new("host-browser-cancel-btn", "Cancel")
                                        .secondary()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                if s.host_browser_pick_parent_for_new_stack {
                                                    s.host_browser_pick_parent_for_new_stack = false;
                                                    s.active_overlay =
                                                        crate::state::ActiveOverlay::NewComposeStack;
                                                } else {
                                                    s.close_overlay();
                                                }
                                            });
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    PaneButton::new("host-browser-select-btn", select_label)
                                        .primary()
                                        .icon(IconName::FolderOpen)
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            let chosen = if current_for_select == "~" {
                                                let typed = this
                                                    .host_browser_path_input
                                                    .read(cx)
                                                    .value()
                                                    .trim()
                                                    .to_string();
                                                if typed.is_empty() {
                                                    "~".to_string()
                                                } else {
                                                    typed
                                                }
                                            } else {
                                                current_for_select.clone()
                                            };

                                            if pick_parent {
                                                this.new_stack_parent_input.update(cx, |i, cx| {
                                                    i.set_value(chosen, window, cx);
                                                });
                                                this.state.update(cx, |s, _| {
                                                    s.host_browser_pick_parent_for_new_stack = false;
                                                    s.active_overlay =
                                                        crate::state::ActiveOverlay::NewComposeStack;
                                                });
                                                cx.notify();
                                            } else {
                                                this.trigger_open_host_stack(chosen, window, cx);
                                            }
                                        })),
                                ),
                        ),
                ),
        )
        .into_any_element()
}
