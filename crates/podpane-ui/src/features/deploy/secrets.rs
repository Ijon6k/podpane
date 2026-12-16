use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Styled, div, px,
};

use crate::components::{BadgeTone, EmptyState, PaneButton, SectionCard, StatusBadge};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

pub fn render_secrets_manager(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            SectionCard::new("Host Secrets (Write-Only Storage)")
                .header_right(
                    PaneButton::new("secret-create-sample", "New Secret")
                        .primary()
                        .compact_height()
                        .icon(IconName::Plus)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let idx = this.state.read(cx).host_secrets.len() + 1;
                            let name = format!("service_secret_{idx}");
                            this.state.update(cx, |s, _| {
                                s.create_host_secret(&name, "rotatable-write-only-secret");
                            });
                            cx.notify();
                        })),
                )
                .child(if state.host_secrets.is_empty() {
                    EmptyState::new(
                        IconName::Lock,
                        "No Host Secrets Registered",
                        "Secrets created here are write-only and never readable back from the daemon UI.",
                    )
                    .into_any_element()
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .children(state.host_secrets.iter().enumerate().map(|(i, secret)| {
                            let sname = secret.name.clone();
                            let attached = if secret.in_use_by.is_empty() {
                                "Unassigned".to_string()
                            } else {
                                secret.in_use_by.join(", ")
                            };
                            div()
                                .id(("secret-row", i))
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
                                        .child(
                                            div()
                                                .text_size(px(13.0))
                                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                                .text_color(tokens.text_primary)
                                                .child(secret.name.clone()),
                                        )
                                        .child(StatusBadge::new("Write-Only", BadgeTone::Amber))
                                        .child(
                                            div()
                                                .text_size(px(11.0))
                                                .text_color(tokens.text_muted)
                                                .child(format!("driver: {} · {} · {}", secret.driver, secret.created_label, attached)),
                                        ),
                                )
                                .child(
                                    PaneButton::new(("secret-remove", i), "Remove")
                                        .danger()
                                        .compact_height()
                                        .icon(IconName::Trash)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            let target = sname.clone();
                                            this.state.update(cx, |s, _| {
                                                s.remove_host_secret(&target);
                                            });
                                            cx.notify();
                                        })),
                                )
                        }))
                        .into_any_element()
                }),
        )
        .into_any_element()
}
