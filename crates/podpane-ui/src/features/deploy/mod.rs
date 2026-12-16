pub mod build_zip;
pub mod compose;
pub mod container_builder;
pub mod from_cli;
pub mod kube_play;
pub mod new_quadlet;
pub mod secrets;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};

use crate::icons::lucide_icon;
use crate::state::{AppState, DeploySubTab};
use crate::theme::PodpaneThemeExt;

pub fn render_deploy(
    state: &AppState,
    stack_editor: &Entity<TextareaState>,
    compose_new_file_input: &Entity<InputState>,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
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
                .flex_wrap()
                .child(deploy_tab_btn(
                    "deploy-tab-compose",
                    "Compose",
                    IconName::Layers,
                    state.deploy_sub_tab == DeploySubTab::Compose,
                    DeploySubTab::Compose,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-container",
                    "Container",
                    IconName::Box,
                    state.deploy_sub_tab == DeploySubTab::ContainerBuilder,
                    DeploySubTab::ContainerBuilder,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-kube",
                    "Pod & Kube",
                    IconName::Boxes,
                    state.deploy_sub_tab == DeploySubTab::PodKube,
                    DeploySubTab::PodKube,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-quadlet",
                    "Quadlet",
                    IconName::FileCode,
                    state.deploy_sub_tab == DeploySubTab::NewQuadlet,
                    DeploySubTab::NewQuadlet,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-zip",
                    "Build / ZIP",
                    IconName::Upload,
                    state.deploy_sub_tab == DeploySubTab::BuildZip,
                    DeploySubTab::BuildZip,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-cli",
                    "From CLI",
                    IconName::Terminal,
                    state.deploy_sub_tab == DeploySubTab::FromCli,
                    DeploySubTab::FromCli,
                    cx,
                ))
                .child(deploy_tab_btn(
                    "deploy-tab-secrets",
                    "Secrets",
                    IconName::KeyRound,
                    state.deploy_sub_tab == DeploySubTab::Secrets,
                    DeploySubTab::Secrets,
                    cx,
                )),
        )
        .child(match state.deploy_sub_tab {
            DeploySubTab::Compose => {
                compose::render_compose_hub(state, stack_editor, compose_new_file_input, cx)
            }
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
    icon: IconName,
    active: bool,
    tab: DeploySubTab,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    let fg = if active {
        tokens.text_primary
    } else {
        tokens.text_secondary
    };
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
        .gap(px(6.0))
        .text_size(px(12.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(fg)
        .cursor_pointer()
        .hover(|s| if active { s } else { s.bg(tokens.bg_hover) })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| {
                if tab == DeploySubTab::Compose && s.deploy_sub_tab == DeploySubTab::Compose {
                    s.selected_stack_folder = None;
                }
                s.deploy_sub_tab = tab;
            });
            cx.notify();
        }))
        .child(lucide_icon(icon, px(13.0), fg))
        .child(label)
}
