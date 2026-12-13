//! Defaults for the deploy form only. Dashboard values are collected live by
//! `backend::Sampler` and `backend::storage_report`.

use gpui_kit::SharedString;

pub fn env_rows() -> Vec<(SharedString, SharedString)> {
    vec![
        ("TZ".into(), "Asia/Jakarta".into()),
        ("NODE_ENV".into(), "production".into()),
    ]
}
