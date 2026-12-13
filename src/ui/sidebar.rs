//! Fixed left sidebar: brand, grouped navigation, workspace & engine switcher.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::select::Select;
use gpui_kit::component::Disableable;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::app::ContainO;
use crate::models::system::Route;
use crate::theme;
use crate::ui::components::{caps, dot, ic, mono_sized};

enum NavBadge {
    None,
    Count(usize),
    Pods(usize),
}

pub fn render(app: &mut ContainO, _window: &mut Window, cx: &mut Context<ContainO>) -> AnyElement {
    let mut nav = div().flex().flex_col().gap(px(1.));

    // Workloads
    nav = nav.child(section_label("Workloads"));
    nav = nav.child(nav_item(
        app,
        Route::Containers,
        "Containers",
        IconName::Container,
        NavBadge::Count(app.containers.len()),
        cx,
    ));
    nav = nav.child(nav_item(
        app,
        Route::Images,
        "Images",
        IconName::Image,
        NavBadge::Count(app.images_total),
        cx,
    ));
    nav = nav.child(nav_item(
        app,
        Route::Pods,
        "Pods & Quadlets",
        IconName::Boxes,
        NavBadge::Pods(app.pods_total),
        cx,
    ));

    // Operations
    nav = nav.child(section_label("Operations"));
    nav = nav.child(nav_item(
        app,
        Route::Monitoring,
        "Monitoring",
        IconName::Activity,
        NavBadge::None,
        cx,
    ));
    nav = nav.child(nav_item(
        app,
        Route::Deploy,
        "Deploy",
        IconName::Rocket,
        NavBadge::None,
        cx,
    ));
    nav = nav.child(nav_item(
        app,
        Route::Backups,
        "Backups",
        IconName::Archive,
        NavBadge::None,
        cx,
    ));
    nav = nav.child(nav_item(
        app,
        Route::Maintenance,
        "Maintenance",
        IconName::Wrench,
        NavBadge::None,
        cx,
    ));

    // System
    nav = nav.child(section_label("System"));
    nav = nav.child(nav_item(
        app,
        Route::Settings,
        "Settings",
        IconName::Settings,
        NavBadge::None,
        cx,
    ));

    div()
        .flex()
        .flex_col()
        .w(px(220.))
        .h_full()
        .flex_shrink_0()
        .bg(app.sidebar_bg())
        .border_r_1()
        .border_color(theme::c(theme::BORDER))
        // Brand
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px(px(14.))
                .pt(px(16.))
                .pb(px(10.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.))
                        .rounded(px(7.))
                        .bg(theme::c(theme::WHITE))
                        .text_color(theme::c(theme::DARK_TEXT))
                        .text_size(px(14.))
                        .font_weight(FontWeight::BOLD)
                        .child("C"),
                )
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::c(theme::TEXT))
                        .child("ContainO"),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(theme::c(theme::BORDER))
                        .font_family(theme::MONO)
                        .text_size(px(9.))
                        .text_color(theme::c(theme::MUTED))
                        .child("v2.0"),
                ),
        )
        // Nav
        .child(div().flex_1().min_h_0().px(px(10.)).child(nav))
        // Sticky workspace / engine switcher
        .child(
            div()
                .flex()
                .flex_col()
                .border_t_1()
                .border_color(theme::c(theme::BORDER))
                .p(px(10.))
                .gap_2()
                .child(caps("Environment"))
                .child(
                    Select::new(&app.env_select)
                        .w_full()
                        .menu_width(px(260.))
                        .cleanable(false),
                )
                .child(engine_bar(app, cx)),
        )
        .into_any_element()
}

fn section_label(text: &'static str) -> Div {
    div().px(px(8.)).pt(px(12.)).pb(px(4.)).child(caps(text))
}

fn nav_item(
    app: &mut ContainO,
    route: Route,
    label: &'static str,
    icon: IconName,
    badge: NavBadge,
    cx: &mut Context<ContainO>,
) -> AnyElement {
    let active = app.route == route;

    let fg = if active {
        theme::c(theme::TEXT)
    } else {
        theme::c(theme::MUTED_BRIGHT)
    };

    let mut trailing = div().flex().items_center().gap_1().flex_shrink_0();
    match badge {
        NavBadge::None => {}
        NavBadge::Count(n) => trailing = trailing.child(count_badge(n, active)),
        NavBadge::Pods(n) => {
            if n > 0 {
                trailing = trailing
                    .child(dot(theme::GREEN))
                    .child(count_badge(n, active));
            } else {
                trailing = trailing.child(count_badge(n, active));
            }
        }
    }

    div()
        .id(ElementId::Name(label.into()))
        .flex()
        .items_center()
        .gap_2()
        .h(px(30.))
        .px(px(8.))
        .rounded(px(7.))
        .cursor_pointer()
        .when(active, |this| this.bg(theme::c(theme::ACTIVE)))
        .hover(|style| {
            style.bg(theme::c(if active {
                theme::ACTIVE
            } else {
                theme::ELEVATED
            }))
        })
        .text_color(fg)
        .child(div().text_size(px(14.)).child(ic(icon)))
        .child(
            div()
                .flex_1()
                .text_size(px(12.))
                .font_weight(if active {
                    FontWeight::MEDIUM
                } else {
                    FontWeight::NORMAL
                })
                .child(label),
        )
        .child(trailing)
        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            this.navigate(route, cx);
        }))
        .into_any_element()
}

fn count_badge(n: usize, active: bool) -> Div {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(999.))
        .font_family(theme::MONO)
        .text_size(px(9.))
        .text_color(theme::c(if active {
            theme::TEXT
        } else {
            theme::MUTED_BRIGHT
        }))
        .bg(theme::c(if active { 0x2A2F3D } else { theme::ACTIVE }))
        .child(n.to_string())
}

fn engine_bar(app: &mut ContainO, cx: &mut Context<ContainO>) -> Div {
    let available = app.engine_available();
    let dot_color = if available {
        theme::GREEN
    } else {
        theme::AMBER
    };
    let text = match app.engine_version() {
        Some(version) => format!("{} {}", app.engine.label(), version),
        None => "no engine detected".to_string(),
    };

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px(px(8.))
        .py(px(6.))
        .rounded(px(7.))
        .bg(theme::c(theme::SURFACE))
        .border_1()
        .border_color(theme::c(theme::BORDER))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(dot(dot_color))
                .child(mono_sized(text, 10.)),
        )
        .child(
            Button::new("switch-engine")
                .ghost()
                .compact()
                .label("Switch")
                .disabled(!available)
                .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| {
                    this.switch_engine(cx);
                })),
        )
}
