use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ImageId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ImageSummary {
    pub id: ImageId,
    pub repository: String,
    pub tag: String,
    pub size_bytes: u64,
    pub created_unix: i64,
    pub in_use: bool,
    pub dangling: bool,
    pub update_available: bool,
}

impl ImageSummary {
    pub fn new(
        id: ImageId,
        repository: impl Into<String>,
        tag: impl Into<String>,
        size_bytes: u64,
    ) -> Self {
        Self {
            id,
            repository: repository.into(),
            tag: tag.into(),
            size_bytes,
            created_unix: 0,
            in_use: false,
            dangling: false,
            update_available: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImageLayer {
    pub digest: String,
    pub instruction: String,
    pub size_bytes: u64,
    pub created_unix: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ImageInspect {
    pub summary: ImageSummary,
    pub digest: String,
    pub os: String,
    pub architecture: String,
    pub author: Option<String>,
    pub entrypoint: Vec<String>,
    pub cmd: Vec<String>,
    pub working_dir: String,
    pub exposed_ports: Vec<String>,
    pub env: Vec<String>,
    pub labels: BTreeMap<String, String>,
    pub layers: Vec<ImageLayer>,
}

impl ImageInspect {
    pub fn new(summary: ImageSummary) -> Self {
        Self {
            summary,
            digest: String::new(),
            os: String::new(),
            architecture: String::new(),
            author: None,
            entrypoint: Vec::new(),
            cmd: Vec::new(),
            working_dir: String::new(),
            exposed_ports: Vec::new(),
            env: Vec::new(),
            labels: BTreeMap::new(),
            layers: Vec::new(),
        }
    }
}
