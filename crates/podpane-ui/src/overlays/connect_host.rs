use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::components::{IconButton, PaneButton};
use crate::icons::lucide_icon;
use crate::state::{AppState, ConnectHostMode};
use crate::theme::PodpaneThemeExt;

use super::{OverlayInputs, overlay_card_shell};

pub fn render_connect_host(
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let alias_input = inputs.ssh_alias_input.clone();
    let host_input = inputs.ssh_host_input.clone();
    let port_input = inputs.ssh_port_input.clone();
    let user_input = inputs.ssh_user_input.clone();

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(560.0))
                .id("connect-host-modal")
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
                                .child("Connect Host"),
                        )
                        .child(
                            IconButton::new("close-connect-host", IconName::X).on_click(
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
                        .py(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(mode_chip(
                                    "mode-ssh",
                                    "Remote SSH",
                                    state.connect_mode == ConnectHostMode::RemoteSsh,
                                    ConnectHostMode::RemoteSsh,
                                    cx,
                                ))
                                .child(mode_chip(
                                    "mode-wsl",
                                    "WSL Distro",
                                    state.connect_mode == ConnectHostMode::WslDistro,
                                    ConnectHostMode::WslDistro,
                                    cx,
                                )),
                        )
                        .when(state.connect_mode == ConnectHostMode::RemoteSsh, |body| {
                            body.child(
                                div()
                                    .px(px(12.0))
                                    .py(px(10.0))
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
                                            .gap(px(8.0))
                                            .child(lucide_icon(
                                                IconName::FileText,
                                                px(13.0),
                                                tokens.text_secondary,
                                            ))
                                            .child(
                                                div()
                                                    .font_family("JetBrains Mono")
                                                    .text_size(px(11.0))
                                                    .text_color(tokens.text_primary)
                                                    .child(state.ssh_config_path_label.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(tokens.text_muted)
                                                    .child("optional"),
                                            ),
                                    )
                                    .when(!state.discovered_ssh_hosts.is_empty(), |strip| {
                                        strip.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .flex_wrap()
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(tokens.text_muted)
                                                        .child("Autofill:"),
                                                )
                                                .children(state.discovered_ssh_hosts.iter().take(5).map(|entry| {
                                                    let alias = entry.alias.clone();
                                                    let hostname = entry
                                                        .hostname
                                                        .clone()
                                                        .unwrap_or_else(|| entry.alias.clone());
                                                    let port = entry.port.to_string();
                                                    let user = entry
                                                        .user
                                                        .clone()
                                                        .unwrap_or_else(|| "root".to_string());
                                                    div()
                                                        .id(format!("autofill-{}", entry.alias))
                                                        .px(px(8.0))
                                                        .py(px(3.0))
                                                        .rounded(px(5.0))
                                                        .bg(tokens.bg_selected)
                                                        .border_1()
                                                        .border_color(tokens.line_hairline)
                                                        .text_size(px(11.0))
                                                        .text_color(tokens.text_primary)
                                                        .hover(|s| s.bg(tokens.bg_hover))
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.ssh_alias_input.update(cx, |i, cx| {
                                                                i.set_value(alias.clone(), window, cx);
                                                            });
                                                            this.ssh_host_input.update(cx, |i, cx| {
                                                                i.set_value(hostname.clone(), window, cx);
                                                            });
                                                            this.ssh_port_input.update(cx, |i, cx| {
                                                                i.set_value(port.clone(), window, cx);
                                                            });
                                                            this.ssh_user_input.update(cx, |i, cx| {
                                                                i.set_value(user.clone(), window, cx);
                                                            });
                                                            cx.notify();
                                                        }))
                                                        .child(entry.alias.clone())
                                                })),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(10.0))
                                    .child(labeled_field("Host Alias", Input::new(&alias_input)))
                                    .child(labeled_field("Host / IP", Input::new(&host_input)))
                                    .child(
                                        div()
                                            .w(px(76.0))
                                            .child(labeled_field("Port", Input::new(&port_input))),
                                    ),
                            )
                            .child(labeled_field("Username", Input::new(&user_input)))
                        })
                        .when(state.connect_mode == ConnectHostMode::WslDistro, |body| {
                            body.child(
                                div()
                                    .p(px(14.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_inset)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .text_size(px(12.0))
                                    .text_color(tokens.text_secondary)
                                    .child(
                                        "Local WSL2 distributions are auto-discovered in Host Switcher on Windows.",
                                    ),
                            )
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
                        .justify_end()
                        .gap(px(8.0))
                        .child(
                            PaneButton::new("connect-host-cancel", "Cancel")
                                .secondary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                })),
                        )
                        .when(state.connect_mode == ConnectHostMode::RemoteSsh, |footer| {
                            footer.child(
                                PaneButton::new("connect-host-test", "Test Connection")
                                    .secondary()
                                    .icon(IconName::ShieldCheck)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let alias =
                                            this.ssh_alias_input.read(cx).value().trim().to_string();
                                        let hostname =
                                            this.ssh_host_input.read(cx).value().trim().to_string();
                                        let port = this
                                            .ssh_port_input
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .parse::<u16>()
                                            .unwrap_or(22);
                                        let user =
                                            this.ssh_user_input.read(cx).value().trim().to_string();
                                        if !hostname.is_empty() {
                                            let final_alias = if alias.is_empty() {
                                                hostname.clone()
                                            } else {
                                                alias
                                            };
                                            let final_user = if user.is_empty() {
                                                "root".to_string()
                                            } else {
                                                user
                                            };
                                            this.state.update(cx, |s, _| {
                                                s.test_ssh_host(
                                                    final_alias,
                                                    hostname,
                                                    port,
                                                    final_user,
                                                );
                                            });
                                            cx.notify();
                                        }
                                    })),
                            )
                        })
                        .child(
                            PaneButton::new("connect-host-save", "Add Host")
                                .primary()
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let alias = this.ssh_alias_input.read(cx).value().trim().to_string();
                                    let hostname = this.ssh_host_input.read(cx).value().trim().to_string();
                                    let port = this
                                        .ssh_port_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .parse::<u16>()
                                        .unwrap_or(22);
                                    let user = this.ssh_user_input.read(cx).value().trim().to_string();
                                    if !alias.is_empty() && !hostname.is_empty() {
                                        let final_user = if user.is_empty() {
                                            "root".to_string()
                                        } else {
                                            user
                                        };
                                        this.state.update(cx, |s, _| {
                                            s.add_ssh_host(alias, hostname, port, final_user);
                                        });
                                        cx.notify();
                                    }
                                })),
                        ),
                ),
        )
        .into_any_element()
}

fn mode_chip(
    id: &'static str,
    label: &'static str,
    selected: bool,
    mode: ConnectHostMode,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .px(px(10.0))
        .py(px(5.0))
        .rounded(tokens.radius_control)
        .bg(if selected {
            tokens.bg_selected
        } else {
            tokens.bg_control
        })
        .border_1()
        .border_color(if selected {
            tokens.line_strong
        } else {
            tokens.line_hairline
        })
        .text_size(px(12.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(if selected {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.connect_mode = mode);
            cx.notify();
        }))
        .child(label)
}

fn labeled_field(label: &'static str, input: Input) -> impl IntoElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .child(label),
        )
        .child(input)
}
