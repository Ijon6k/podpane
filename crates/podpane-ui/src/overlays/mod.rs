pub mod activity;
pub mod command_palette;
pub mod connect_host;
pub mod engine_error;
pub mod host_key_trust;
pub mod host_switcher;
pub mod safe_mode;

use gpui_kit::component::input::InputState;
use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, hsla,
};

use crate::state::{ActiveOverlay, AppState};
use crate::theme::PodpaneThemeExt;

#[derive(Debug, Clone)]
pub struct OverlayInputs {
    pub command_input: Entity<InputState>,
    pub ssh_alias_input: Entity<InputState>,
    pub ssh_host_input: Entity<InputState>,
    pub ssh_port_input: Entity<InputState>,
    pub ssh_user_input: Entity<InputState>,
}

pub fn render_active_overlay(
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> Option<AnyElement> {
    if state.active_overlay == ActiveOverlay::None {
        return None;
    }

    let backdrop = div()
        .id("overlay-backdrop")
        .absolute()
        .inset_0()
        .bg(hsla(0.0, 0.0, 0.0, 0.48))
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.update(cx, |s, _| s.close_overlay());
            cx.notify();
        }));

    let content = match state.active_overlay {
        ActiveOverlay::None => return None,
        ActiveOverlay::CommandPalette => {
            command_palette::render_command_palette(state, &inputs.command_input, cx)
        }
        ActiveOverlay::HostSwitcher => host_switcher::render_host_switcher(state, cx),
        ActiveOverlay::ConnectHost => connect_host::render_connect_host(state, inputs, cx),
        ActiveOverlay::SafeModeUnlock => safe_mode::render_safe_mode_unlock(state, cx),
        ActiveOverlay::Activity => activity::render_activity_popover(state, cx),
        ActiveOverlay::EngineError => engine_error::render_engine_error_modal(state, cx),
        ActiveOverlay::HostKeyTrust => host_key_trust::render_host_key_trust_modal(state, cx),
    };

    Some(
        div()
            .id("overlay-layer")
            .absolute()
            .inset_0()
            .child(backdrop)
            .child(content)
            .into_any_element(),
    )
}

pub(crate) fn overlay_card_shell(cx: &App, width: gpui_kit::Pixels) -> gpui_kit::Div {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .w(width)
        .rounded(tokens.radius_card)
        .bg(tokens.bg_elevated)
        .border_1()
        .border_color(tokens.line_hairline)
        .shadow_lg()
        .overflow_hidden()
        .flex()
        .flex_col()
}
