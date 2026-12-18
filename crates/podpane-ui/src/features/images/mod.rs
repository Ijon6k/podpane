use gpui_kit::assets::IconName;
use gpui_kit::component::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt, div, px,
};
use podpane_core::model::{ImageInspect, ImageLayer, ImageSummary};

use crate::components::{
    BadgeTone, EmptyState, IconButton, PaneButton, SectionCard, StatusBadge,
    render_search_filter_bar,
};
use crate::features::containers::format_bytes_compact;
use crate::state::{
    ActiveOverlay, AppRoute, AppState, ConfirmActionKind, ImageFilter, ImageInspectTab,
};
use crate::theme::PodpaneThemeExt;

const MAX_RENDERED_IMAGES: usize = 120;

pub fn render_images(
    state: &AppState,
    search_input: &Entity<InputState>,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    if let Some((inspect, layers)) = &state.inspected_image {
        return render_image_inspect(state, inspect, layers, cx);
    }

    let tokens = cx.podpane_theme().tokens.clone();
    let total = state.images.len();
    let in_use = state.images.iter().filter(|i| i.in_use).count();
    let dangling = state.images.iter().filter(|i| i.dangling).count();
    let unused = state
        .images
        .iter()
        .filter(|i| !i.in_use && !i.dangling)
        .count();
    let filtered = state.filtered_images();
    let shown = filtered.len();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .flex_wrap()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(img_filter_btn(
                            "img-filter-all",
                            format!("All ({total})"),
                            state.image_filter == ImageFilter::All,
                            ImageFilter::All,
                            cx,
                        ))
                        .child(img_filter_btn(
                            "img-filter-used",
                            format!("In Use ({in_use})"),
                            state.image_filter == ImageFilter::InUse,
                            ImageFilter::InUse,
                            cx,
                        ))
                        .child(img_filter_btn(
                            "img-filter-unused",
                            format!("Unused ({unused})"),
                            state.image_filter == ImageFilter::Unused,
                            ImageFilter::Unused,
                            cx,
                        ))
                        .child(img_filter_btn(
                            "img-filter-dangling",
                            format!("Dangling ({dangling})"),
                            state.image_filter == ImageFilter::Dangling,
                            ImageFilter::Dangling,
                            cx,
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(render_search_filter_bar(
                            "img-search-input",
                            search_input,
                            !state.image_search.trim().is_empty(),
                            cx,
                        ))
                        .child(
                            PaneButton::new(
                                "img-sort-btn",
                                format!("Sort: {}", state.image_sort.label()),
                            )
                            .secondary()
                            .compact_height()
                            .icon(IconName::ArrowUpDown)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state
                                    .update(cx, |s, _| s.image_sort = s.image_sort.next());
                                cx.notify();
                            })),
                        )
                        .child(
                            PaneButton::new("img-check-updates", "Check Updates")
                                .secondary()
                                .compact_height()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state
                                        .update(cx, |s, _| s.check_updates_for_workloads());
                                    cx.notify();
                                })),
                        )
                        .child(
                            PaneButton::new("images-pull-btn", "Pull Image")
                                .primary()
                                .compact_height()
                                .icon(IconName::Download)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.state.update(cx, |s, _| {
                                        s.active_overlay = ActiveOverlay::PullImage;
                                    });
                                    cx.notify();
                                })),
                        ),
                ),
        )
        .when(filtered.is_empty(), |col| {
            col.child(
                EmptyState::new(
                    IconName::Layers,
                    "No images found",
                    "Pull an OCI image or import a tar archive to get started.",
                )
                .action(
                    PaneButton::new("img-empty-pull", "Pull Image")
                        .primary()
                        .icon(IconName::Download)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| {
                                s.active_overlay = ActiveOverlay::PullImage;
                            });
                            cx.notify();
                        })),
                ),
            )
        })
        .when(!filtered.is_empty(), |col| {
            col.child(
                div()
                    .w_full()
                    .rounded(tokens.radius_card)
                    .bg(tokens.bg_elevated)
                    .border_1()
                    .border_color(tokens.line_hairline)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .h(px(32.0))
                            .px(px(12.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .text_size(px(11.0))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(tokens.text_muted)
                            .child(div().flex_1().child("Image"))
                            .child(div().w(px(110.0)).child("Tag"))
                            .child(div().w(px(110.0)).child("ID"))
                            .child(div().w(px(80.0)).child("Size"))
                            .child(div().w(px(110.0)).child("Status"))
                            .child(div().w(px(110.0)).child("Actions")),
                    )
                    .children(
                        filtered
                            .into_iter()
                            .take(MAX_RENDERED_IMAGES)
                            .map(|img| render_image_row(img, cx)),
                    ),
            )
        })
        .when(shown > MAX_RENDERED_IMAGES, |col| {
            col.child(
                div()
                    .text_size(px(11.0))
                    .text_color(tokens.text_muted)
                    .child(format!("Showing {MAX_RENDERED_IMAGES} of {shown} images.")),
            )
        })
        .into_any_element()
}

