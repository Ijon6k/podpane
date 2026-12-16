pub mod canvas;

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_engine::TopologyMode;

use crate::components::{EmptyState, PaneButton};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use self::canvas::render_topology_canvas;

pub fn render_topology(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let graph = state.topology_graph();

    div()
        .size_full()
        .min_h(px(520.0))
        .relative()
        .overflow_hidden()
        .child(if graph.nodes.is_empty() {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p(px(24.0))
                .child(EmptyState::new(
                    IconName::LayoutGrid,
                    "No Topology Nodes for This Mode",
                    "Deploy a Compose stack, create a Pod, or generate a Quadlet unit to visualize live dependency paths.",
                ))
                .into_any_element()
        } else {
            render_topology_canvas(state, &graph, cx)
        })
        .child(
            div()
                .absolute()
                .top(px(14.0))
                .left(px(14.0))
                .p(px(4.0))
                .rounded(tokens.radius_card)
                .bg(tokens.bg_elevated)
                .border_1()
                .border_color(tokens.line_hairline)
                .shadow_md()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(mode_pill(
                    "topo-mode-compose",
                    "Compose",
                    state.topology_mode == TopologyMode::Compose,
                    TopologyMode::Compose,
                    cx,
                ))
                .child(mode_pill(
                    "topo-mode-pod",
                    "Pod",
                    state.topology_mode == TopologyMode::Pod,
                    TopologyMode::Pod,
                    cx,
                ))
                .child(mode_pill(
                    "topo-mode-quadlet",
                    "Quadlet",
                    state.topology_mode == TopologyMode::Quadlet,
                    TopologyMode::Quadlet,
                    cx,
                )),
        )
        .child(
            div()
                .absolute()
                .bottom(px(14.0))
                .right(px(14.0))
                .p(px(4.0))
                .rounded(tokens.radius_card)
                .bg(tokens.bg_elevated)
                .border_1()
                .border_color(tokens.line_hairline)
                .shadow_md()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    PaneButton::new("topo-zoom-out", "−")
                        .ghost()
                        .compact_height()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| s.adjust_topology_zoom(-0.25));
                            cx.notify();
                        })),
                )
                .child(
                    PaneButton::new(
                        "topo-zoom-reset",
                        format!("{:.0}%", state.topology_zoom * 100.0),
                    )
                    .secondary()
                    .compact_height()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.topology_zoom = 1.0;
                            s.topology_pan_x = 0.0;
                            s.topology_pan_y = 0.0;
                            s.selected_topology_node = None;
                        });
                        cx.notify();
                    })),
                )
                .child(
                    PaneButton::new("topo-zoom-in", "+")
                        .ghost()
                        .compact_height()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| s.adjust_topology_zoom(0.25));
                            cx.notify();
                        })),
                ),
        )
        .into_any_element()
}

fn mode_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    mode: TopologyMode,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(26.0))
        .px(px(10.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_elevated
        })
        .border_1()
        .border_color(if active {
            tokens.accent_default
        } else {
            tokens.line_hairline
        })
        .flex()
        .items_center()
        .text_size(px(12.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| {
                s.topology_mode = mode;
                s.selected_topology_node = None;
            });
            cx.notify();
        }))
        .child(label)
}
