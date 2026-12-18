use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};
use podpane_core::model::{HostProfile, SshAuthMethod};
use zeroize::Zeroizing;

use crate::components::{IconButton, PaneButton};
use crate::icons::lucide_icon;
use crate::state::{ActiveOverlay, AppState, ConnectHostMode};
use crate::theme::PodpaneThemeExt;

use super::{OverlayInputs, overlay_card_shell};

pub fn render_connect_host(
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let editing_host = (state.active_overlay == ActiveOverlay::EditHost)
        .then(|| {
            state
                .editing_host_id
                .as_ref()
                .and_then(|id| state.hosts.iter().find(|h| &h.id == id))
        })
        .flatten();
    let is_editing = editing_host.is_some();
    let editing_is_remote = editing_host.is_some_and(HostProfile::is_remote_ssh);
    let name_input = inputs.host_rename_input.clone();
    let alias_input = inputs.ssh_alias_input.clone();
    let host_input = inputs.ssh_host_input.clone();
    let port_input = inputs.ssh_port_input.clone();
    let user_input = inputs.ssh_user_input.clone();
    let key_path_input = inputs.ssh_key_path_input.clone();
    let passphrase_input = inputs.ssh_passphrase_input.clone();
    let password_input = inputs.ssh_password_input.clone();

    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            overlay_card_shell(cx, px(580.0))
                .id("connect-host-modal")
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(14.0))
                        .border_b_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(15.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .child(if is_editing { "Edit Host" } else { "Connect Host" }),
                        )
                        .child(
                            IconButton::new("close-connect-host", IconName::X).on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.clear_ssh_secret_inputs(window, cx);
                                    this.state.update(cx, |s, _| {
                                        s.close_overlay();
                                        s.ssh_test_feedback = None;
                                    });
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .when(!is_editing, |body| {
                            body.child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .child(mode_chip(
                                        "mode-ssh",
                                        "Remote SSH",
                                        state.connect_mode == ConnectHostMode::RemoteSsh,
                                        ConnectHostMode::RemoteSsh,
                                        cx,
                                    ))
                                    .child(mode_chip(
                                        "mode-wsl",
                                        "WSL Distro",
                                        state.connect_mode == ConnectHostMode::WslDistro,
                                        ConnectHostMode::WslDistro,
                                        cx,
                                    )),
                            )
                        })
                        .when(is_editing && !editing_is_remote, |body| {
                            body.child(labeled_field(
                                "Display Name *",
                                Input::new(&name_input),
                            ))
                        })
                        .when(state.connect_mode == ConnectHostMode::RemoteSsh, |body| {
                            body.when(is_editing, |body| {
                                body.child(labeled_field(
                                    "Display Name *",
                                    Input::new(&name_input),
                                ))
                            })
                            .when(!is_editing, |body| {
                                body.child(
                                div()
                                    .px(px(12.0))
                                    .py(px(10.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_inset)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.0))
                                            .child(lucide_icon(
                                                IconName::FileText,
                                                px(13.0),
                                                tokens.text_secondary,
                                            ))
                                            .child(
                                                div()
                                                    .font_family("JetBrainsMono Nerd Font")
                                                    .text_size(px(11.0))
                                                    .text_color(tokens.text_primary)
                                                    .child(state.ssh_config_path_label.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.0))
                                                    .text_color(tokens.text_muted)
                                                    .child("optional"),
                                            ),
                                    )
                                    .when(!state.discovered_ssh_hosts.is_empty(), |strip| {
                                        strip.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(6.0))
                                                .flex_wrap()
                                                .child(
                                                    div()
                                                        .text_size(px(11.0))
                                                        .text_color(tokens.text_muted)
                                                        .child("Autofill:"),
                                                )
                                                .children(state.discovered_ssh_hosts.iter().take(5).map(|entry| {
                                                    let alias = entry.alias.clone();
                                                    let hostname = entry
                                                        .hostname
                                                        .clone()
                                                        .unwrap_or_else(|| entry.alias.clone());
                                                    let port = entry.port.to_string();
                                                    let user = entry
                                                        .user
                                                        .clone()
                                                        .unwrap_or_else(|| "root".to_string());
                                                    let identity_file = entry
                                                        .identity_file
                                                        .as_ref()
                                                        .map(|p| p.display().to_string());
                                                    div()
                                                        .id(format!("autofill-{}", entry.alias))
                                                        .test_support()
                                                        .px(px(8.0))
                                                        .py(px(3.0))
                                                        .rounded(px(5.0))
                                                        .bg(tokens.bg_selected)
                                                        .border_1()
                                                        .border_color(tokens.line_hairline)
                                                        .text_size(px(11.0))
                                                        .text_color(tokens.text_primary)
                                                        .cursor_pointer()
                                                        .hover(|s| s.bg(tokens.bg_hover))
                                                        .on_click(cx.listener(move |this, _, window, cx| {
                                                            this.ssh_alias_input.update(cx, |i, cx| {
                                                                i.set_value(alias.clone(), window, cx);
                                                            });
                                                            this.ssh_host_input.update(cx, |i, cx| {
                                                                i.set_value(hostname.clone(), window, cx);
                                                            });
                                                            this.ssh_port_input.update(cx, |i, cx| {
                                                                i.set_value(port.clone(), window, cx);
                                                            });
                                                            this.ssh_user_input.update(cx, |i, cx| {
                                                                i.set_value(user.clone(), window, cx);
                                                            });
                                                            if let Some(id_path) = identity_file.clone() {
                                                                this.ssh_key_path_input.update(cx, |i, cx| {
                                                                    i.set_value(id_path, window, cx);
                                                                });
                                                                this.state.update(cx, |s, _| {
                                                                    s.set_ssh_auth_method(SshAuthMethod::KeyFile);
                                                                });
                                                            } else {
                                                                this.ssh_key_path_input.update(cx, |i, cx| {
                                                                    i.set_value("", window, cx);
                                                                });
                                                                this.state.update(cx, |s, _| {
                                                                    s.set_ssh_auth_method(SshAuthMethod::Auto);
                                                                });
                                                            }
                                                            cx.notify();
                                                        }))
                                                        .child(entry.alias.clone())
                                                })),
                                        )
                                    }),
                            )
                        })
                            .child(labeled_field(
                                if is_editing { "SSH Alias" } else { "Name / Alias (optional)" },
                                Input::new(&alias_input),
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_end()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .w(px(124.0))
                                            .child(labeled_field("Target Username *", Input::new(&user_input))),
                                    )
                                    .child(
                                        div()
                                            .pb(px(7.0))
                                            .text_size(px(13.0))
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_color(tokens.text_muted)
                                            .child("@"),
                                    )
                                    .child(labeled_field(
                                        "Target Host / IP *",
                                        Input::new(&host_input),
                                    ))
                                    .child(
                                        div()
                                            .pb(px(7.0))
                                            .text_size(px(13.0))
                                            .font_family("JetBrainsMono Nerd Font")
                                            .text_color(tokens.text_muted)
                                            .child(":"),
                                    )
                                    .child(
                                        div()
                                            .w(px(68.0))
                                            .child(labeled_field("Port", Input::new(&port_input))),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(tokens.text_primary)
                                            .child("Authentication"),
                                    )
                                    .child(
                                        div()
                                            .p(px(3.0))
                                            .rounded(tokens.radius_control)
                                            .bg(tokens.bg_inset)
                                            .border_1()
                                            .border_color(tokens.line_hairline)
                                            .flex()
                                            .gap(px(4.0))
                                            .child(auth_tab_chip(
                                                "ssh-auth-auto",
                                                "Auto",
                                                state.ssh_auth_method == SshAuthMethod::Auto,
                                                SshAuthMethod::Auto,
                                                cx,
                                            ))
                                            .child(auth_tab_chip(
                                                "ssh-auth-key",
                                                "SSH Key",
                                                state.ssh_auth_method == SshAuthMethod::KeyFile,
                                                SshAuthMethod::KeyFile,
                                                cx,
                                            ))
                                            .child(auth_tab_chip(
                                                "ssh-auth-password",
                                                "Password",
                                                state.ssh_auth_method == SshAuthMethod::Password,
                                                SshAuthMethod::Password,
                                                cx,
                                            )),
                                    )
                                    .when(state.ssh_auth_method == SshAuthMethod::Auto, |sec| {
                                        sec.child(
                                            div()
                                                .px(px(10.0))
                                                .py(px(8.0))
                                                .rounded(tokens.radius_control)
                                                .bg(tokens.bg_inset)
                                                .border_1()
                                                .border_color(tokens.line_hairline)
                                                .text_size(px(11.0))
                                                .text_color(tokens.text_secondary)
                                                .child("Uses SSH Agent, ~/.ssh/config, and default keys (~/.ssh/id_ed25519, ~/.ssh/id_rsa)."),
                                        )
                                    })
                                    .when(state.ssh_auth_method == SshAuthMethod::KeyFile, |sec| {
                                        sec.child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(px(8.0))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_end()
                                                        .gap(px(8.0))
                                                        .child(labeled_field(
                                                            "Private Key Path",
                                                            Input::new(&key_path_input),
                                                        ))
                                                        .child(
                                                            PaneButton::new("ssh-browse-key-btn", "Browse...")
                                                                .secondary()
                                                                .compact_height()
                                                                .icon(IconName::FolderOpen)
                                                                .on_click(cx.listener(|_this, _, window, cx| {
                                                                    let win_handle = window.window_handle();
                                                                    let rx = cx.prompt_for_paths(
                                                                        gpui_kit::PathPromptOptions {
                                                                            files: true,
                                                                            directories: false,
                                                                            multiple: false,
                                                                            prompt: Some(
                                                                                "Select SSH Private Key".into(),
                                                                            ),
                                                                        },
                                                                    );
                                                                    cx.spawn(async move |this, cx| {
                                                                        if let Ok(Ok(Some(paths))) = rx.await
                                                                            && let Some(path) = paths.into_iter().next()
                                                                        {
                                                                            let path_str = path.display().to_string();
                                                                            let _ = cx.update_window(
                                                                                win_handle,
                                                                                |_, window, cx| {
                                                                                    let _ = this.update(cx, |app_root, cx| {
                                                                                        app_root.ssh_key_path_input.update(cx, |i, cx| {
                                                                                            i.set_value(path_str, window, cx);
                                                                                        });
                                                                                        app_root.state.update(cx, |s, _| {
                                                                                            s.ssh_test_feedback = None;
                                                                                        });
                                                                                        cx.notify();
                                                                                    });
                                                                                },
                                                                            );
                                                                        }
                                                                    })
                                                                    .detach();
                                                                })),
                                                        ),
                                                )
                                                .child(labeled_field(
                                                    "Passphrase (optional)",
                                                    Input::new(&passphrase_input).mask_toggle(),
                                                ))
                                                .child(remember_keychain_row(
                                                    "Remember passphrase in OS Keychain",
                                                    state.ssh_remember_secret,
                                                    cx,
                                                )),
                                        )
                                    })
                                    .when(state.ssh_auth_method == SshAuthMethod::Password, |sec| {
                                        sec.child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(px(8.0))
                                                .child(labeled_field(
                                                    "Password",
                                                    Input::new(&password_input).mask_toggle(),
                                                ))
                                                .child(remember_keychain_row(
                                                    "Remember in OS Keychain",
                                                    state.ssh_remember_secret,
                                                    cx,
                                                )),
                                        )
                                    }),
                            )
                            .when(state.ssh_testing, |body| {
                                body.child(
                                    div()
                                        .px(px(10.0))
                                        .py(px(8.0))
                                        .rounded(tokens.radius_control)
                                        .bg(tokens.accent_soft)
                                        .border_1()
                                        .border_color(tokens.accent_default)
                                        .flex()
                                        .items_center()
                                        .gap(px(8.0))
                                        .text_size(px(12.0))
                                        .text_color(tokens.accent_fg)
                                        .child(lucide_icon(IconName::LoaderCircle, px(14.0), tokens.accent_fg))
                                        .child("Testing SSH handshake, authentication, and container socket..."),
                                )
                            })
                            .when(!state.ssh_testing, |body| {
                                body.when_some(state.ssh_test_feedback.clone(), |body, feedback| {
                                    let (bg, border, fg, icon, text) = match feedback {
                                        Ok(msg) => (
                                            tokens.status_green_soft,
                                            tokens.status_green,
                                            tokens.status_green,
                                            IconName::Check,
                                            msg,
                                        ),
                                        Err(err) => (
                                            tokens.status_rose_soft,
                                            tokens.status_rose,
                                            tokens.status_rose,
                                            IconName::CircleAlert,
                                            err,
                                        ),
                                    };
                                    body.child(
                                        div()
                                            .px(px(10.0))
                                            .py(px(8.0))
                                            .rounded(tokens.radius_control)
                                            .bg(bg)
                                            .border_1()
                                            .border_color(border)
                                            .flex()
                                            .items_start()
                                            .gap(px(8.0))
                                            .text_size(px(12.0))
                                            .text_color(fg)
                                            .child(lucide_icon(icon, px(14.0), fg))
                                            .child(div().flex_1().child(text)),
                                    )
                                })
                            })
                        })
                        .when(state.connect_mode == ConnectHostMode::WslDistro, |body| {
                            body.child(
                                div()
                                    .p(px(14.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_inset)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .text_size(px(12.0))
                                    .text_color(tokens.text_secondary)
                                    .child(
                                        if is_editing {
                                            "Connection settings are discovered automatically for this host. You can change its display name without restarting the machine."
                                        } else {
                                            "Local WSL2 distributions are auto-discovered in Host Switcher on Windows."
                                        },
                                    ),
                            )
                        }),
                )
                .child(
                    div()
                        .px(px(18.0))
                        .py(px(12.0))
                        .border_t_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div().when(state.connect_mode == ConnectHostMode::RemoteSsh, |left| {
                                left.child(
                                    PaneButton::new(
                                        "connect-host-test",
                                        if state.ssh_testing {
                                            "Testing..."
                                        } else {
                                            "Test Connection"
                                        },
                                    )
                                    .secondary()
                                    .disabled(state.ssh_testing)
                                    .icon(IconName::ShieldCheck)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.trigger_ssh_test(cx);
                                    })),
                                )
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    PaneButton::new("connect-host-cancel", "Cancel")
                                        .secondary()
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.clear_ssh_secret_inputs(window, cx);
                                            this.state.update(cx, |s, _| {
                                                s.close_overlay();
                                                s.ssh_test_feedback = None;
                                            });
                                            cx.notify();
                                        })),
                                )
                                .child(
                            PaneButton::new(
                                "connect-host-save",
                                if is_editing { "Save Changes" } else { "Add Host" },
                            )
                                .primary()
                                .disabled(state.ssh_testing)
                                .icon(if is_editing { IconName::Check } else { IconName::Plus })
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if this.state.read(cx).active_overlay == ActiveOverlay::EditHost {
                                        this.save_edited_host(window, cx);
                                        return;
                                    }
                                    let alias = this.ssh_alias_input.read(cx).value().trim().to_string();
                                    let hostname = this.ssh_host_input.read(cx).value().trim().to_string();
                                    let port = this
                                        .ssh_port_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .parse::<u16>()
                                        .unwrap_or(22);
                                    let user = this.ssh_user_input.read(cx).value().trim().to_string();
                                    let key_path =
                                        this.ssh_key_path_input.read(cx).value().trim().to_string();
                                    let passphrase =
                                        this.ssh_passphrase_input.read(cx).value().to_string();
                                    let password =
                                        this.ssh_password_input.read(cx).value().to_string();

                                    if hostname.is_empty() {
                                        this.state.update(cx, |s, _| {
                                            s.ssh_test_feedback =
                                                Some(Err("Host / IP is required.".to_string()));
                                        });
                                        cx.notify();
                                        return;
                                    }

                                    let (auth_method, remember_secret) = {
                                        let s = this.state.read(cx);
                                        (s.ssh_auth_method, s.ssh_remember_secret)
                                    };
                                    if auth_method == SshAuthMethod::KeyFile && key_path.is_empty() {
                                        this.state.update(cx, |s, _| {
                                            s.ssh_test_feedback = Some(Err(
                                                "Private key path is required for SSH Key authentication."
                                                    .to_string(),
                                            ));
                                        });
                                        cx.notify();
                                        return;
                                    }
                                    if auth_method == SshAuthMethod::Password && password.is_empty() {
                                        this.state.update(cx, |s, _| {
                                            s.ssh_test_feedback = Some(Err(
                                                "Password is required for Password authentication."
                                                    .to_string(),
                                            ));
                                        });
                                        cx.notify();
                                        return;
                                    }

                                    let final_alias = if alias.is_empty() {
                                        hostname.clone()
                                    } else {
                                        alias
                                    };
                                    let final_user = if user.is_empty() {
                                        "root".to_string()
                                    } else {
                                        user
                                    };
                                    let identity_file = (!key_path.is_empty())
                                        .then(|| std::path::PathBuf::from(key_path));
                                    let pp = (!passphrase.is_empty())
                                        .then(|| Zeroizing::new(passphrase));
                                    let pw = (!password.is_empty())
                                        .then(|| Zeroizing::new(password));

                                    this.state.update(cx, |s, _| {
                                        s.add_ssh_host_with_auth(
                                            final_alias,
                                            hostname,
                                            port,
                                            final_user,
                                            auth_method,
                                            identity_file,
                                            pp,
                                            pw,
                                            remember_secret,
                                        );
                                    });
                                    this.clear_ssh_secret_inputs(window, cx);
                                    this.trigger_host_refresh(cx);
                                    cx.notify();
                                })),
                        ),
                ),
                ),
        )
        .into_any_element()
}

