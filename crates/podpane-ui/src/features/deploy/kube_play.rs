use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use podpane_core::quadlet::parse_kube_yaml_preview;

use crate::components::{BadgeTone, PaneButton, SectionCard, StatusBadge};
use crate::state::AppState;
use crate::theme::PodpaneThemeExt;

const WEB_POD_TEMPLATE: &str = "\
apiVersion: v1
kind: Pod
metadata:
  name: web-stack
spec:
  containers:
    - name: api
      image: ghcr.io/podpane/api:1.4.2
      ports:
        - containerPort: 8080
    - name: redis
      image: redis:7-alpine
      ports:
        - containerPort: 6379
";

const NGINX_DEPLOYMENT_TEMPLATE: &str = "\
apiVersion: apps/v1
kind: Deployment
metadata:
  name: edge-proxy
spec:
  containers:
    - name: nginx
      image: nginx:1.27-alpine
      ports:
        - containerPort: 80
        - containerPort: 443
";

pub fn render_kube_play(state: &AppState, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let preview = parse_kube_yaml_preview(&state.kube_yaml_text);
    let yaml_copy = state.kube_yaml_text.clone();

    div()
        .w_full()
        .flex()
        .items_start()
        .gap(px(14.0))
        .child(
            div().flex_1().min_w_0().child(
                SectionCard::new("Kubernetes YAML (podman kube play)")
                    .header_right(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                PaneButton::new("kube-tpl-web", "Pod Template")
                                    .secondary()
                                    .compact_height()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.kube_yaml_text = WEB_POD_TEMPLATE.to_string();
                                        });
                                        cx.notify();
                                    })),
                            )
                            .child(
                                PaneButton::new("kube-tpl-nginx", "Deployment Template")
                                    .secondary()
                                    .compact_height()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.state.update(cx, |s, _| {
                                            s.kube_yaml_text =
                                                NGINX_DEPLOYMENT_TEMPLATE.to_string();
                                        });
                                        cx.notify();
                                    })),
                            )
                            .child(
                                PaneButton::new("kube-copy-yaml", "Copy YAML")
                                    .secondary()
                                    .compact_height()
                                    .icon(IconName::Copy)
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            yaml_copy.clone(),
                                        ));
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .p(px(12.0))
                            .rounded(tokens.radius_control)
                            .bg(tokens.bg_inset)
                            .border_1()
                            .border_color(tokens.line_hairline)
                            .font_family("JetBrainsMono Nerd Font")
                            .text_size(px(12.0))
                            .text_color(tokens.text_secondary)
                            .child(state.kube_yaml_text.clone()),
                    ),
            ),
        )
        .child(
            div().w(px(360.0)).flex_shrink_0().child(
                SectionCard::new("Manifest Validation & Preview")
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .flex_wrap()
                            .children(
                                preview
                                    .kinds
                                    .iter()
                                    .map(|k| StatusBadge::new(k.clone(), BadgeTone::Neutral)),
                            )
                            .when_some(preview.pod_name.as_ref(), |row, pname| {
                                row.child(StatusBadge::new(pname.clone(), BadgeTone::Green))
                            }),
                    )
                    .child(div().flex().flex_col().gap(px(4.0)).children(
                        preview.containers.iter().map(|(name, image)| {
                            div()
                                .px(px(8.0))
                                .py(px(6.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.bg_inset)
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(11.0))
                                .child(format!("{name} -> {image}"))
                        }),
                    ))
                    .when(!preview.ports.is_empty(), |card| {
                        card.child(
                            div()
                                .font_family("JetBrainsMono Nerd Font")
                                .text_size(px(11.0))
                                .text_color(tokens.text_muted)
                                .child(format!("Ports: {:?}", preview.ports)),
                        )
                    })
                    .when(!preview.warnings.is_empty(), |card| {
                        card.child(
                            div()
                                .p(px(8.0))
                                .rounded(tokens.radius_control)
                                .bg(tokens.status_amber_soft)
                                .text_size(px(11.0))
                                .text_color(tokens.status_amber)
                                .child(preview.warnings.join("; ")),
                        )
                    })
                    .child(
                        div()
                            .id("kube-replace-toggle")
                            .test_support()
                            .px(px(10.0))
                            .py(px(6.0))
                            .rounded(tokens.radius_control)
                            .bg(if state.kube_replace {
                                tokens.bg_selected
                            } else {
                                tokens.bg_control
                            })
                            .border_1()
                            .border_color(if state.kube_replace {
                                tokens.line_strong
                            } else {
                                tokens.line_hairline
                            })
                            .text_size(px(12.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| {
                                    s.kube_replace = !s.kube_replace;
                                });
                                cx.notify();
                            }))
                            .child(if state.kube_replace {
                                "✓ --replace existing pod"
                            } else {
                                "--replace existing pod"
                            }),
                    )
                    .child(
                        PaneButton::new("kube-play-submit", "Play Kube YAML")
                            .primary()
                            .icon(IconName::Play)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state.update(cx, |s, _| s.play_kube_yaml_now());
                                cx.notify();
                            })),
                    ),
            ),
        )
        .into_any_element()
}
