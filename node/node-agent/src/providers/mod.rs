//! Provider adapters used by the CloudForge Node Agent.

pub mod incus;

use serde::Serialize;

/// Stable provider identity exposed by the node agent.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    Incus,
}

/// Common read-only health information for a compute provider.
#[derive(Debug, Clone, Serialize)]
pub struct ProviderHealth {
    pub schema_version: u32,
    pub provider: ProviderKind,
    pub client_available: bool,
    pub daemon_reachable: bool,
    pub inventory_available: bool,
    pub provider_ready: bool,
    pub version: Option<String>,
    pub instance_count: usize,
    pub blockers: Vec<&'static str>,
}

/// Read-only provider contract. Lifecycle operations will be added only after
/// node enrollment, authorization, audit, storage, and network gates exist.
pub trait ComputeProvider {
    fn health(&self) -> ProviderHealth;
}
