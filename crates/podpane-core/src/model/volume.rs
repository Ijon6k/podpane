use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct VolumeSummary {
    pub name: String,
    pub driver: String,
    pub mountpoint: String,
    pub size_bytes: Option<u64>,
    pub attached_to: Vec<String>,
    pub last_backup_unix: Option<i64>,
}

impl VolumeSummary {
    pub fn new(
        name: impl Into<String>,
        driver: impl Into<String>,
        mountpoint: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            driver: driver.into(),
            mountpoint: mountpoint.into(),
            size_bytes: None,
            attached_to: Vec::new(),
            last_backup_unix: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VolumeFileKind {
    File,
    Directory,
    Symlink,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeFileNode {
    pub name: String,
    pub path: String,
    pub kind: VolumeFileKind,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VolumeBackupRecord {
    pub volume_name: String,
    pub archive_path: String,
    pub size_bytes: u64,
    pub created_unix: i64,
}
