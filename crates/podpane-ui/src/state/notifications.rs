use super::AppState;
use super::types::{
    BackgroundTask, NotificationEntry, NotificationSeverity, ToastItem, ToastKind,
    current_unix_secs, format_utc_hms,
};

impl AppState {
    pub fn push_notification(
        &mut self,
        severity: NotificationSeverity,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) {
        let title_str = title.into();
        let detail_str = detail.into();
        let id = self.next_notification_id;
        self.next_notification_id = self.next_notification_id.saturating_add(1);
        self.notifications.insert(
            0,
            NotificationEntry {
                id,
                severity,
                title: title_str.clone(),
                detail: detail_str.clone(),
                timestamp: format_utc_hms(current_unix_secs()),
                read: false,
            },
        );
        if self.notifications.len() > 100 {
            self.notifications.truncate(100);
        }
        let summary = if detail_str.is_empty() || detail_str == title_str {
            title_str
        } else {
            format!("{title_str}: {detail_str}")
        };
        let single_line = summary.replace(['\r', '\n'], " ");
        self.status_notice = Some(single_line);
    }

    pub fn unread_notification_count(&self) -> usize {
        self.notifications.iter().filter(|n| !n.read).count()
    }

    pub fn unread_error_count(&self) -> usize {
        self.notifications
            .iter()
            .filter(|n| !n.read && n.severity == NotificationSeverity::Error)
            .count()
    }

    pub fn mark_all_notifications_read(&mut self) {
        for n in &mut self.notifications {
            n.read = true;
        }
    }

    pub fn clear_notifications(&mut self) {
        self.notifications.clear();
    }

    pub fn start_background_task(
        &mut self,
        id: impl Into<String>,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) {
        let task_id = id.into();
        let title_str = title.into();
        let detail_str = detail.into();
        self.tasks.retain(|t| t.id != task_id);
        self.tasks.push(BackgroundTask {
            id: task_id.clone(),
            title: title_str.clone(),
            detail: detail_str.clone(),
            progress: 0.35,
        });
        self.upsert_toast_loading(task_id, title_str, Some(detail_str));
    }

    pub fn update_background_task(
        &mut self,
        id: &str,
        detail: impl Into<String>,
        progress: Option<f32>,
    ) {
        let detail_str = detail.into();
        let Some(task) = self.tasks.iter_mut().find(|t| t.id == id) else {
            return;
        };
        task.detail = detail_str.clone();
        if let Some(value) = progress {
            task.progress = value.clamp(0.0, 1.0);
        }
        let title = task.title.clone();
        self.upsert_toast_loading(id, title, Some(detail_str));
    }

    pub fn finish_background_task_success(
        &mut self,
        id: &str,
        title: impl Into<String>,
        detail: Option<String>,
    ) {
        self.tasks.retain(|t| t.id != id);
        let title_str = title.into();
        self.finish_toast_success(id, title_str.clone(), detail.clone());
        self.push_notification(
            NotificationSeverity::Info,
            title_str,
            detail.unwrap_or_default(),
        );
    }

    pub fn finish_background_task_error(
        &mut self,
        id: &str,
        title: impl Into<String>,
        detail: impl Into<String>,
    ) {
        self.tasks.retain(|t| t.id != id);
        let title_str = title.into();
        let detail_str = detail.into();
        self.finish_toast_error(id, title_str.clone(), Some(detail_str.clone()));
        self.push_notification(NotificationSeverity::Error, title_str, detail_str);
    }

    pub fn upsert_toast_loading(
        &mut self,
        id: impl Into<String>,
        title: impl Into<String>,
        detail: Option<String>,
    ) {
        let tid = id.into();
        let item = ToastItem {
            id: tid.clone(),
            kind: ToastKind::InProgress,
            title: title.into(),
            detail,
            created_unix: current_unix_secs(),
        };
        if let Some(existing) = self.toasts.iter_mut().find(|t| t.id == tid) {
            *existing = item;
        } else {
            self.toasts.push(item);
            if self.toasts.len() > 5 {
                let overflow = self.toasts.len() - 5;
                self.toasts.drain(0..overflow);
            }
        }
    }

    pub fn finish_toast_success(
        &mut self,
        id: &str,
        title: impl Into<String>,
        detail: Option<String>,
    ) {
        let item = ToastItem {
            id: id.to_string(),
            kind: ToastKind::Success,
            title: title.into(),
            detail,
            created_unix: current_unix_secs(),
        };
        if let Some(existing) = self.toasts.iter_mut().find(|t| t.id == id) {
            *existing = item;
        } else {
            self.toasts.push(item);
        }
    }

    pub fn finish_toast_error(
        &mut self,
        id: &str,
        title: impl Into<String>,
        detail: Option<String>,
    ) {
        let item = ToastItem {
            id: id.to_string(),
            kind: ToastKind::Error,
            title: title.into(),
            detail,
            created_unix: current_unix_secs(),
        };
        if let Some(existing) = self.toasts.iter_mut().find(|t| t.id == id) {
            *existing = item;
        } else {
            self.toasts.push(item);
        }
    }

    pub fn dismiss_toast(&mut self, id: &str) {
        self.toasts.retain(|t| t.id != id);
    }
}
