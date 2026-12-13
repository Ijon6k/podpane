//! Images: real inventory, pull, search, dangling filter, delete.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::Input;
use gpui_kit::component::Disableable;
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::app::ContainO;
use crate::models::system::{ImageFilter, ImageInfo};
use crate::theme;
use crate::ui::components::{
    caps, card, dot, dot_pill, ic, icon_btn, icon_btn_tinted, micro, mono_muted, mono_sized,
};

pub fn render(app: &mut ContainO, window: &mut Window, cx: &mut Context<ContainO>) -> AnyElement {
    let images = app.filtered_images(cx);
    let all = app.images.len();
    let dangling = app.dangling_image_count();
    let current = app.image_filter;
    let loading = app.images_loading;

    let page = div()
        .p(px(20.))
        .flex()
        .flex_col()
        .gap_4()
        .child(toolbar(app, all, dangling, current, cx))
        .child(status_line(app))
        .child(pull_card(app, window, cx))
        .child(list_card(&images, loading, cx));

    page.into_any_element()
}

// ---------------------------------------------------------------------------
// Toolbar
// ---------------------------------------------------------------------------

fn toolbar(
    app: &mut ContainO,
    all: usize,
    dangling: usize,
    current: ImageFilter,
    cx: &mut Context<ContainO>,
) -> AnyElement {
    let filter = div()
        .flex()
        .items_center()
        .gap_1()
        .child(filter_pill(
            "All",
            all,
            None,
            current == ImageFilter::All,
            ImageFilter::All,
            cx,
        ))
        .child(filter_pill(
            "Dangling",
            dangling,
            Some(theme::AMBER),
            current == ImageFilter::Dangling,
            ImageFilter::Dangling,
            cx,
        ));

    let right = div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            Input::new(&app.image_search)
                .w(px(240.))
                .cleanable(true)
                .prefix(
                    div()
                        .text_size(px(13.))
                        .text_color(theme::c(theme::MUTED))
                        .child(ic(IconName::Search)),
                ),
        )
        .child(
            icon_btn("images-refresh", IconName::RefreshCw, "Refresh").on_click(cx.listener(
                |this, _: &ClickEvent, _w, cx| {
                    this.load_images(cx);
                },
            )),
        );

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(filter)
        .child(right)
        .into_any_element()
}

fn filter_pill(
    label: &'static str,
    count: usize,
    dot_color: Option<u32>,
    active: bool,
    filter: ImageFilter,
    cx: &mut Context<ContainO>,
) -> AnyElement {
    let mut content = div().flex().items_center().gap_1();
    if let Some(color) = dot_color {
        content = content.child(dot(color));
    }
    content = content.child(label).child(
        div()
            .font_family(theme::MONO)
            .text_size(px(9.5))
            .text_color(theme::c(if active { theme::TEXT } else { theme::MUTED }))
            .child(count.to_string()),
    );

    div()
        .id(format!("image-filter-{label}"))
        .flex()
        .items_center()
        .h(px(26.))
        .px(px(9.))
        .rounded(px(7.))
        .cursor_pointer()
        .text_size(px(11.))
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(theme::c(if active {
            theme::TEXT
        } else {
            theme::MUTED_BRIGHT
        }))
        .when(active, |this| this.bg(theme::c(theme::ACTIVE)))
        .hover(|style| style.bg(theme::c(theme::ELEVATED)))
        .child(content)
        .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
            this.image_filter = filter;
            cx.notify();
        }))
        .into_any_element()
}

fn status_line(app: &ContainO) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px(px(2.))
        .child(dot(if app.engine_available() {
            theme::GREEN
        } else {
            theme::AMBER
        }))
        .child(mono_muted(app.status.clone(), 9.5))
        .child(div().flex_1())
        .child(micro(format!(
            "{} · {}",
            app.workspace_label().as_ref(),
            app.engine_status().as_ref()
        )))
        .into_any_element()
}

// ---------------------------------------------------------------------------
// Pull
// ---------------------------------------------------------------------------