fn mode_chip(
    id: &'static str,
    label: &'static str,
    selected: bool,
    mode: ConnectHostMode,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .px(px(10.0))
        .py(px(5.0))
        .rounded(tokens.radius_control)
        .bg(if selected {
            tokens.bg_selected
        } else {
            tokens.bg_control
        })
        .border_1()
        .border_color(if selected {
            tokens.line_strong
        } else {
            tokens.line_hairline
        })
        .text_size(px(12.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(if selected {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.connect_mode = mode);
            cx.notify();
        }))
        .child(label)
}

fn auth_tab_chip(
    id: &'static str,
    label: &'static str,
    selected: bool,
    method: SshAuthMethod,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .flex_1()
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(5.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(if selected {
            tokens.bg_elevated
        } else {
            gpui_kit::transparent_black()
        })
        .border_1()
        .border_color(if selected {
            tokens.line_strong
        } else {
            gpui_kit::transparent_black()
        })
        .text_size(px(12.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(if selected {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .hover(|s| if selected { s } else { s.bg(tokens.bg_hover) })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.set_ssh_auth_method(method));
            cx.notify();
        }))
        .child(label)
}

fn remember_keychain_row(
    label: &'static str,
    checked: bool,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id("ssh-remember-toggle")
        .test_support()
        .flex()
        .items_center()
        .gap(px(8.0))
        .py(px(2.0))
        .cursor_pointer()
        .on_click(cx.listener(|this, _, _, cx| {
            this.state.update(cx, |s, _| s.toggle_ssh_remember_secret());
            cx.notify();
        }))
        .child(
            div()
                .w(px(15.0))
                .h(px(15.0))
                .rounded(px(4.0))
                .bg(if checked {
                    tokens.accent_default
                } else {
                    tokens.bg_inset
                })
                .border_1()
                .border_color(if checked {
                    tokens.accent_default
                } else {
                    tokens.line_strong
                })
                .flex()
                .items_center()
                .justify_center()
                .when(checked, |box_el| {
                    box_el.child(lucide_icon(
                        IconName::Check,
                        px(11.0),
                        tokens.text_on_accent,
                    ))
                }),
        )
        .child(
            div()
                .text_size(px(12.0))
                .text_color(tokens.text_secondary)
                .child(label),
        )
}

fn labeled_field(label: &'static str, input: Input) -> impl IntoElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(12.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .child(label),
        )
        .child(input)
}
