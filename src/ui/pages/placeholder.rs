//! Placeholder views for the routes that are not part of this milestone.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::app::ContainO;
use crate::models::system::Route;
use crate::theme;
use crate::ui::components::{caps, card, ic};

pub fn render(_app: &mut ContainO, route: Route, cx: &mut Context<ContainO>) -> AnyElement {
    let (icon, title, body) = describe(route);

    div()
        .p(px(20.))
        .flex()
        .flex_col()
        .gap_4()
        .child(
            card()
                .p(px(28.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(44.))
                        .rounded(px(10.))
                        .bg(theme::c(theme::ELEVATED))
                        .text_size(px(20.))
                        .text_color(theme::c(theme::BLUE))
                        .child(ic(icon)),
                )
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::c(theme::TEXT))
                        .child(title),
                )
                .child(
                    div()
                        .max_w(px(420.))
                        .text_size(px(11.5))
                        .text_color(theme::c(theme::MUTED))
                        .child(body),
                )
                .child(
                    Button::new("placeholder-back")
                        .secondary()
                        .label("Back to containers")
                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                            this.navigate(Route::Containers, cx);
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .gap_3()
                .child(mini_note("Native GPUI", "No WebView in the render path"))
                .child(mini_note("Podman + Docker", "Switched per workspace")),
        )
        .into_any_element()
}

fn describe(route: Route) -> (IconName, &'static str, &'static str) {
    match route {
        Route::Images => (
            IconName::Image,
            "Images",
            "Image inventory, layer history and registry pulls will live here. The shell, theme and engine switching are already wired.",
        ),
        Route::Pods => (
            IconName::Boxes,
            "Pods & Quadlets",
            "Pod scopes and generated systemd quadlet units. Podman-only fields are already modelled in the deploy builder.",
        ),
        Route::Monitoring => (
            IconName::Activity,
            "Monitoring",
            "Live CPU, memory, network and block I/O streams for a container. Open this from any container's detail row.",
        ),
        Route::Backups => (
            IconName::Archive,
            "Backups",
            "Volume snapshots and export/restore plans. Prune candidates are already computed in Maintenance.",
        ),
        Route::Settings => (
            IconName::Settings,
            "Settings",
            "Workspace discovery, engine binaries and theme overrides. Pick a workspace from the sidebar today.",
        ),
        _ => (
            IconName::Circle,
            "Coming soon",
            "This view is not part of the current milestone.",
        ),
    }
}

fn mini_note(title: &'static str, body: &'static str) -> AnyElement {
    card()
        .flex_1()
        .p(px(14.))
        .flex()
        .flex_col()
        .gap_1()
        .child(caps(title))
        .child(
            div()
                .text_size(px(11.))
                .text_color(theme::c(theme::MUTED_BRIGHT))
                .child(body),
        )
        .into_any_element()
}
