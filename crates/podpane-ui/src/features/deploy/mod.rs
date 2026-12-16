pub mod build_zip;
pub mod compose;
pub mod container_builder;
pub mod from_cli;
pub mod kube_play;
pub mod new_quadlet;
pub mod secrets;

use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};

use crate::state::{AppState, DeploySubTab};
use crate::theme::PodpaneThemeExt;

pub fn render_deploy(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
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
                .child(deploy_tab_btn(
                    "deploy-tab-compose",
                    "Compose",
                    state.deploy_sub_tab == DeploySubTab::Compose,
                    DeploySubTab::Compose,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-container",
                    "Container",
                    state.deploy_sub_tab == DeploySubTab::ContainerBuilder,
                    DeploySubTab::ContainerBuilder,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-kube",
                    "Pod & Kube",
                    state.deploy_sub_tab == DeploySubTab::PodKube,
                    DeploySubTab::PodKube,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-quadlet",
                    "Quadlet",
                    state.deploy_sub_tab == DeploySubTab::NewQuadlet,
                    DeploySubTab::NewQuadlet,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-zip",
                    "Build / ZIP",
                    state.deploy_sub_tab == DeploySubTab::BuildZip,
                    DeploySubTab::BuildZip,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-cli",
                    "From CLI",
                    state.deploy_sub_tab == DeploySubTab::FromCli,
                    DeploySubTab::FromCli,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-secrets",
                    "Secrets",
                    state.deploy_sub_tab == DeploySubTab::Secrets,
                    DeploySubTab::Secrets,
                    cx,
                )),
        )
        .child(match state.deploy_sub_tab {
            DeploySubTab::Compose => compose::render_compose_hub(state, cx),
            DeploySubTab::ContainerBuilder => {
                container_builder::render_container_builder(state, cx)
            }
            DeploySubTab::PodKube => kube_play::render_kube_play(state, cx),
            DeploySubTab::NewQuadlet => new_quadlet::render_new_quadlet(state, cx),
            DeploySubTab::BuildZip => build_zip::render_build_zip(state, cx),
            DeploySubTab::FromCli => from_cli::render_from_cli(state, cx),
            DeploySubTab::Secrets => secrets::render_secrets_manager(state, cx),
        })
        .into_any_element()
}

fn deploy_tab_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    tab: DeploySubTab,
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
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.deploy_sub_tab = tab);
            cx.notify();
        }))
        .child(label)
}
