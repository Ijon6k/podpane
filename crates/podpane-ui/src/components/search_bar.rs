use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px,
};

use crate::icons::lucide_icon;
use crate::shell::AppRoot;
use crate::theme::PodpaneThemeExt;

pub fn render_search_filter_bar(
    id: &'static str,
    input: &Entity<InputState>,
    has_query: bool,
    cx: &mut Context<AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let input_for_clear = input.clone();

    div()
        .w(px(240.0))
        .h(px(30.0))
        .px(px(8.0))
        .rounded(tokens.radius_control)
        .bg(tokens.bg_inset)
        .border_1()
        .border_color(tokens.line_hairline)
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(lucide_icon(IconName::Search, px(13.0), tokens.text_muted))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(Input::new(input).id(id).appearance(false)),
        )
        .when(has_query, |row| {
            row.child(
                div()
                    .id(format!("{id}-clear"))
                    .test_support()
                    .p(px(2.0))
                    .rounded(px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(tokens.bg_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        input_for_clear.update(cx, |i, cx| {
                            i.set_value("", window, cx);
                        });
                        this.state.update(cx, |s, _| match s.active_route {
                            crate::state::AppRoute::Containers => s.container_search.clear(),
                            crate::state::AppRoute::Images => s.image_search.clear(),
                            crate::state::AppRoute::Volumes => s.volume_search.clear(),
                            crate::state::AppRoute::Networks => s.network_search.clear(),
                            _ => {}
                        });
                        cx.notify();
                    }))
                    .child(lucide_icon(IconName::X, px(12.0), tokens.text_muted)),
            )
        })
        .into_any_element()
}
