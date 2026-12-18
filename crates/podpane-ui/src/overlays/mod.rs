pub mod activity;
pub mod browse_host_folder;
pub mod clone_git;
pub mod command_palette;
pub mod confirm_action;
pub mod connect_host;
pub mod crash_report;
pub mod create_network;
pub mod create_pod;
pub mod create_volume;
pub mod dry_run_prune;
pub mod engine_error;
pub mod host_key_trust;
pub mod host_switcher;
pub mod import_theme;
pub mod licenses;
pub mod new_compose_stack;
pub mod port_popover;
pub mod pull_image;
pub mod safe_mode;
pub mod shortcuts;
pub mod ssh_password_prompt;
pub mod volume_backup;

use std::path::Path;

use gpui_kit::component::input::InputState;
use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement, Styled, div,
};
use podpane_platform::launcher;

use crate::state::{ActiveOverlay, AppState};
use crate::theme::PodpaneThemeExt;

#[derive(Debug, Clone)]
pub struct OverlayInputs {
    pub command_input: Entity<InputState>,
    pub ssh_alias_input: Entity<InputState>,
    pub ssh_host_input: Entity<InputState>,
    pub ssh_port_input: Entity<InputState>,
    pub ssh_user_input: Entity<InputState>,
    pub ssh_key_path_input: Entity<InputState>,
    pub ssh_passphrase_input: Entity<InputState>,
    pub ssh_password_input: Entity<InputState>,
    pub pull_image_input: Entity<InputState>,
    pub pull_platform_input: Entity<InputState>,
    pub volume_name_input: Entity<InputState>,
    pub network_name_input: Entity<InputState>,
    pub network_subnet_input: Entity<InputState>,
    pub network_gateway_input: Entity<InputState>,
    pub pod_name_input: Entity<InputState>,
    pub pod_port_input: Entity<InputState>,
    pub git_url_input: Entity<InputState>,
    pub git_branch_input: Entity<InputState>,
    pub git_target_dir_input: Entity<InputState>,
    pub theme_json_input: Entity<InputState>,
    pub registry_host_input: Entity<InputState>,
    pub registry_user_input: Entity<InputState>,
    pub registry_secret_input: Entity<InputState>,
    pub custom_accent_input: Entity<InputState>,
    pub host_rename_input: Entity<InputState>,
    pub host_browser_path_input: Entity<InputState>,
    pub host_browser_mkdir_input: Entity<InputState>,
    pub new_stack_name_input: Entity<InputState>,
    pub new_stack_parent_input: Entity<InputState>,
    pub compose_new_file_input: Entity<InputState>,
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
        .bg(cx.podpane_theme().tokens.overlay_scrim)
        .on_click(cx.listener(|this, _, window, cx| {
            let was_ssh_secret_modal = matches!(
                this.state.read(cx).active_overlay,
                ActiveOverlay::ConnectHost
                    | ActiveOverlay::EditHost
                    | ActiveOverlay::SshPasswordPrompt
            );
            this.state.update(cx, |s, _| {
                s.close_overlay();
                s.ssh_password_prompt_host_id = None;
                s.ssh_test_feedback = None;
            });
            if was_ssh_secret_modal {
                this.clear_ssh_secret_inputs(window, cx);
            }
            cx.notify();
        }));

    let content = match state.active_overlay {
        ActiveOverlay::None => return None,
        ActiveOverlay::CommandPalette => {
            command_palette::render_command_palette(state, &inputs.command_input, cx)
        }
        ActiveOverlay::HostSwitcher => host_switcher::render_host_switcher(state, inputs, cx),
        ActiveOverlay::ConnectHost => connect_host::render_connect_host(state, inputs, cx),
        ActiveOverlay::EditHost => connect_host::render_connect_host(state, inputs, cx),
        ActiveOverlay::SshPasswordPrompt => {
            ssh_password_prompt::render_ssh_password_prompt(state, inputs, cx)
        }
        ActiveOverlay::SafeModeUnlock => safe_mode::render_safe_mode_unlock(state, cx),
        ActiveOverlay::Activity => activity::render_activity_popover(state, cx),
        ActiveOverlay::EngineError => engine_error::render_engine_error_modal(state, cx),
        ActiveOverlay::HostKeyTrust => host_key_trust::render_host_key_trust_modal(state, cx),
        ActiveOverlay::PullImage => pull_image::render_pull_image_modal(state, inputs, cx),
        ActiveOverlay::CreateVolume => create_volume::render_create_volume_modal(state, inputs, cx),
        ActiveOverlay::VolumeBackupRestore => volume_backup::render_volume_backup_modal(state, cx),
        ActiveOverlay::CreateNetwork => {
            create_network::render_create_network_modal(state, inputs, cx)
        }
        ActiveOverlay::CreatePod => create_pod::render_create_pod_modal(state, inputs, cx),
        ActiveOverlay::PortForwardPopover => port_popover::render_port_popover(state, cx),
        ActiveOverlay::ConfirmAction => confirm_action::render_confirm_action_modal(state, cx),
        ActiveOverlay::CloneGitRepo => clone_git::render_clone_git_modal(state, inputs, cx),
        ActiveOverlay::BrowseHostFolder => {
            browse_host_folder::render_browse_host_folder_modal(state, inputs, cx)
        }
        ActiveOverlay::NewComposeStack => {
            new_compose_stack::render_new_compose_stack_modal(state, inputs, cx)
        }
        ActiveOverlay::DryRunPrune => dry_run_prune::render_dry_run_prune_modal(state, cx),
        ActiveOverlay::ImportThemeJson => {
            import_theme::render_import_theme_modal(state, inputs, cx)
        }
        ActiveOverlay::CrashReport => crash_report::render_crash_report_modal(state, cx),
        ActiveOverlay::KeyboardShortcuts => shortcuts::render_shortcuts_modal(state, cx),
        ActiveOverlay::ThirdPartyLicenses => licenses::render_licenses_modal(state, cx),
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

pub(crate) fn open_url_or_copy(
    url: &str,
    ok_message: &str,
    state: &Entity<AppState>,
    cx: &mut App,
) {
    match launcher::open_external_url(url) {
        Ok(()) => {
            state.update(cx, |s, _| {
                s.status_notice = Some(ok_message.to_string());
            });
        }
        Err(err) => {
            cx.write_to_clipboard(ClipboardItem::new_string(url.to_string()));
            state.update(cx, |s, _| {
                s.status_notice = Some(format!(
                    "Could not open browser ({err}); URL copied to clipboard"
                ));
            });
        }
    }
}

pub(crate) fn reveal_dir_or_copy(
    dir: &Path,
    ok_message: &str,
    state: &Entity<AppState>,
    cx: &mut App,
) {
    let _ = std::fs::create_dir_all(dir);
    match launcher::reveal_directory(dir) {
        Ok(()) => {
            state.update(cx, |s, _| {
                s.status_notice = Some(ok_message.to_string());
            });
        }
        Err(err) => {
            cx.write_to_clipboard(ClipboardItem::new_string(dir.display().to_string()));
            state.update(cx, |s, _| {
                s.status_notice = Some(format!(
                    "Could not open folder ({err}); path copied to clipboard"
                ));
            });
        }
    }
}
