use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, div, px,
};

use crate::components::{EmptyState, SectionCard};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

pub fn render_processes(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(SectionCard::new("Container Processes (`top`)").child(
            if state.top_processes.is_empty() {
                EmptyState::new(
                    IconName::Terminal,
                    "No Running Processes",
                    "Start one or more containers to inspect live PID, CPU, and command entries.",
                )
                .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .children(
                        state
                            .top_processes
                            .iter()
                            .enumerate()
                            .map(|(i, proc_entry)| {
                                div()
                                    .id(("proc-row", i))
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_inset)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.0))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                    .text_color(tokens.text_primary)
                                                    .child(proc_entry.container_name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .font_family("JetBrains Mono")
                                                    .text_color(tokens.text_muted)
                                                    .child(format!(
                                                        "PID {} · {}",
                                                        proc_entry.pid, proc_entry.user
                                                    )),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .font_family("JetBrains Mono")
                                                    .text_color(tokens.text_secondary)
                                                    .child(proc_entry.command.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.0))
                                            .text_size(px(12.0))
                                            .font_family("JetBrains Mono")
                                            .text_color(tokens.text_primary)
                                            .child(proc_entry.cpu.clone())
                                            .child(proc_entry.memory.clone()),
                                    )
                            }),
                    )
                    .into_any_element()
            },
        ))
        .into_any_element()
}
