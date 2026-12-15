use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::components::{IconButton, PaneButton};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::{OverlayInputs, overlay_card_shell};

pub fn render_create_network_modal(
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let name_input = inputs.network_name_input.clone();
    let subnet_input = inputs.network_subnet_input.clone();
    let gateway_input = inputs.network_gateway_input.clone();

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(520.0))
                .id("create-network-modal")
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
                                .child("Create Network"),
                        )
                        .child(
                            IconButton::new("close-create-network", IconName::X).on_click(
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
                        .gap(px(12.0))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .child("Network Name"),
                                )
                                .child(Input::new(&name_input)),
                        )
                        .child(
                            div().flex().gap(px(6.0)).children(
                                ["bridge", "overlay", "macvlan", "ipvlan"]
                                    .into_iter()
                                    .map(|drv| {
                                        let active = state.network_create_driver == drv;
                                        div()
                                            .id(format!("net-drv-{drv}"))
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
                                                    s.network_create_driver = drv.to_string();
                                                });
                                                cx.notify();
                                            }))
                                            .child(drv)
                                    }),
                            ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(div().text_size(px(12.0)).child("Subnet CIDR"))
                                        .child(Input::new(&subnet_input)),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(div().text_size(px(12.0)).child("Gateway"))
                                        .child(Input::new(&gateway_input)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(10.0))
                                .child(toggle_chip(
                                    "net-opt-internal",
                                    "Internal only",
                                    state.network_create_internal,
                                    cx.listener(|this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.network_create_internal = !s.network_create_internal;
                                        });
                                        cx.notify();
                                    }),
                                    cx,
                                ))
                                .child(toggle_chip(
                                    "net-opt-ipv6",
                                    "Enable IPv6",
                                    state.network_create_ipv6,
                                    cx.listener(|this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.network_create_ipv6 = !s.network_create_ipv6;
                                        });
                                        cx.notify();
                                    }),
                                    cx,
                                )),
                        ),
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
                            PaneButton::new("create-network-cancel", "Cancel")
                                .secondary()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| s.close_overlay());
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("create-network-submit", "Create Network")
                                .primary()
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let name =
                                        this.network_name_input.read(cx).value().trim().to_string();
                                    let subnet = this
                                        .network_subnet_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_string();
                                    let gateway = this
                                        .network_gateway_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_string();
                                    if !name.is_empty() {
                                        this.state.update(cx, |s, _| {
                                            let driver = s.network_create_driver.clone();
                                            let internal = s.network_create_internal;
                                            let ipv6 = s.network_create_ipv6;
                                            s.create_network_now(
                                                name,
                                                driver,
                                                (!subnet.is_empty()).then_some(subnet),
                                                (!gateway.is_empty()).then_some(gateway),
                                                internal,
                                                ipv6,
                                            );
                                        });
                                        cx.notify();
                                    }
                                })),
                        ),
                ),
        )
        .into_any_element()
}

fn toggle_chip(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    cx: &gpui_kit::App,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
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
        .on_click(on_click)
        .child(if active {
            format!("✓ {label}")
        } else {
            label.to_string()
        })
}
