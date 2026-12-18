use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt as _, Window, div, px,
};
use podpane_core::safety::WriteLockMode;

use crate::icons::lucide_icon;
use crate::theme::PodpaneThemeExt;

type ClickCallback = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Green,
    Amber,
    Rose,
    Muted,
}

#[derive(Debug, IntoElement)]
pub struct StatusDot {
    tone: StatusTone,
    size: Pixels,
}

impl StatusDot {
    pub fn new(tone: StatusTone) -> Self {
        Self {
            tone,
            size: px(6.0),
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = &cx.podpane_theme().tokens;
        let color = match self.tone {
            StatusTone::Green => tokens.status_green,
            StatusTone::Amber => tokens.status_amber,
            StatusTone::Rose => tokens.status_rose,
            StatusTone::Muted => tokens.text_muted,
        };

        div()
            .size(self.size)
            .rounded_full()
            .bg(color)
            .flex_shrink_0()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
    Neutral,
    Accent,
    Green,
    Amber,
    Rose,
}

#[derive(Debug, IntoElement)]
pub struct StatusBadge {
    label: SharedString,
    tone: BadgeTone,
    mono: bool,
}

impl StatusBadge {
    pub fn new(label: impl Into<SharedString>, tone: BadgeTone) -> Self {
        Self {
            label: label.into(),
            tone,
            mono: false,
        }
    }

    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
}

impl RenderOnce for StatusBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = &cx.podpane_theme().tokens;
        let (bg, border, fg) = match self.tone {
            BadgeTone::Neutral => (
                tokens.bg_control,
                Some(tokens.line_hairline),
                tokens.text_secondary,
            ),
            BadgeTone::Accent => (tokens.accent_soft, None, tokens.accent_fg),
            BadgeTone::Green => (tokens.status_green_soft, None, tokens.status_green),
            BadgeTone::Amber => (
                tokens.status_amber_soft,
                Some(tokens.status_amber_line),
                tokens.status_amber,
            ),
            BadgeTone::Rose => (tokens.status_rose_soft, None, tokens.status_rose),
        };

        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .px(px(7.0))
            .py(px(2.0))
            .rounded(tokens.radius_kbd)
            .bg(bg)
            .when_some(border, |this, b| this.border_1().border_color(b))
            .when(self.mono, |this| {
                this.font_family("JetBrainsMono Nerd Font")
            })
            .text_size(px(11.0))
            .line_height(px(16.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(fg)
            .child(self.label)
    }
}

#[derive(IntoElement)]
pub struct WriteLockPill {
    id: ElementId,
    mode: WriteLockMode,
    on_click: Option<ClickCallback>,
}

impl std::fmt::Debug for WriteLockPill {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WriteLockPill")
            .field("id", &self.id)
            .field("mode", &self.mode)
            .finish_non_exhaustive()
    }
}

impl WriteLockPill {
    pub fn new(id: impl Into<ElementId>, mode: WriteLockMode) -> Self {
        Self {
            id: id.into(),
            mode,
            on_click: None,
        }
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for WriteLockPill {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = &cx.podpane_theme().tokens;
        let (bg, border, fg, icon, label) = match self.mode {
            WriteLockMode::ReadOnly => (
                tokens.status_amber_soft,
                tokens.status_amber_line,
                tokens.status_amber,
                IconName::Lock,
                "Safe Mode",
            ),
            WriteLockMode::UnlockedSession => (
                tokens.status_rose_soft,
                tokens.status_rose,
                tokens.status_rose,
                IconName::LockOpen,
                "Unlocked",
            ),
        };

        div()
            .id(self.id)
            .test_support()
            .h(px(28.0))
            .px(px(10.0))
            .rounded(tokens.radius_control)
            .bg(bg)
            .border_1()
            .border_color(border)
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_size(px(12.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(fg)
            .cursor_pointer()
            .when_some(self.on_click, |this, cb| {
                this.on_click(move |ev, window, cx| cb(ev, window, cx))
            })
            .child(lucide_icon(icon, px(13.0), fg))
            .child(label)
    }
}
