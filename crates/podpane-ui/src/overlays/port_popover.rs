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
            overlay_card_shell(cx, px(520.0))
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
                            // On a remote host, published container traffic is exposed on `port.host_port`.
                            // Falling back to `port.container_port` only makes sense when `host_port == 0`.
                            let remote_target_port = if port.host_port > 0 {
                                port.host_port
                            } else {
                                port.container_port
                            };
                            let tunnel_key = format!(
                                "{}:{}:{}",
                                container.id.as_str(),
                                remote_target_port,
                                port.container_port
                            );
                            let active_tunnel = state.active_ssh_tunnels.get(&tunnel_key).cloned();
                            let local_port = active_tunnel
                                .as_ref()
                                .map_or(remote_target_port, |info| info.local_port);
                            let local_url = format!("http://127.0.0.1:{local_port}");
                            let ssh_cmd = ssh_info.as_ref().map(|(u, h, p)| {
                                ssh_port_forward_command(
                                    u,
                                    h,
                                    *p,
                                    local_port,
                                    remote_target_port,
                                )
                            });
                            let container_name = container.name.clone();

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
                                                .font_family("JetBrainsMono Nerd Font")
                                                .text_size(px(12.0))
                                                .text_color(tokens.text_primary)
                                                .child(format!(
                                                    "{remote_target_port}:{} / {}",
                                                    port.container_port, port.protocol
                                                )),
                                        )
                                        .when_some(active_tunnel.clone(), |col, info| {
                                            col.child(
                                                div()
                                                    .font_family("JetBrainsMono Nerd Font")
                                                    .text_size(px(11.0))
                                                    .text_color(tokens.status_green)
                                                    .child(format!(
                                                        "Tunnel active on 127.0.0.1:{} → remote :{}",
                                                        info.local_port, info.remote_port
                                                    )),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.0))
                                        .when_some(ssh_cmd, |actions, cmd| {
                                            let key_toggle = tunnel_key.clone();
                                            let cname = container_name.clone();
                                            let url_open = local_url.clone();
                                            let is_active = active_tunnel.is_some();

                                            actions
                                                .when(is_active, |row| {
                                                    let u = url_open.clone();
                                                    row.child(
                                                        PaneButton::new(
                                                            format!("open-tunnel-{remote_target_port}"),
                                                            "Open",
                                                        )
                                                        .primary()
                                                        .compact_height()
                                                        .icon(IconName::ExternalLink)
                                                        .on_click(move |_, _, cx| {
                                                            let _ = podpane_platform::launcher::open_external_url(&u);
                                                            cx.write_to_clipboard(
                                                                ClipboardItem::new_string(u.clone()),
                                                            );
                                                        }),
                                                    )
                                                })
                                                .child(
                                                    PaneButton::new(
                                                        format!("toggle-tunnel-{remote_target_port}"),
                                                        if is_active {
                                                            "Stop Tunnel"
                                                        } else {
                                                            "Forward to localhost"
                                                        },
                                                    )
                                                    .secondary()
                                                    .compact_height()
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        if is_active {
                                                            this.trigger_stop_ssh_tunnel(
                                                                key_toggle.clone(),
                                                                cx,
                                                            );
                                                        } else {
                                                            this.trigger_start_ssh_tunnel(
                                                                key_toggle.clone(),
                                                                cname.clone(),
                                                                remote_target_port,
                                                                remote_target_port,
                                                                cx,
                                                            );
                                                        }
                                                    })),
                                                )
                                                .child(
                                                    PaneButton::new(
                                                        format!("copy-ssh-l-{remote_target_port}"),
                                                        "Copy ssh -L",
                                                    )
                                                    .secondary()
                                                    .compact_height()
                                                    .icon(IconName::Copy)
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        cx.write_to_clipboard(
                                                            ClipboardItem::new_string(cmd.clone()),
                                                        );
                                                        this.state.update(cx, |s, _| {
                                                            s.status_notice = Some(format!("Copied: {cmd}"));
                                                        });
                                                        cx.notify();
                                                    })),
                                                )
                                        })
                                        .when(ssh_info.is_none(), |actions| {
                                            let url_for_open = local_url.clone();
                                            actions.child(
                                                PaneButton::new(
                                                    format!("open-port-{remote_target_port}"),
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
