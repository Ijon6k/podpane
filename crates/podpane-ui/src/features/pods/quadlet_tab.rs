use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use podpane_core::model::{LingerStatus, QuadletKind, SystemdActiveState, SystemdScope};
use podpane_core::quadlet::quadlet_directory;
use podpane_engine::SystemdAction;

use crate::components::{BadgeTone, PaneButton, SectionCard, StatusBadge, StatusDot, StatusTone};
use crate::state::{AppRoute, AppState, DeploySubTab, QuadletInspectorTab};
use crate::theme::PodpaneThemeExt;

pub fn render_quadlet_tab(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let scope = state.quadlet_scope;
    let filtered_units: Vec<_> = state.quadlets.iter().filter(|q| q.scope == scope).collect();
    let selected = state
        .selected_quadlet
        .as_deref()
        .and_then(|name| state.quadlets.iter().find(|q| q.file_name == name))
        .or_else(|| filtered_units.first().copied());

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
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(scope_btn(
                            "quadlet-scope-user",
                            "Rootless (user)",
                            scope == SystemdScope::UserRootless,
                            SystemdScope::UserRootless,
                            cx,
                        ))
                        .child(scope_btn(
                            "quadlet-scope-system",
                            "Rootful (system)",
                            scope == SystemdScope::SystemRootful,
                            SystemdScope::SystemRootful,
                            cx,
                        ))
                        .child(render_linger_pill(state.linger_status, cx)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            PaneButton::new("quadlet-daemon-reload", "Daemon Reload")
                                .secondary()
                                .compact_height()
                                .icon(IconName::RotateCw)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.run_systemd_action(SystemdAction::DaemonReload, None);
                                    });
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("quadlet-new-unit", "New Unit")
                                .primary()
                                .compact_height()
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.deploy_sub_tab = DeploySubTab::NewQuadlet;
                                        s.navigate(AppRoute::Deploy);
                                    });
                                    cx.notify();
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
                    div().w(px(330.0)).flex_shrink_0().child(
                        SectionCard::new(format!("Units ({})", quadlet_directory(scope)))
                            .when(filtered_units.is_empty(), |card| {
                                card.child(
                                    div()
                                        .py(px(12.0))
                                        .text_size(px(12.0))
                                        .text_color(tokens.text_muted)
                                        .child("No Quadlet units discovered in this scope."),
                                )
                            })
                            .children(filtered_units.into_iter().map(|unit| {
                                let is_sel =
                                    selected.is_some_and(|s| s.file_name == unit.file_name);
                                let fname = unit.file_name.clone();
                                let tone = match unit.active_state {
                                    SystemdActiveState::ActiveRunning
                                    | SystemdActiveState::ActiveExited => StatusTone::Green,
                                    SystemdActiveState::Failed => StatusTone::Rose,
                                    _ => StatusTone::Muted,
                                };
                                let ext_badge = match unit.kind {
                                    QuadletKind::Container => ".container",
                                    QuadletKind::Pod => ".pod",
                                    QuadletKind::Network => ".network",
                                    QuadletKind::Volume => ".volume",
                                    QuadletKind::Kube => ".kube",
                                };
                                div()
                                    .id(format!("quadlet-item-{}", unit.file_name))
                                    .test_support()
                                    .px(px(10.0))
                                    .py(px(8.0))
                                    .rounded(tokens.radius_control)
                                    .bg(if is_sel {
                                        tokens.bg_selected
                                    } else {
                                        tokens.bg_control
                                    })
                                    .border_1()
                                    .border_color(if is_sel {
                                        tokens.line_strong
                                    } else {
                                        tokens.line_hairline
                                    })
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.selected_quadlet = Some(fname.clone());
                                        });
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .child(StatusDot::new(tone))
                                                    .child(
                                                        div()
                                                            .text_size(px(13.0))
                                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                            .child(unit.file_name.clone()),
                                                    ),
                                            )
                                            .child(StatusBadge::new(ext_badge, BadgeTone::Neutral)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .font_family("JetBrainsMono Nerd Font")
                                                    .text_size(px(11.0))
                                                    .text_color(tokens.text_muted)
                                                    .child(format!("-> {}", unit.service_name)),
                                            )
                                            .when(unit.needs_reload, |r| {
                                                r.child(StatusBadge::new(
                                                    "Needs reload",
                                                    BadgeTone::Amber,
                                                ))
                                            }),
                                    )
                            })),
                    ),
                )
                .child(div().flex_1().min_w_0().child(match selected {
                    Some(unit) => {
                        let svc = unit.service_name.clone();
                        let fname = unit.file_name.clone();
                        let src_text = state
                            .quadlet_sources
                            .get(&fname)
                            .cloned()
                            .unwrap_or_else(|| format!("# Source unavailable for {fname}"));
                        let gen_text = state
                            .quadlet_generated
                            .get(&fname)
                            .cloned()
                            .unwrap_or_else(|| format!("# Run daemon-reload to view generated {svc}"));
                        let copy_gen = gen_text.clone();
                        let pid_text = unit
                            .main_pid
                            .map_or_else(|| "PID —".to_string(), |p| format!("PID {p}"));

                        SectionCard::new(format!("{} · {pid_text}", unit.service_name))
                            .header_right(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        PaneButton::new("unit-start-btn", "Start")
                                            .secondary()
                                            .compact_height()
                                            .on_click(cx.listener({
                                                let sname = svc.clone();
                                                move |this, _, _, cx| {
                                                    this.state.update(cx, |s, _| {
                                                        s.run_systemd_action(
                                                            SystemdAction::Start,
                                                            Some(&sname),
                                                        );
                                                    });
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .child(
                                        PaneButton::new("unit-stop-btn", "Stop")
                                            .secondary()
                                            .compact_height()
                                            .on_click(cx.listener({
                                                let sname = svc.clone();
                                                move |this, _, _, cx| {
                                                    this.state.update(cx, |s, _| {
                                                        s.run_systemd_action(
                                                            SystemdAction::Stop,
                                                            Some(&sname),
                                                        );
                                                    });
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .child(
                                        PaneButton::new("unit-restart-btn", "Restart")
                                            .secondary()
                                            .compact_height()
                                            .on_click(cx.listener({
                                                let sname = svc;
                                                move |this, _, _, cx| {
                                                    this.state.update(cx, |s, _| {
                                                        s.run_systemd_action(
                                                            SystemdAction::Restart,
                                                            Some(&sname),
                                                        );
                                                    });
                                                    cx.notify();
                                                }
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .child(inspector_tab(
                                        "q-insp-src",
                                        "Source",
                                        state.quadlet_inspector_tab == QuadletInspectorTab::Source,
                                        QuadletInspectorTab::Source,
                                        cx,
                                    ))
                                    .child(inspector_tab(
                                        "q-insp-gen",
                                        "Generated (.service)",
                                        state.quadlet_inspector_tab == QuadletInspectorTab::Generated,
                                        QuadletInspectorTab::Generated,
                                        cx,
                                    ))
                                    .child(inspector_tab(
                                        "q-insp-jnl",
                                        "journalctl",
                                        state.quadlet_inspector_tab == QuadletInspectorTab::Journalctl,
                                        QuadletInspectorTab::Journalctl,
                                        cx,
                                    )),
                            )
                            .child(match state.quadlet_inspector_tab {
                                QuadletInspectorTab::Source => div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .p(px(10.0))
                                            .rounded(tokens.radius_control)
                                            .bg(tokens.bg_inset)
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_size(px(12.0))
                                            .text_color(tokens.text_secondary)
                                            .child(src_text),
                                    )
                                    .child(
                                        PaneButton::new(
                                            "unit-save-reload-btn",
                                            "Save & Daemon Reload",
                                        )
                                        .primary()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.save_new_quadlet_and_reload();
                                            });
                                            cx.notify();
                                        })),
                                    )
                                    .into_any_element(),
                                QuadletInspectorTab::Generated => div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .p(px(10.0))
                                            .rounded(tokens.radius_control)
                                            .bg(tokens.bg_inset)
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_size(px(12.0))
                                            .text_color(tokens.text_secondary)
                                            .child(gen_text),
                                    )
                                    .child(
                                        PaneButton::new("unit-copy-gen-btn", "Copy Generated Unit")
                                            .secondary()
                                            .compact_height()
                                            .icon(IconName::Copy)
                                            .on_click(move |_, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    copy_gen.clone(),
                                                ));
                                            }),
                                    )
                                    .into_any_element(),
                                QuadletInspectorTab::Journalctl => render_journal_panel(state, cx),
                            })
                            .into_any_element()
                    }
                    None => SectionCard::new("Unit Inspector")
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(tokens.text_muted)
                                .child("Select a Quadlet unit on the left to inspect or view journalctl output."),
                        )
                        .into_any_element(),
                })),
        )
        .into_any_element()
}

