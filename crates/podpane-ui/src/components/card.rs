use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Hsla, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window,
    div, px, relative,
};

use crate::icons::lucide_icon;
use crate::theme::PodpaneThemeExt;

#[derive(Debug, Clone)]
pub enum MetricVisual {
    Progress {
        ratio: f32,
    },
    SparkBars {
        samples: Vec<f32>,
        alert_threshold: f32,
    },
    None,
}

#[derive(Debug, IntoElement)]
pub struct MetricCard {
    label: SharedString,
    value: SharedString,
    value_accent: Option<Hsla>,
    visual: MetricVisual,
}

impl MetricCard {
    pub fn new(label: impl Into<SharedString>, value: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            value_accent: None,
            visual: MetricVisual::None,
        }
    }

    pub fn value_color(mut self, color: Hsla) -> Self {
        self.value_accent = Some(color);
        self
    }

    pub fn visual(mut self, visual: MetricVisual) -> Self {
        self.visual = visual;
        self
    }
}

impl RenderOnce for MetricCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = &cx.podpane_theme().tokens;
        let value_color = self.value_accent.unwrap_or(tokens.text_primary);

        let visual_el: AnyElement = match self.visual {
            MetricVisual::Progress { ratio } => {
                let pct = ratio.clamp(0.0, 1.0);
                div()
                    .h(px(32.0))
                    .w_full()
                    .flex()
                    .items_end()
                    .pb(px(4.0))
                    .child(
                        div()
                            .h(px(6.0))
                            .w_full()
                            .rounded(tokens.radius_bar)
                            .bg(tokens.chart_track)
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(pct))
                                    .rounded(tokens.radius_bar)
                                    .bg(tokens.accent_default),
                            ),
                    )
                    .into_any_element()
            }
            MetricVisual::SparkBars {
                samples,
                alert_threshold,
            } => div()
                .h(px(32.0))
                .w_full()
                .flex()
                .items_end()
                .gap(px(4.0))
                .children(samples.into_iter().take(16).map(|sample| {
                    let clamped = sample.clamp(0.08, 1.0);
                    let color = if sample >= alert_threshold {
                        tokens.status_amber
                    } else {
                        tokens.chart_neutral
                    };
                    div()
                        .flex_1()
                        .h(px(28.0 * clamped))
                        .rounded(tokens.radius_bar)
                        .bg(color)
                }))
                .into_any_element(),
            MetricVisual::None => div().h(px(32.0)).into_any_element(),
        };

        div()
            .flex_1()
            .min_w_0()
            .h(px(116.0))
            .px(px(16.0))
            .py(px(14.0))
            .rounded(tokens.radius_card)
            .bg(tokens.bg_elevated)
            .border_1()
            .border_color(tokens.line_hairline)
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(16.0))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(tokens.text_secondary)
                            .child(self.label),
                    )
                    .child(
                        div()
                            .font_family("JetBrainsMono Nerd Font")
                            .text_size(px(20.0))
                            .line_height(px(26.0))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(value_color)
                            .child(self.value),
                    ),
            )
            .child(visual_el)
    }
}

#[derive(IntoElement)]
pub struct SectionCard {
    title: SharedString,
    subtitle: Option<SharedString>,
    header_right: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl std::fmt::Debug for SectionCard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SectionCard")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

impl SectionCard {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            subtitle: None,
            header_right: None,
            children: Vec::new(),
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    pub fn header_right(mut self, el: impl IntoElement) -> Self {
        self.header_right = Some(el.into_any_element());
        self
    }

    pub fn child(mut self, el: impl IntoElement) -> Self {
        self.children.push(el.into_any_element());
        self
    }

    pub fn children<I>(mut self, items: I) -> Self
    where
        I: IntoIterator,
        I::Item: IntoElement,
    {
        for item in items {
            self.children.push(item.into_any_element());
        }
        self
    }
}

impl RenderOnce for SectionCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = &cx.podpane_theme().tokens;

        div()
            .w_full()
            .rounded(tokens.radius_card)
            .bg(tokens.bg_elevated)
            .border_1()
            .border_color(tokens.line_hairline)
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(16.0))
                    .py(px(12.0))
                    .border_b_1()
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
                                    .text_size(px(13.0))
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .text_color(tokens.text_primary)
                                    .child(self.title),
                            )
                            .when_some(self.subtitle, |this, sub| {
                                this.child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(tokens.text_muted)
                                        .child(sub),
                                )
                            }),
                    )
                    .when_some(self.header_right, |this, right| this.child(right)),
            )
            .child(
                div()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .children(self.children),
            )
    }
}

#[derive(IntoElement)]
pub struct EmptyState {
    icon: IconName,
    title: SharedString,
    description: SharedString,
    actions: Vec<AnyElement>,
}

impl std::fmt::Debug for EmptyState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmptyState")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

impl EmptyState {
    pub fn new(
        icon: IconName,
        title: impl Into<SharedString>,
        description: impl Into<SharedString>,
    ) -> Self {
        Self {
            icon,
            title: title.into(),
            description: description.into(),
            actions: Vec::new(),
        }
    }

    pub fn action(mut self, el: impl IntoElement) -> Self {
        self.actions.push(el.into_any_element());
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = &cx.podpane_theme().tokens;

        div()
            .flex_1()
            .w_full()
            .min_h(px(260.0))
            .rounded(tokens.radius_card)
            .bg(tokens.bg_elevated)
            .border_1()
            .border_color(tokens.line_hairline)
            .p(px(24.0))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            .child(
                div()
                    .size(px(36.0))
                    .rounded(tokens.radius_control)
                    .bg(tokens.bg_inset)
                    .border_1()
                    .border_color(tokens.line_hairline)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(lucide_icon(self.icon, px(16.0), tokens.text_secondary)),
            )
            .child(
                div()
                    .text_size(px(15.0))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .text_color(tokens.text_primary)
                    .child(self.title),
            )
            .child(
                div()
                    .max_w(px(380.0))
                    .text_center()
                    .text_size(px(12.0))
                    .text_color(tokens.text_muted)
                    .child(self.description),
            )
            .when(!self.actions.is_empty(), |this| {
                this.child(
                    div()
                        .pt(px(6.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .children(self.actions),
                )
            })
    }
}