fn render_image_row(img: &ImageSummary, cx: &mut Context<crate::shell::AppRoot>) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let short_id = img
        .id
        .0
        .strip_prefix("sha256:")
        .unwrap_or(&img.id.0)
        .chars()
        .take(12)
        .collect::<String>();
    let id_inspect = img.id.clone();
    let id_rm = img.id.clone();
    let full_label = format!("{}:{}", img.repository, img.tag);

    div()
        .id(format!("img-row-{}", img.id.0))
        .test_support()
        .h(tokens.row_height)
        .px(px(12.0))
        .border_t_1()
        .border_color(tokens.line_hairline)
        .flex()
        .items_center()
        .gap(px(10.0))
        .cursor_pointer()
        .hover(|s| s.bg(tokens.bg_hover))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.trigger_image_inspect(id_inspect.clone(), cx);
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.0))
                .font_weight(gpui_kit::FontWeight::MEDIUM)
                .text_color(if img.dangling {
                    tokens.text_muted
                } else {
                    tokens.text_primary
                })
                .truncate()
                .child(img.repository.clone()),
        )
        .child(
            div()
                .w(px(110.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .truncate()
                .child(img.tag.clone()),
        )
        .child(
            div()
                .w(px(110.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_muted)
                .child(short_id),
        )
        .child(
            div()
                .w(px(80.0))
                .font_family("JetBrainsMono Nerd Font")
                .text_size(px(11.0))
                .text_color(tokens.text_secondary)
                .child(format_bytes_compact(img.size_bytes)),
        )
        .child(
            div()
                .w(px(110.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(if img.in_use {
                    StatusBadge::new("In Use", BadgeTone::Green)
                } else if img.dangling {
                    StatusBadge::new("Dangling", BadgeTone::Amber)
                } else {
                    StatusBadge::new("Unused", BadgeTone::Neutral)
                }),
        )
        .child(
            div()
                .w(px(110.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    IconButton::new(format!("img-run-{}", img.id.0), IconName::Play).on_click(
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.state.update(cx, |s, _| s.navigate(AppRoute::Deploy));
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    IconButton::new(format!("img-rm-{}", img.id.0), IconName::Trash).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.state.update(cx, |s, _| {
                                s.pending_confirm = Some(ConfirmActionKind::RemoveImage {
                                    id: id_rm.clone(),
                                    label: full_label.clone(),
                                });
                                s.active_overlay = ActiveOverlay::ConfirmAction;
                            });
                            cx.notify();
                        }),
                    ),
                ),
        )
        .into_any_element()
}

fn render_image_inspect(
    state: &AppState,
    inspect: &ImageInspect,
    layers: &[ImageLayer],
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let max_layer_bytes = layers
        .iter()
        .map(|l| l.size_bytes)
        .max()
        .unwrap_or(1)
        .max(1);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    PaneButton::new("img-back-btn", "Images")
                        .secondary()
                        .compact_height()
                        .icon(IconName::ArrowLeft)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.state.update(cx, |s, _| s.inspected_image = None);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .text_size(px(15.0))
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child(format!(
                            "{}:{}",
                            inspect.summary.repository, inspect.summary.tag
                        )),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(6.0))
                .child(img_tab_btn(
                    "img-tab-overview",
                    "Overview",
                    state.inspected_image_tab == ImageInspectTab::Overview,
                    ImageInspectTab::Overview,
                    cx,
                ))
                .child(img_tab_btn(
                    "img-tab-layers",
                    "Layers",
                    state.inspected_image_tab == ImageInspectTab::Layers,
                    ImageInspectTab::Layers,
                    cx,
                )),
        )
        .child(
            SectionCard::new("Image Inspect").child(match state.inspected_image_tab {
                ImageInspectTab::Overview => div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .font_family("JetBrainsMono Nerd Font")
                    .text_size(px(12.0))
                    .child(format!("ID: {}", inspect.summary.id.0))
                    .child(format!(
                        "OS / Arch: {} / {}",
                        inspect.os, inspect.architecture
                    ))
                    .child(format!(
                        "Size: {}",
                        format_bytes_compact(inspect.summary.size_bytes)
                    ))
                    .child(format!("WorkingDir: {}", inspect.working_dir))
                    .child(format!("Cmd: {:?}", inspect.cmd))
                    .into_any_element(),
                ImageInspectTab::Layers => div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .children(layers.iter().map(|layer| {
                        let ratio =
                            (layer.size_bytes as f32 / max_layer_bytes as f32).clamp(0.05, 1.0);
                        let bar_color = if layer.size_bytes == max_layer_bytes {
                            tokens.accent_default
                        } else {
                            tokens.chart_neutral
                        };
                        div()
                            .p(px(8.0))
                            .rounded(tokens.radius_control)
                            .bg(tokens.bg_inset)
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .justify_between()
                                    .font_family("JetBrainsMono Nerd Font")
                                    .text_size(px(11.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .truncate()
                                            .text_color(tokens.text_secondary)
                                            .child(layer.instruction.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_color(tokens.text_muted)
                                            .child(format_bytes_compact(layer.size_bytes)),
                                    ),
                            )
                            .child(
                                div()
                                    .h(px(4.0))
                                    .w_full()
                                    .rounded(tokens.radius_bar)
                                    .bg(tokens.chart_track)
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui_kit::relative(ratio))
                                            .rounded(tokens.radius_bar)
                                            .bg(bar_color),
                                    ),
                            )
                    }))
                    .into_any_element(),
            }),
        )
        .into_any_element()
}

fn img_filter_btn(
    id: &'static str,
    label: String,
    active: bool,
    filter: ImageFilter,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(28.0))
        .px(px(10.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_control
        })
        .border_1()
        .border_color(if active {
            tokens.line_strong
        } else {
            tokens.line_hairline
        })
        .flex()
        .items_center()
        .text_size(px(12.0))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.image_filter = filter);
            cx.notify();
        }))
        .child(label)
}

fn img_tab_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    tab: ImageInspectTab,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .px(px(10.0))
        .py(px(5.0))
        .rounded(tokens.radius_control)
        .bg(if active {
            tokens.bg_selected
        } else {
            tokens.bg_control
        })
        .border_1()
        .border_color(if active {
            tokens.line_strong
        } else {
            tokens.line_hairline
        })
        .text_size(px(12.0))
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| s.inspected_image_tab = tab);
            cx.notify();
        }))
        .child(label)
}
