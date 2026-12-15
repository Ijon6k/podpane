use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NetworkId(pub String);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NetworkDriver {
    Bridge,
    Host,
    None,
    Overlay,
    Macvlan,
    Ipvlan,
    Custom(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpamConfig {
    pub subnet: Option<String>,
    pub gateway: Option<String>,
    pub ip_range: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttachedEndpoint {
    pub container_id: String,
    pub container_name: String,
    pub ipv4_address: Option<String>,
    pub ipv6_address: Option<String>,
    pub mac_address: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct NetworkSummary {
    pub id: NetworkId,
    pub name: String,
    pub driver: NetworkDriver,
    pub scope: String,
    pub internal: bool,
    pub ipv6_enabled: bool,
    pub ipam: Vec<IpamConfig>,
    pub attached: Vec<AttachedEndpoint>,
}

impl NetworkSummary {
    pub fn new(id: NetworkId, name: impl Into<String>, driver: NetworkDriver) -> Self {
        Self {
            id,
            name: name.into(),
            driver,
            scope: "local".to_string(),
            internal: false,
            ipv6_enabled: false,
            ipam: Vec::new(),
            attached: Vec::new(),
        }
    }
}