fn pull_card(app: &mut ContainO, _window: &mut Window, cx: &mut Context<ContainO>) -> AnyElement {
    let available = app.engine_available();
    let workspace = app.workspace_label();
    let engine = app.engine.label();

    card()
        .p(px(12.))
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::c(theme::TEXT))
                        .child("Pull image"),
                )
                .child(micro(format!("into {} via {}", workspace.as_ref(), engine))),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Input::new(&app.pull_input).flex_1().cleanable(true))
                .child(
                    Button::new("pull-image")
                        .primary()
                        .compact()
                        .label("Pull")
                        .disabled(!available)
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.pull_image(window, cx);
                        })),
                ),
        )
        .into_any_element()
}

// ---------------------------------------------------------------------------
// List
// ---------------------------------------------------------------------------

fn list_card(images: &[ImageInfo], loading: bool, cx: &mut Context<ContainO>) -> AnyElement {
    let mut body = card()
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(list_header());

    if images.is_empty() {
        body = body.child(empty_state(loading));
    } else {
        for image in images {
            body = body.child(image_row(image, cx));
        }
    }

    body.into_any_element()
}

fn list_header() -> Div {
    div()
        .flex()
        .items_center()
        .h(px(34.))
        .px(px(12.))
        .bg(theme::c(theme::INSET))
        .border_b_1()
        .border_color(theme::c(theme::BORDER))
        .child(div().flex_1().child(caps("Image")))
        .child(div().w(px(88.)).flex_shrink_0().child(caps("Size")))
        .child(div().w(px(112.)).flex_shrink_0().child(caps("Created")))
        .child(
            div()
                .w(px(84.))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .child(caps("Actions")),
        )
}

fn image_row(image: &ImageInfo, cx: &mut Context<ContainO>) -> AnyElement {
    let id = image.id.to_string();
    let reference = image.reference.to_string();
    let copy_value = if image.dangling {
        id.clone()
    } else {
        reference.clone()
    };
    let delete_label = reference.clone();

    let mut name_line = div().flex().items_center().gap_2().min_w_0();
    if image.dangling {
        name_line = name_line
            .child(dot_pill("dangling", theme::AMBER, 0x2A2110, theme::AMBER))
            .child(mono_muted(image.short_id().to_string(), 10.));
    } else {
        name_line = name_line.child(mono_sized(reference.clone(), 11.5));
        if image.extra_tags > 0 {
            name_line = name_line.child(micro(format!("+{} tags", image.extra_tags)));
        }
    }

    let copy = icon_btn(
        format!("image-copy-{}", image.id),
        IconName::Copy,
        "Copy reference",
    )
    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(copy_value.clone()));
        this.set_status(format!("Copied {copy_value}"), cx);
    }));

    let delete = icon_btn_tinted(
        format!("image-delete-{}", image.id),
        IconName::Trash,
        "Delete image",
        theme::RED,
    )
    .on_click(cx.listener(move |this, _: &ClickEvent, _w, cx| {
        this.delete_image(id.clone(), delete_label.clone(), cx);
    }));

    div()
        .flex()
        .items_center()
        .h(px(52.))
        .px(px(12.))
        .border_b_1()
        .border_color(theme::c(0x1B1E27))
        .hover(|style| style.bg(theme::c(theme::SURFACE)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(name_line)
                .child(mono_muted(
                    format!("{} · {}", image.short_id(), image.reference),
                    8.8,
                )),
        )
        .child(
            div()
                .w(px(88.))
                .flex_shrink_0()
                .child(mono_sized(image.size.clone(), 10.)),
        )
        .child(
            div()
                .w(px(112.))
                .flex_shrink_0()
                .child(mono_muted(image.created.clone(), 9.5)),
        )
        .child(
            div()
                .w(px(84.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(0.))
                .child(copy)
                .child(delete),
        )
        .into_any_element()
}

fn empty_state(loading: bool) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .p(px(28.))
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::c(theme::TEXT))
                .child(if loading {
                    "Loading images…"
                } else {
                    "No images to show"
                }),
        )
        .child(micro(if loading {
            "Querying the engine for image metadata"
        } else {
            "Pull an image above, or switch workspace/engine"
        }))
        .into_any_element()
}
