use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use podpane_core::model::{QuadletKind, SystemdScope};
use podpane_core::quadlet::{generate_quadlet_ini, quadlet_directory};

use crate::components::{PaneButton, SectionCard};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

pub fn render_new_quadlet(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let preview_ini = generate_quadlet_ini(&state.new_quadlet_spec);
    let ini_copy = preview_ini.clone();

    let kinds = [
        (QuadletKind::Container, ".container", "app.container"),
        (QuadletKind::Pod, ".pod", "web.pod"),
        (QuadletKind::Network, ".network", "app.network"),
        (QuadletKind::Volume, ".volume", "data.volume"),
        (QuadletKind::Kube, ".kube", "stack.kube"),
    ];

    div()
        .w_full()
        .flex()
        .items_start()
        .gap(px(14.0))
        .child(
            div().flex_1().min_w_0().child(
                SectionCard::new("Guided Quadlet Unit Builder")
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .flex_wrap()
                            .children(kinds.into_iter().map(|(kind, label, default_name)| {
                                let active = state.new_quadlet_spec.kind == kind;
                                div()
                                    .id(format!("nq-kind-{label}"))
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
                                        this.state.update(cx, |s, _| {
                                            s.new_quadlet_spec.kind = kind;
                                            s.new_quadlet_spec.file_name = default_name.to_string();
                                        });
                                        cx.notify();
                                    }))
                                    .child(label)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(6.0))
                            .child(nq_scope_btn(
                                "nq-scope-user",
                                "Rootless (~/.config/containers/systemd)",
                                state.new_quadlet_scope == SystemdScope::UserRootless,
                                SystemdScope::UserRootless,
                                cx,
                            ))
                            .child(nq_scope_btn(
                                "nq-scope-sys",
                                "Rootful (/etc/containers/systemd)",
                                state.new_quadlet_scope == SystemdScope::SystemRootful,
                                SystemdScope::SystemRootful,
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .p(px(10.0))
                            .rounded(tokens.radius_control)
                            .bg(tokens.bg_inset)
                            .font_family("JetBrainsMono Nerd Font")
                            .text_size(px(12.0))
                            .text_color(tokens.text_secondary)
                            .child(format!(
                                "Target: {}/{}",
                                quadlet_directory(state.new_quadlet_scope),
                                state.new_quadlet_spec.file_name
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .flex_wrap()
                            .child(
                                div()
                                    .id("nq-toggle-selinux")
                                    .test_support()
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .rounded(tokens.radius_control)
                                    .bg(if state.new_quadlet_spec.selinux_z_label {
                                        tokens.bg_selected
                                    } else {
                                        tokens.bg_control
                                    })
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .text_size(px(12.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.new_quadlet_spec.selinux_z_label =
                                                !s.new_quadlet_spec.selinux_z_label;
                                        });
                                        cx.notify();
                                    }))
                                    .child(if state.new_quadlet_spec.selinux_z_label {
                                        "✓ SELinux :Z Volume Label"
                                    } else {
                                        "SELinux :Z Volume Label"
                                    }),
                            )
                            .child(
                                div()
                                    .id("nq-toggle-autoupdate")
                                    .test_support()
                                    .px(px(10.0))
                                    .py(px(5.0))
                                    .rounded(tokens.radius_control)
                                    .bg(if state.new_quadlet_spec.auto_update_registry {
                                        tokens.bg_selected
                                    } else {
                                        tokens.bg_control
                                    })
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .text_size(px(12.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.new_quadlet_spec.auto_update_registry =
                                                !s.new_quadlet_spec.auto_update_registry;
                                        });
                                        cx.notify();
                                    }))
                                    .child(if state.new_quadlet_spec.auto_update_registry {
                                        "✓ AutoUpdate=registry"
                                    } else {
                                        "AutoUpdate=registry"
                                    }),
                            ),
                    )
                    .child(
                        PaneButton::new("nq-save-reload-btn", "Save Unit & Daemon Reload")
                            .primary()
                            .icon(IconName::Check)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.save_new_quadlet_and_reload();
                                });
                                cx.notify();
                            })),
                    ),
            ),
        )
        .child(
            div().w(px(400.0)).flex_shrink_0().child(
                SectionCard::new("Generated Quadlet INI")
                    .header_right(
                        PaneButton::new("nq-copy-ini", "Copy INI")
                            .secondary()
                            .compact_height()
                            .icon(IconName::Copy)
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(ini_copy.clone()));
                            }),
                    )
                    .child(
                        div()
                            .p(px(12.0))
                            .rounded(tokens.radius_control)
                            .bg(tokens.bg_inset)
                            .font_family("JetBrainsMono Nerd Font")
                            .text_size(px(12.0))
                            .text_color(tokens.text_secondary)
                            .child(preview_ini),
                    ),
            ),
        )
        .into_any_element()
}

fn nq_scope_btn(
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
            this.state.update(cx, |s, _| s.new_quadlet_scope = scope);
            cx.notify();
        }))
        .child(label)
}
