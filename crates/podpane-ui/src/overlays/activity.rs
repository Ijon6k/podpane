use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, TestSupportExt as _, div, px, relative,
};

use crate::components::{BadgeTone, IconButton, PaneButton, StatusBadge};
use crate::state::{ActivityTab, AppState, NotificationSeverity};
use crate::theme::PodpaneThemeExt;

use super::overlay_card_shell;

pub fn render_activity_popover(
    state: &AppState,
    cx: &mut Context<crate::shell::AppRoot>,
) -> AnyElement {
    let tokens = cx.podpane_theme().tokens.clone();
    let is_notifs = state.activity_tab == ActivityTab::Notifications;
    let notif_count = state.notifications.len();
    let task_count = state.tasks.len();

    div()
        .absolute()
        .inset_0()
        .pt(px(40.0))
        .pr(px(16.0))
        .flex()
        .items_start()
        .justify_end()
        .child(
            overlay_card_shell(cx, px(400.0))
                .id("activity-popover")
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .px(px(14.0))
                        .py(px(10.0))
                        .border_b_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(tokens.text_primary)
                                .child("Activity & Notifications"),
                        )
                        .child(div().flex().items_center().gap(px(4.0)).when(
                            is_notifs && notif_count > 0,
                            |row| {
                                row.child(
                                    PaneButton::new("activity-mark-read", "Mark read")
                                        .ghost()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.mark_all_notifications_read();
                                            });
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    PaneButton::new("activity-clear-notifs", "Clear")
                                        .ghost()
                                        .compact_height()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.state.update(cx, |s, _| {
                                                s.clear_notifications();
                                            });
                                            cx.notify();
                                        })),
                                )
                            },
                        )),
                )
                .child(
                    div()
                        .px(px(12.0))
                        .py(px(8.0))
                        .border_b_1()
                        .border_color(tokens.line_hairline)
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(tab_pill(
                            "activity-tab-notifs",
                            format!("Notifications ({notif_count})"),
                            is_notifs,
                            ActivityTab::Notifications,
                            cx,
                        ))
                        .child(tab_pill(
                            "activity-tab-tasks",
                            format!("Tasks ({task_count})"),
                            !is_notifs,
                            ActivityTab::Tasks,
                            cx,
                        )),
                )
                .child(
                    div()
                        .id("activity-popover-scroll")
                        .max_h(px(360.0))
                        .overflow_y_scrollbar()
                        .p(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .when(is_notifs, |col| {
                            col.when(state.notifications.is_empty(), |c| {
                                c.child(
                                    div()
                                        .py(px(20.0))
                                        .flex()
                                        .justify_center()
                                        .text_size(px(12.0))
                                        .text_color(tokens.text_muted)
                                        .child("No system errors or notifications yet"),
                                )
                            })
                            .children(state.notifications.iter().map(|item| {
                                let (badge_label, tone) = match item.severity {
                                    NotificationSeverity::Error => ("Error", BadgeTone::Rose),
                                    NotificationSeverity::Warning => ("Warning", BadgeTone::Amber),
                                    NotificationSeverity::Info => ("Info", BadgeTone::Accent),
                                };
                                let copy_text =
                                    format!("[{}] {}: {}", item.timestamp, item.title, item.detail);
                                div()
                                    .id(("notif-item", item.id as usize))
                                    .p(px(10.0))
                                    .rounded(tokens.radius_control)
                                    .bg(if item.read {
                                        tokens.bg_inset
                                    } else {
                                        tokens.bg_control
                                    })
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(6.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .min_w_0()
                                                    .child(StatusBadge::new(badge_label, tone))
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .font_weight(
                                                                gpui_kit::FontWeight::MEDIUM,
                                                            )
                                                            .text_color(tokens.text_primary)
                                                            .truncate()
                                                            .child(item.title.clone()),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.0))
                                                    .flex_shrink_0()
                                                    .child(
                                                        div()
                                                            .font_family("JetBrainsMono Nerd Font")
                                                            .text_size(px(10.0))
                                                            .text_color(tokens.text_muted)
                                                            .child(item.timestamp.clone()),
                                                    )
                                                    .child(
                                                        IconButton::new(
                                                            ("notif-copy", item.id as usize),
                                                            IconName::Copy,
                                                        )
                                                        .on_click(move |_, _, cx| {
                                                            cx.write_to_clipboard(
                                                                ClipboardItem::new_string(
                                                                    copy_text.clone(),
                                                                ),
                                                            );
                                                        }),
                                                    ),
                                            ),
                                    )
                                    .when(!item.detail.is_empty(), |card| {
                                        card.child(
                                            div()
                                                .font_family("JetBrainsMono Nerd Font")
                                                .text_size(px(11.0))
                                                .text_color(tokens.text_secondary)
                                                .child(item.detail.clone()),
                                        )
                                    })
                            }))
                        })
                        .when(!is_notifs, |col| {
                            col.when(state.tasks.is_empty(), |c| {
                                c.child(
                                    div()
                                        .py(px(20.0))
                                        .flex()
                                        .justify_center()
                                        .text_size(px(12.0))
                                        .text_color(tokens.text_muted)
                                        .child("No active background tasks"),
                                )
                            })
                            .children(state.tasks.iter().map(|task| {
                                let pct = task.progress.clamp(0.0, 1.0);
                                div()
                                    .p(px(10.0))
                                    .rounded(tokens.radius_control)
                                    .bg(tokens.bg_inset)
                                    .border_1()
                                    .border_color(tokens.line_hairline)
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(tokens.text_primary)
                                            .child(task.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(11.0))
                                            .text_color(tokens.text_muted)
                                            .child(task.detail.clone()),
                                    )
                                    .child(
                                        div()
                                            .h(px(4.0))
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
                            }))
                        }),
                ),
        )
        .into_any_element()
}

fn tab_pill(
    id: &'static str,
    label: String,
    active: bool,
    tab: ActivityTab,
    cx: &mut Context<crate::shell::AppRoot>,
) -> impl IntoElement {
    let tokens = &cx.podpane_theme().tokens;
    div()
        .id(id)
        .test_support()
        .h(px(24.0))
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
        .text_size(px(11.0))
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.state.update(cx, |s, _| {
                s.activity_tab = tab;
                if tab == ActivityTab::Notifications {
                    s.mark_all_notifications_read();
                }
            });
            cx.notify();
        }))
        .child(label)
}
