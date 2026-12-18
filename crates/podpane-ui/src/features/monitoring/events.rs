use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::EventSeverity;

use crate::components::{BadgeTone, EmptyState, SectionCard, StatusBadge};
use crate::state::{AppState, format_utc_hms};
use crate::theme::PodpaneThemeExt;

pub fn render_events(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let filtered: Vec<_> = state
        .engine_events
        .iter()
        .filter(|e| state.event_type_filter == "all" || e.resource_type == state.event_type_filter)
        .collect();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            SectionCard::new("Live Engine Event Stream")
                .header_right(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(event_filter_pill(
                            "evt-filter-all",
                            "All",
                            "all",
                            state.event_type_filter == "all",
                            cx,
                        ))
                        .child(event_filter_pill(
                            "evt-filter-container",
                            "Container",
                            "container",
                            state.event_type_filter == "container",
                            cx,
                        ))
                        .child(event_filter_pill(
                            "evt-filter-image",
                            "Image",
                            "image",
                            state.event_type_filter == "image",
                            cx,
                        ))
                        .child(event_filter_pill(
                            "evt-filter-volume",
                            "Volume",
                            "volume",
                            state.event_type_filter == "volume",
                            cx,
                        ))
                        .child(event_filter_pill(
                            "evt-filter-network",
                            "Network",
                            "network",
                            state.event_type_filter == "network",
                            cx,
                        ))
                        .child(event_filter_pill(
                            "evt-filter-pod",
                            "Pod",
                            "pod",
                            state.event_type_filter == "pod",
                            cx,
                        )),
                )
                .child(if filtered.is_empty() {
                    EmptyState::new(
                        IconName::Activity,
                        "No Engine Events Captured",
                        "Container, image, volume, and network lifecycle events will stream here.",
                    )
                    .into_any_element()
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .children(filtered.into_iter().enumerate().map(|(i, evt)| {
                            let tone = match evt.severity {
                                EventSeverity::Error => BadgeTone::Rose,
                                EventSeverity::Warning => BadgeTone::Amber,
                                EventSeverity::Info => BadgeTone::Accent,
                            };
                            div()
                                .id(("evt-row", i))
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_inset)
                                .border_1()
                                .border_color(tokens.line_hairline)
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(StatusBadge::new(
                                            format!("{}:{}", evt.resource_type, evt.action),
                                            tone,
                                        ))
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                                .text_color(tokens.text_primary)
                                                .child(evt.actor_name.clone()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .font_family("JetBrainsMono Nerd Font")
                                                .text_color(tokens.text_muted)
                                                .child(evt.actor_id.clone()),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_color(tokens.text_muted)
                                        .child(format_utc_hms(evt.timestamp_unix)),
                                )
                        }))
                        .into_any_element()
                }),
        )
        .into_any_element()
}

fn event_filter_pill(
    id: &'static str,
    label: &'static str,
    filter_val: &'static str,
    active: bool,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(24.0))
        .px(px(8.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_control
        })
        .border_1()
        .border_color(if active {
            tokens.accent_default
        } else {
            tokens.line_hairline
        })
        .flex()
        .items_center()
        .text_size(px(11.0))
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| {
                s.event_type_filter = filter_val.to_string();
            });
            cx.notify();
        }))
        .child(label)
}
