//! Top header: page title, engine badge, global search, primary CTA.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::app::ContainO;
use crate::models::system::Route;
use crate::theme;
use crate::ui::components::{engine_pill_versioned, ic};

pub fn render(app: &mut ContainO, _window: &mut Window, cx: &mut Context<ContainO>) -> AnyElement {
    let title = app.route.title();
    let shows_badge = app.route.shows_engine_badge() && app.engine_available();
    let on_deploy = app.route == Route::Deploy;
    let engine_label = app.engine.label();
    let engine_version = app.engine_version().unwrap_or("").to_string();

    let mut left = div().flex().items_center().gap_3().min_w_0().child(
        div()
            .text_size(px(15.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::c(theme::TEXT))
            .child(title),
    );

    if shows_badge {
        left = left.child(engine_pill_versioned(engine_label, &engine_version));
    }

    let kbd = div()
        .px(px(5.))
        .py(px(1.))
        .rounded(px(4.))
        .border_1()
        .border_color(theme::c(theme::BORDER))
        .font_family(theme::MONO)
        .text_size(px(8.5))
        .text_color(theme::c(theme::MUTED))
        .child("Ctrl K");

    let search = Input::new(&app.search)
        .w(px(250.))
        .cleanable(true)
        .prefix(
            div()
                .text_size(px(13.))
                .text_color(theme::c(theme::MUTED))
                .child(ic(IconName::Search)),
        )
        .suffix(kbd);

    let cta_label = if on_deploy {
        "Back to containers"
    } else {
        "Create container"
    };

    let cta = Button::new("global-cta")
        .primary()
        .icon(if on_deploy {
            ic(IconName::ArrowLeft)
        } else {
            ic(IconName::Plus)
        })
        .label(cta_label)
        .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
            if on_deploy {
                this.navigate(Route::Containers, cx);
            } else {
                this.navigate(Route::Deploy, cx);
            }
        }));

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .h(px(56.))
        .px(px(20.))
        .flex_shrink_0()
        .border_b_1()
        .border_color(theme::c(theme::BORDER))
        .bg(app.canvas_bg())
        .child(left)
        .child(div().flex().items_center().gap_2().child(search).child(cta))
        .into_any_element()
}
