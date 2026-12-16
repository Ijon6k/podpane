use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, ElementId, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, RenderOnce, SharedString, StatefulInteractiveElement, Styled, TestSupportExt as _,
    Window, div, px,
};

use crate::icons::lucide_icon;
use crate::theme::PodpaneThemeExt;

type ClickCallback = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(IntoElement)]
pub struct PaneButton {
    id: ElementId,
    label: SharedString,
    variant: ButtonVariant,
    icon: Option<IconName>,
    height: Pixels,
    disabled: bool,
    on_click: Option<ClickCallback>,
}

impl std::fmt::Debug for PaneButton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaneButton")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("variant", &self.variant)
            .finish_non_exhaustive()
    }
}

impl PaneButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            variant: ButtonVariant::Secondary,
            icon: None,
            height: px(30.0),
            disabled: false,
            on_click: None,
        }
    }

    pub fn primary(mut self) -> Self {
        self.variant = ButtonVariant::Primary;
        self
    }

    pub fn secondary(mut self) -> Self {
        self.variant = ButtonVariant::Secondary;
        self
    }

    pub fn ghost(mut self) -> Self {
        self.variant = ButtonVariant::Ghost;
        self
    }

    pub fn danger(mut self) -> Self {
        self.variant = ButtonVariant::Danger;
        self
    }

    pub fn compact_height(mut self) -> Self {
        self.height = px(28.0);
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for PaneButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = &cx.podpane_theme().tokens;

        let (bg, border, fg, hover_bg): (Hsla, Option<Hsla>, Hsla, Hsla) = match self.variant {
            ButtonVariant::Primary => (
                tokens.accent_default,
                None,
                tokens.text_on_accent,
                tokens.accent_fg,
            ),
            ButtonVariant::Secondary => (
                tokens.bg_control,
                Some(tokens.line_strong),
                tokens.text_primary,
                tokens.bg_hover,
            ),
            ButtonVariant::Ghost => (
                gpui_kit::transparent_black(),
                None,
                tokens.text_secondary,
                tokens.bg_hover,
            ),
            ButtonVariant::Danger => (
                tokens.status_rose_soft,
                None,
                tokens.status_rose,
                tokens.status_rose_soft,
            ),
        };

        let left_pad = if self.icon.is_some() {
            px(10.0)
        } else {
            px(12.0)
        };

        div()
            .id(self.id)
            .test_support()
            .h(self.height)
            .px(px(12.0))
            .pl(left_pad)
            .rounded(tokens.radius_control)
            .bg(bg)
            .when_some(border, |this, b| this.border_1().border_color(b))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .text_size(px(13.0))
            .font_weight(gpui_kit::FontWeight::MEDIUM)
            .text_color(fg)
            .when(self.disabled, |this| this.opacity(0.45))
            .when(!self.disabled, |this| {
                this.cursor_pointer()
                    .hover(|s| s.bg(hover_bg))
                    .when_some(self.on_click, |this, cb| {
                        this.on_click(move |ev, window, cx| cb(ev, window, cx))
                    })
            })
            .when_some(self.icon, |this, icon| {
                this.child(lucide_icon(icon, px(15.0), fg))
            })
            .child(self.label)
    }
}

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: IconName,
    size: Pixels,
    icon_size: Pixels,
    active: bool,
    on_click: Option<ClickCallback>,
}

impl std::fmt::Debug for IconButton {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IconButton")
            .field("id", &self.id)
            .field("active", &self.active)
            .finish_non_exhaustive()
    }
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: IconName) -> Self {
        Self {
            id: id.into(),
            icon,
            size: px(24.0),
            icon_size: px(14.0),
            active: false,
            on_click: None,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    pub fn icon_size(mut self, size: Pixels) -> Self {
        self.icon_size = size;
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = &cx.podpane_theme().tokens;
        let fg = if self.active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        };
        let bg = if self.active {
            tokens.bg_selected
        } else {
            gpui_kit::transparent_black()
        };

        div()
            .id(self.id)
            .test_support()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, window, _| {
                window.prevent_default();
            })
            .size(self.size)
            .rounded(px(5.0))
            .bg(bg)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(tokens.bg_hover))
            .when_some(self.on_click, |this, cb| {
                this.on_click(move |ev, window, cx| cb(ev, window, cx))
            })
            .child(lucide_icon(self.icon, self.icon_size, fg))
    }
}
