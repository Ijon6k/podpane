use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, TestSupportExt as _, Window, div, px,
};

use crate::icons::lucide_icon;
use crate::theme::PodpaneThemeExt;

type ClickCallback = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct NavItem {
    id: ElementId,
    label: SharedString,
    icon: IconName,
    count: Option<usize>,
    active: bool,
    collapsed: bool,
    on_click: Option<ClickCallback>,
}

impl std::fmt::Debug for NavItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NavItem")
            .field("id", &self.id)
            .field("label", &self.label)
            .field("active", &self.active)
            .finish_non_exhaustive()
    }
}

impl NavItem {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, icon: IconName) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon,
            count: None,
            active: false,
            collapsed: false,
            on_click: None,
        }
    }

    pub fn count(mut self, count: Option<usize>) -> Self {
        self.count = count;
        self
    }

    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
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

impl RenderOnce for NavItem {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = &cx.podpane_theme().tokens;
        let bg = if self.active {
            tokens.bg_selected
        } else {
            gpui_kit::transparent_black()
        };
        let fg = if self.active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        };
        let icon_color = if self.active {
            tokens.accent_fg
        } else {
            tokens.text_secondary
        };

        div()
            .id(self.id)
            .test_support()
            .h(tokens.nav_height)
            .w_full()
            .px(if self.collapsed { px(0.0) } else { px(10.0) })
            .rounded(tokens.radius_control)
            .bg(bg)
            .flex()
            .items_center()
            .when(self.collapsed, |this| this.justify_center())
            .when(!self.collapsed, |this| this.gap(px(10.0)))
            .cursor_pointer()
            .hover(|s| {
                if self.active {
                    s.bg(tokens.bg_selected)
                } else {
                    s.bg(tokens.bg_hover)
                }
            })
            .when_some(self.on_click, |this, cb| {
                this.on_click(move |ev, window, cx| cb(ev, window, cx))
            })
            .child(lucide_icon(self.icon, px(16.0), icon_color))
            .when(!self.collapsed, |this| {
                this.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.0))
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .text_color(fg)
                        .truncate()
                        .child(self.label),
                )
                .when_some(self.count.filter(|c| *c > 0), |this, count| {
                    this.child(
                        div()
                            .font_family("JetBrainsMono Nerd Font")
                            .text_size(px(11.0))
                            .text_color(tokens.text_muted)
                            .child(count.to_string()),
                    )
                })
            })
    }
}
