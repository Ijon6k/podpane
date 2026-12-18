use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use podpane_core::model::{NetworkDriver, NetworkId, NetworkSummary};

use crate::components::{
    EmptyState, IconButton, PaneButton, SectionCard, render_search_filter_bar,
};
use crate::state::{ActiveOverlay, AppState, ConfirmActionKind};
use crate::theme::PodpaneThemeExt;

const MAX_RENDERED_NETWORKS: usize = 120;

pub fn render_networks(
    state: &AppState,
    search_input: &Entity<InputState>,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    if let Some(net_id) = &state.inspected_network
        && let Some(network) = state.networks.iter().find(|n| &n.id == net_id)
    {
        return render_network_detail(network, cx);
    }

    let tokens = cx.podpane_theme().tokens.clone();
    let filtered = state.filtered_networks();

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
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(tokens.text_muted)
                        .child(format!("{} container networks", state.networks.len())),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(render_search_filter_bar(
                            "net-search-input",
                            search_input,
                            !state.network_search.trim().is_empty(),
                            cx,
                        ))
                        .child(
                            PaneButton::new("networks-create-btn", "Create Network")
                                .primary()
                                .compact_height()
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.active_overlay = ActiveOverlay::CreateNetwork;
                                    });
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .when(filtered.is_empty(), |col| {
            col.child(
                EmptyState::new(
                    IconName::Network,
                    "No networks found",
                    "Create a bridge, overlay, or macvlan network for your workloads.",
                )
                .action(
                    PaneButton::new("net-empty-create", "Create Network")
                        .primary()
                        .icon(IconName::Plus)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| {
                                s.active_overlay = ActiveOverlay::CreateNetwork;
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
                            .child(div().flex_1().child("Network"))
                            .child(div().w(px(90.0)).child("Driver"))
                            .child(div().w(px(140.0)).child("Subnet"))
                            .child(div().w(px(120.0)).child("Gateway"))
                            .child(div().w(px(74.0)).child("Scope"))
                            .child(div().w(px(80.0)).child("Containers"))
                            .child(div().w(px(64.0)).child("Actions")),
                    )
                    .children(
                        filtered
                            .into_iter()
                            .take(MAX_RENDERED_NETWORKS)
                            .map(|net| render_network_row(net, cx)),
                    ),
            )
        })
        .into_any_element()
}

fn render_network_row(net: &NetworkSummary, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let is_builtin = matches!(net.name.as_str(), "bridge" | "host" | "none" | "podman");
    let first_ipam = net.ipam.first();
    let subnet = first_ipam
        .and_then(|i| i.subnet.as_deref())
        .unwrap_or("—")
        .to_string();
    let gateway = first_ipam
        .and_then(|i| i.gateway.as_deref())
        .unwrap_or("—")
        .to_string();

    let id_inspect = net.id.clone();
    let id_rm = net.id.clone();
    let name_rm = net.name.clone();

    div()
        .id(format!("net-row-{}", net.id.0))
        .test_support()
        .h(tokens.row_height)
        .px(px(12.0))
        .border_t_1()
        .border_color(tokens.line_hairline)
        .flex()
        .items_center()
        .gap(px(10.0))
        .hover(|s| s.bg(tokens.bg_hover))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state
                .update(cx, |s, _| s.inspected_network = Some(id_inspect.clone()));
            cx.notify();
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(tokens.text_primary)
                .truncate()
                .child(net.name.clone()),
        )
        .child(
            div()
                .w(px(90.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .child(driver_label(&net.driver)),
        )
        .child(
            div()
                .w(px(140.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .child(subnet),
        )
        .child(
            div()
                .w(px(120.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_muted)
                .child(gateway),
        )
        .child(
            div()
                .w(px(74.0))
                .text_size(px(12.0))
                .text_color(tokens.text_secondary)
                .child(net.scope.clone()),
        )
        .child(
            div()
                .w(px(80.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(12.0))
                .text_color(tokens.text_secondary)
                .child(net.attached.len().to_string()),
        )
        .child(div().w(px(64.0)).when(!is_builtin, |box_el| {
            box_el.child(
                IconButton::new(format!("net-rm-{}", net.id.0), IconName::Trash).on_click(
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.state.update(cx, |s, _| {
                            s.pending_confirm = Some(ConfirmActionKind::RemoveNetwork {
                                id: id_rm.clone(),
                                name: name_rm.clone(),
                            });
                            s.active_overlay = ActiveOverlay::ConfirmAction;
                        });
                        cx.notify();
                    }),
                ),
            )
        }))
        .into_any_element()
}

fn render_network_detail(
    network: &NetworkSummary,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let net_id: NetworkId = network.id.clone();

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
                    PaneButton::new("net-back-btn", "Networks")
                        .secondary()
                        .compact_height()
                        .icon(IconName::ArrowLeft)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| s.inspected_network = None);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(network.name.clone()),
                ),
        )
        .child(
            SectionCard::new("Metadata & IPAM").child(
                div()
                    .font_family("JetBrainsMono Nerd Font")
                    .text_size(px(12.0))
                    .child(format!(
                        "ID: {} · Driver: {} · Internal: {} · IPv6: {}",
                        network.id.0,
                        driver_label(&network.driver),
                        network.internal,
                        network.ipv6_enabled
                    )),
            ),
        )
        .child(
            SectionCard::new("Attached Containers").children(network.attached.iter().map(|ep| {
                let nid = net_id.clone();
                let cid = podpane_core::model::ContainerId::new(ep.container_id.clone());
                div()
                    .px(px(10.0))
                    .py(px(8.0))
                    .rounded(tokens.radius_control)
                    .bg(tokens.bg_inset)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(13.0)).child(ep.container_name.clone()))
                            .child(
                                div()
                                    .font_family("JetBrainsMono Nerd Font")
                                    .text_size(px(11.0))
                                    .text_color(tokens.text_muted)
                                    .child(format!(
                                        "{} · {}",
                                        ep.ipv4_address.as_deref().unwrap_or("—"),
                                        ep.mac_address.as_deref().unwrap_or("—")
                                    )),
                            ),
                    )
                    .child(
                        PaneButton::new(format!("net-disc-{}", ep.container_id), "Disconnect")
                            .secondary()
                            .compact_height()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    if let (Some(host), Some(engine)) =
                                        (s.active_host().cloned(), s.engine.clone())
                                    {
                                        let _ = engine.disconnect_network(&host, &nid, &cid);
                                        s.refresh_active_host();
                                    }
                                });
                                cx.notify();
                            })),
                    )
            })),
        )
        .into_any_element()
}

fn driver_label(driver: &NetworkDriver) -> String {
    match driver {
        NetworkDriver::Bridge => "bridge".to_string(),
        NetworkDriver::Host => "host".to_string(),
        NetworkDriver::None => "none".to_string(),
        NetworkDriver::Overlay => "overlay".to_string(),
        NetworkDriver::Macvlan => "macvlan".to_string(),
        NetworkDriver::Ipvlan => "ipvlan".to_string(),
        NetworkDriver::Custom(name) => name.clone(),
    }
}
