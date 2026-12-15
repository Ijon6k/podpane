use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use podpane_core::model::HostTransport;
use podpane_engine::ssh_port_forward_command;

use crate::components::{IconButton, PaneButton};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

pub fn render_port_popover(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let Some(target_id) = state.port_popover_container.as_ref() else {
        return div().into_any_element();
    };
    let Some(container) = state.containers.iter().find(|c| &c.id == target_id) else {
        return div().into_any_element();
    };

    let ssh_info = state.active_host().and_then(|h| match &h.transport {
        HostTransport::RemoteSsh {
            user,
            hostname,
            port,
            ..
        } => Some((user.clone(), hostname.clone(), *port)),
        _ => None,
    });

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(460.0))
                .id("port-forward-popover")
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
                                .child(format!("Ports · {}", container.name)),
                        )
                        .child(
                            IconButton::new("close-port-popover", IconName::X).on_click(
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
                        .gap(px(8.0))
                        .children(container.ports.iter().map(|port| {
                            let tunnel_key =
                                format!("{}:{}", container.id.as_str(), port.container_port);
                            let forwarded_local = state.active_ssh_tunnels.get(&tunnel_key).copied();
                            let local_port = if port.host_port > 0 {
                                port.host_port
                            } else {
                                port.container_port
                            };
                            let local_url = format!("http://127.0.0.1:{local_port}");
                            let ssh_cmd = ssh_info.as_ref().map(|(u, h, p)| {
                                ssh_port_forward_command(u, h, *p, local_port, port.container_port)
                            });

                            div()
                                .p(px(10.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_inset)
                                .border_1()
                                .border_color(tokens.line_hairline)
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            div()
                                                .font_family("JetBrains Mono")
                                                .text_size(px(12.0))
                                                .text_color(tokens.text_primary)
                                                .child(format!(
                                                    "{local_port}:{} / {}",
                                                    port.container_port, port.protocol
                                                )),
                                        )
                                        .when_some(forwarded_local, |col, lp| {
                                            col.child(
                                                div()
                                                    .font_family("JetBrains Mono")
                                                    .text_size(px(11.0))
                                                    .text_color(tokens.status_green)
                                                    .child(format!("Tunnel active on 127.0.0.1:{lp}")),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .when_some(ssh_cmd, |actions, cmd| {
                                            let key_clone = tunnel_key.clone();
                                            actions
                                                .child(
                                                    PaneButton::new(
                                                        format!("toggle-tunnel-{local_port}"),
                                                        if forwarded_local.is_some() {
                                                            "Stop Tunnel"
                                                        } else {
                                                            "Forward to localhost"
                                                        },
                                                    )
                                                    .secondary()
                                                    .compact_height()
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.state.update(cx, |s, _| {
                                                            if s.active_ssh_tunnels
                                                                .remove(&key_clone)
                                                                .is_none()
                                                            {
                                                                s.active_ssh_tunnels
                                                                    .insert(key_clone.clone(), local_port);
                                                            }
                                                        });
                                                        cx.notify();
                                                    })),
                                                )
                                                .child(
                                                    PaneButton::new(
                                                        format!("copy-ssh-l-{local_port}"),
                                                        "Copy ssh -L",
                                                    )
                                                    .secondary()
                                                    .compact_height()
                                                    .icon(IconName::Copy)
                                                    .on_click(move |_, _, cx| {
                                                        cx.write_to_clipboard(
                                                            ClipboardItem::new_string(cmd.clone()),
                                                        );
                                                    }),
                                                )
                                        })
                                        .when(ssh_info.is_none(), |actions| {
                                            let url_for_open = local_url.clone();
                                            actions.child(
                                                PaneButton::new(
                                                    format!("open-port-{local_port}"),
                                                    "Open localhost",
                                                )
                                                .secondary()
                                                .compact_height()
                                                .icon(IconName::ExternalLink)
                                                .on_click(move |_, _, cx| {
                                                    let _ = podpane_platform::launcher::open_external_url(
                                                        &url_for_open,
                                                    );
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(
                                                            url_for_open.clone(),
                                                        ),
                                                    );
                                                }),
                                            )
                                        }),
                                )
                        })),
                ),
        )
        .into_any_element()
}
