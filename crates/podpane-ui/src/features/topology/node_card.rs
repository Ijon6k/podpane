use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_engine::{TopologyNode, TopologyNodeKind};

use crate::components::{StatusDot, StatusTone};
use crate::icons::lucide_icon;
use crate::theme::PodpaneThemeExt;

#[allow(clippy::too_many_arguments)]
pub fn render_topology_node_card(
    idx: usize,
    node: &TopologyNode,
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
    is_selected: bool,
    is_highlighted: bool,
    is_dimmed: bool,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let nid_click = node.id.clone();

    let (status_tone, icon) = match node.kind {
        TopologyNodeKind::ExternalIngress => (
            if node.active {
                StatusTone::Green
            } else {
                StatusTone::Muted
            },
            IconName::ArrowRight,
        ),
        TopologyNodeKind::Service => (
            if node.active {
                StatusTone::Green
            } else {
                StatusTone::Muted
            },
            IconName::Box,
        ),
        TopologyNodeKind::Pod => (
            if node.active {
                StatusTone::Green
            } else {
                StatusTone::Muted
            },
            IconName::Boxes,
        ),
        TopologyNodeKind::QuadletUnit => (
            if node.active {
                StatusTone::Green
            } else {
                StatusTone::Muted
            },
            IconName::Terminal,
        ),
        TopologyNodeKind::Network => (
            if node.active {
                StatusTone::Green
            } else {
                StatusTone::Muted
            },
            IconName::Network,
        ),
        TopologyNodeKind::Volume => (
            if node.active {
                StatusTone::Amber
            } else {
                StatusTone::Muted
            },
            IconName::Database,
        ),
    };

    let kind_border = match node.kind {
        TopologyNodeKind::Pod => tokens.status_amber_line,
        TopologyNodeKind::QuadletUnit => tokens.line_strong,
        _ => tokens.line_hairline,
    };
    let border_color = if is_selected {
        tokens.accent_default
    } else if is_highlighted {
        tokens.line_strong
    } else {
        kind_border
    };

    div()
        .id(("topo-node", idx))
        .test_support()
        .absolute()
        .left(px(node.x * zoom + pan_x))
        .top(px(node.y * zoom + pan_y))
        .w(px(node.width * zoom))
        .h(px(node.height * zoom))
        .px(px(12.0 * zoom))
        .py(px(10.0 * zoom))
        .rounded(tokens.radius_card)
        .bg(if is_selected {
            tokens.bg_selected
        } else {
            tokens.bg_elevated
        })
        .border_1()
        .border_color(border_color)
        .opacity(if is_dimmed { 0.42 } else { 1.0 })
        .cursor_pointer()
        .hover(|s| {
            if is_selected {
                s
            } else {
                s.bg(tokens.bg_hover).border_color(tokens.line_strong)
            }
        })
        .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.state.update(cx, |s, _| {
                if s.selected_topology_node.as_deref() == Some(nid_click.as_str()) {
                    s.selected_topology_node = None;
                } else {
                    s.selected_topology_node = Some(nid_click.clone());
                }
            });
            cx.notify();
        }))
        .flex()
        .flex_col()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .child(lucide_icon(
                            icon,
                            px((13.5 * zoom).clamp(10.0, 18.0)),
                            if is_highlighted {
                                tokens.text_primary
                            } else {
                                tokens.text_secondary
                            },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px((12.5 * zoom).clamp(10.0, 18.0)))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .truncate()
                                .child(node.label.clone()),
                        ),
                )
                .child(StatusDot::new(status_tone)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px((11.0 * zoom).clamp(9.0, 15.0)))
                        .text_color(tokens.text_muted)
                        .truncate()
                        .child(node.subtitle.clone()),
                )
                .when_some(node.mono_meta.as_ref(), |row, meta| {
                    row.child(
                        div()
                            .flex_shrink_0()
                            .font_family("JetBrainsMono Nerd Font")
                            .text_size(px((10.5 * zoom).clamp(8.5, 14.0)))
                            .text_color(tokens.text_secondary)
                            .child(meta.clone()),
                    )
                }),
        )
        .into_any_element()
}
