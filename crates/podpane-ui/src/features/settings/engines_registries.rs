use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, div, px,
};

use crate::components::{BadgeTone, PaneButton, SectionCard, StatusBadge};
use crate::overlays::OverlayInputs;
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

use super::setting_toggle_row;

pub fn render_engines_registries(
    state: &AppState,
    inputs: &OverlayInputs,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let engines = &state.settings.engines;
    let host_input = inputs.registry_host_input.clone();
    let user_input = inputs.registry_user_input.clone();
    let secret_input = inputs.registry_secret_input.clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            SectionCard::new("Engine Auto-Discovery")
                .child(setting_toggle_row(
                    "engine-disc-local",
                    "Local Unix Socket / Windows Named Pipe",
                    "Probe standard Docker & Podman sockets on the local machine.",
                    engines.discover_local_socket,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.engines.discover_local_socket =
                                !s.settings.engines.discover_local_socket;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                ))
                .child(setting_toggle_row(
                    "engine-disc-wsl",
                    "WSL2 Distributions (Windows)",
                    "Detect Linux sockets and Podman systemd inside running WSL2 distros.",
                    engines.discover_wsl,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.engines.discover_wsl = !s.settings.engines.discover_wsl;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                ))
                .child(setting_toggle_row(
                    "engine-disc-macos",
                    "OrbStack / Colima / Lima / Podman Machine (macOS)",
                    "Discover macOS VM socket endpoints automatically.",
                    engines.discover_macos_vms,
                    cx.listener(|this, _, _, cx| {
                        this.state.update(cx, |s, _| {
                            s.settings.engines.discover_macos_vms =
                                !s.settings.engines.discover_macos_vms;
                            s.persist_settings();
                        });
                        cx.notify();
                    }),
                    cx,
                )),
        )
        .child(
            SectionCard::new("OCI Container Registries")
                .header_right(StatusBadge::new("Secrets in OS Keyring", BadgeTone::Green))
                .child(div().flex().flex_col().gap(px(6.0)).children(
                    engines.registries.iter().enumerate().map(|(i, reg)| {
                        let id = reg.id.clone();
                        let user_text = if reg.username.is_empty() {
                            "anonymous".to_string()
                        } else {
                            reg.username.clone()
                        };
                        div()
                            .id(("registry-row", i))
                            .px(px(10.0))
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
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                            .text_color(tokens.text_primary)
                                            .child(reg.host.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .text_color(tokens.text_muted)
                                            .child(format!("user: {user_text}")),
                                    ),
                            )
                            .child(
                                PaneButton::new(("registry-remove", i), "Remove")
                                    .danger()
                                    .compact_height()
                                    .icon(IconName::Trash)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let target = id.clone();
                                        this.state.update(cx, |s, _| {
                                            s.remove_registry_entry(&target);
                                        });
                                        cx.notify();
                                    })),
                            )
                    }),
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex_1().child(Input::new(&host_input)))
                        .child(div().w(px(130.0)).child(Input::new(&user_input)))
                        .child(div().w(px(150.0)).child(Input::new(&secret_input)))
                        .child(
                            PaneButton::new("registry-add-btn", "Add Registry")
                                .primary()
                                .compact_height()
                                .icon(IconName::Plus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let host = this
                                        .registry_host_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_string();
                                    let user = this
                                        .registry_user_input
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .to_string();
                                    let secret =
                                        this.registry_secret_input.read(cx).value().to_string();
                                    this.state.update(cx, |s, _| {
                                        s.add_registry_entry(&host, &user, &secret);
                                    });
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .into_any_element()
}
