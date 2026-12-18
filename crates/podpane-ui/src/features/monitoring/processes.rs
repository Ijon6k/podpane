use std::collections::BTreeSet;

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};

use crate::components::{EmptyState, SectionCard};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

pub fn render_processes(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let container_names: Vec<String> = state
        .top_processes
        .iter()
        .map(|p| p.container_name.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let filtered: Vec<_> = state
        .top_processes
        .iter()
        .filter(|p| {
            state
                .process_container_filter
                .as_deref()
                .is_none_or(|name| p.container_name == name)
        })
        .collect();

    let mut filter_pills: Vec<AnyElement> = vec![proc_filter_pill(
        "proc-filter-all",
        "All running",
        None,
        state.process_container_filter.is_none(),
        cx,
    )];
    for (idx, cname) in container_names.into_iter().take(6).enumerate() {
        let is_active = state.process_container_filter.as_deref() == Some(cname.as_str());
        filter_pills.push(proc_filter_pill(
            format!("proc-filter-{idx}"),
            &cname,
            Some(cname.clone()),
            is_active,
            cx,
        ));
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            SectionCard::new("Container Processes (`top`)")
                .header_right(
                    div()
                        .flex()
                        .items_center()
                        .flex_wrap()
                        .gap(px(4.0))
                        .children(filter_pills),
                )
                .child(if filtered.is_empty() {
                    EmptyState::new(
                        IconName::Terminal,
                        "No Running Processes",
                        "Start one or more containers to inspect live PID, CPU, and command entries.",
                    )
                    .into_any_element()
                } else {
                    div()
                        .w_full()
                        .rounded(tokens.radius_control)
                        .border_1()
                        .border_color(tokens.line_hairline)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .h(px(30.0))
                                .px(px(12.0))
                                .bg(tokens.bg_control)
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .text_size(px(11.0))
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(tokens.text_muted)
                                .child(div().w(px(150.0)).child("Container"))
                                .child(div().w(px(68.0)).child("PID"))
                                .child(div().w(px(72.0)).child("User"))
                                .child(div().w(px(64.0)).child("CPU"))
                                .child(div().w(px(72.0)).child("Memory"))
                                .child(div().flex_1().min_w(px(140.0)).child("Command")),
                        )
                        .children(filtered.into_iter().enumerate().map(|(i, proc_entry)| {
                            div()
                                .id(("proc-row", i))
                                .px(px(12.0))
                                .py(px(8.0))
                                .border_t_1()
                                .border_color(tokens.line_hairline)
                                .flex()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    div()
                                        .w(px(150.0))
                                        .text_size(px(12.0))
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .text_color(tokens.text_primary)
                                        .truncate()
                                        .child(proc_entry.container_name.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(68.0))
                                        .text_size(px(11.0))
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_color(tokens.text_muted)
                                        .child(proc_entry.pid.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(72.0))
                                        .text_size(px(11.0))
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_color(tokens.text_muted)
                                        .truncate()
                                        .child(proc_entry.user.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(64.0))
                                        .text_size(px(11.0))
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_color(tokens.text_primary)
                                        .child(proc_entry.cpu.clone()),
                                )
                                .child(
                                    div()
                                        .w(px(72.0))
                                        .text_size(px(11.0))
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_color(tokens.text_secondary)
                                        .child(proc_entry.memory.clone()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(140.0))
                                        .text_size(px(12.0))
                                        .font_family("JetBrainsMono Nerd Font")
                                        .text_color(tokens.text_secondary)
                                        .truncate()
                                        .child(proc_entry.command.clone()),
                                )
                        }))
                        .into_any_element()
                }),
        )
        .into_any_element()
}

fn proc_filter_pill(
    id: impl Into<gpui_kit::ElementId>,
    label: &str,
    target: Option<String>,
    active: bool,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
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
                s.process_container_filter = target.clone();
            });
            cx.notify();
        }))
        .child(label.to_string())
        .into_any_element()
}