pub fn render_systemd_logs_only(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    SectionCard::new("Systemd Journal Stream (journalctl)")
        .child(render_journal_panel(state, cx))
        .into_any_element()
}

fn render_journal_panel(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let needle = &state.journal_severity_filter;

    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().flex().gap(px(4.0)).children(
                    ["all", "info", "warn", "err"].into_iter().map(|sev| {
                        let active = state.journal_severity_filter == sev;
                        div()
                            .id(format!("jnl-sev-{sev}"))
                            .test_support()
                            .px(px(8.0))
                            .py(px(3.0))
                            .rounded(tokens.radius_kbd)
                            .bg(if active {
                                tokens.bg_selected
                            } else {
                                tokens.bg_control
                            })
                            .text_size(px(11.0))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.journal_severity_filter = sev.to_string();
                                });
                                cx.notify();
                            }))
                            .child(sev)
                    }),
                ))
                .child(
                    PaneButton::new("jnl-clear-btn", "Clear")
                        .secondary()
                        .compact_height()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| s.journal_lines.clear());
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .p(px(10.0))
                .rounded(tokens.radius_control)
                .bg(tokens.bg_inset)
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .flex()
                .flex_col()
                .gap(px(3.0))
                .children(
                    state
                        .journal_lines
                        .iter()
                        .map(String::as_str)
                        .filter(|line| {
                            needle == "all"
                                || line.to_ascii_lowercase().contains(&format!("[{needle}]"))
                        })
                        .map(|line| {
                            let color = if line.contains("[err]") {
                                tokens.status_rose
                            } else if line.contains("[warn]") {
                                tokens.status_amber
                            } else {
                                tokens.text_secondary
                            };
                            div().text_color(color).child(line.to_string())
                        }),
                ),
        )
        .into_any_element()
}

