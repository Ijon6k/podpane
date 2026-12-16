pub mod events;
pub mod processes;
pub mod storage;
pub mod workloads;

use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};

use crate::state::{AppState, MonitoringSubTab};
use crate::theme::PodpaneThemeExt;

pub fn render_monitoring(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(mon_tab_btn(
                    "mon-tab-workloads",
                    "Workloads",
                    state.monitoring_sub_tab == MonitoringSubTab::Workloads,
                    MonitoringSubTab::Workloads,
                    cx,
                ))
                .child(mon_tab_btn(
                    "mon-tab-storage",
                    "Storage & Prune",
                    state.monitoring_sub_tab == MonitoringSubTab::StoragePrune,
                    MonitoringSubTab::StoragePrune,
                    cx,
                ))
                .child(mon_tab_btn(
                    "mon-tab-processes",
                    "Processes",
                    state.monitoring_sub_tab == MonitoringSubTab::Processes,
                    MonitoringSubTab::Processes,
                    cx,
                ))
                .child(mon_tab_btn(
                    "mon-tab-events",
                    "Engine Events",
                    state.monitoring_sub_tab == MonitoringSubTab::Events,
                    MonitoringSubTab::Events,
                    cx,
                )),
        )
        .child(match state.monitoring_sub_tab {
            MonitoringSubTab::Workloads => workloads::render_workloads(state, cx),
            MonitoringSubTab::StoragePrune => storage::render_storage_prune(state, cx),
            MonitoringSubTab::Processes => processes::render_processes(state, cx),
            MonitoringSubTab::Events => events::render_events(state, cx),
        })
        .into_any_element()
}

fn mon_tab_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    tab: MonitoringSubTab,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(28.0))
        .px(px(10.0))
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
        .flex()
        .items_center()
        .text_size(px(12.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.monitoring_sub_tab = tab);
            cx.notify();
        }))
        .child(label)
}
