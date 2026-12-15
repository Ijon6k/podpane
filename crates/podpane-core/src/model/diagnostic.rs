use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DiagnosticError {
    pub code: String,
    pub title: String,
    pub host_label: String,
    pub endpoint: String,
    pub raw_message: String,
    pub suggested_fix: Option<String>,
    pub retryable: bool,
}

impl DiagnosticError {
    pub fn new(
        code: impl Into<String>,
        title: impl Into<String>,
        host_label: impl Into<String>,
        endpoint: impl Into<String>,
        raw_message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            title: title.into(),
            host_label: host_label.into(),
            endpoint: endpoint.into(),
            raw_message: raw_message.into(),
            suggested_fix: None,
            retryable: true,
        }
    }

    pub fn with_suggested_fix(mut self, fix: impl Into<String>) -> Self {
        self.suggested_fix = Some(fix.into());
        self
    }

    pub fn with_retryable(mut self, retryable: bool) -> Self {
        self.retryable = retryable;
        self
    }
}