fn render_linger_pill(status: LingerStatus, cx: &gpui_kit::App) -> AnyElement {
    let (label, tone) = match status {
        LingerStatus::Enabled => ("Linger: Enabled", BadgeTone::Green),
        LingerStatus::Disabled => ("Linger: Disabled", BadgeTone::Amber),
        LingerStatus::Unknown => ("Linger: Unknown", BadgeTone::Neutral),
    };
    let pill = StatusBadge::new(label, tone);
    if status == LingerStatus::Disabled {
        return div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(pill)
            .child(
                PaneButton::new("copy-linger-fix", "Copy enable-linger")
                    .secondary()
                    .compact_height()
                    .icon(IconName::Copy)
                    .on_click(|_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            "loginctl enable-linger $USER".to_string(),
                        ));
                    }),
            )
            .into_any_element();
    }
    let _ = cx;
    pill.into_any_element()
}

fn scope_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    scope: SystemdScope,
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
            this.state.update(cx, |s, _| s.quadlet_scope = scope);
            cx.notify();
        }))
        .child(label)
}

fn inspector_tab(
    id: &'static str,
    label: &'static str,
    active: bool,
    tab: QuadletInspectorTab,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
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
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.quadlet_inspector_tab = tab);
            cx.notify();
        }))
        .child(label)
}
