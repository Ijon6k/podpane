pub mod deploy;
pub mod hosts;
pub mod terminal;
pub mod tunnels;
pub mod workloads;

use std::time::Duration;

use gpui_kit::Context;

use crate::shell::AppRoot;

pub(super) fn schedule_toast_dismiss(cx: &mut Context<AppRoot>, toast_id: String, delay_secs: u64) {
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(Duration::from_secs(delay_secs))
            .await;
        let _ = this.update(cx, |app_root, cx| {
            let had = app_root
                .state
                .read(cx)
                .toasts
                .iter()
                .any(|t| t.id == toast_id);
            if had {
                app_root.state.update(cx, |s, _| s.dismiss_toast(&toast_id));
                cx.notify();
            }
        });
    })
    .detach();
}
