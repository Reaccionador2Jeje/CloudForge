use axum::Json;
use serde::Serialize;

/// Provider lifecycle is intentionally explicit: a preflight is not a live worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderState {
    Planned,
    PreflightOnly,
}

#[derive(Debug, Serialize)]
pub struct ComputeProviderInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub state: ProviderState,
    pub virtualization: &'static str,
    pub requires: &'static [&'static str],
    pub supports: &'static [&'static str],
    pub description: &'static str,
}

fn provider_catalog() -> Vec<ComputeProviderInfo> {
    vec![
        ComputeProviderInfo {
            id: "nelroot",
            name: "NELRoot",
            state: ProviderState::PreflightOnly,
            virtualization: "host_kernel_linux_runtime",
            requires: &["linux_host", "nelroot_cli", "supported_host_kernel", "trusted_cloudforge_node"],
            supports: &["host_capability_detection", "same_architecture_linux_execution", "linux_shell_runtime_target"],
            description: "First-party Linux runtime integration. The Node Agent can inspect NELRoot engine status; tenant workload execution remains disabled pending node trust, isolation, supervision, storage, networking, and terminal brokering.",
        },
        ComputeProviderInfo {
            id: "qemu-kvm",
            name: "QEMU/KVM",
            state: ProviderState::Planned,
            virtualization: "hardware_virtualization",
            requires: &[
                "linux_host",
                "qemu_system",
                "kvm_device",
                "trusted_cloudforge_node",
                "scheduler",
                "storage_provider",
                "network_provider",
            ],
            supports: &[
                "virtual_machines",
                "cpu_and_memory_configuration",
                "virtual_disks",
                "virtual_network_interfaces",
            ],
            description: "Target virtual-machine provider. Execution, node orchestration, storage, networking, and scheduling are not implemented yet.",
        },
    ]
}

pub async fn list_providers() -> Json<Vec<ComputeProviderInfo>> {
    Json(provider_catalog())
}

#[cfg(test)]
mod tests {
    use super::{provider_catalog, ProviderState};

    #[test]
    fn qemu_provider_is_not_advertised_as_available() {
        let providers = provider_catalog();
        let qemu = providers
            .iter()
            .find(|provider| provider.id == "qemu-kvm")
            .unwrap();
        assert_eq!(qemu.state, ProviderState::Planned);
    }

    #[test]
    fn nelroot_is_only_preflight_enabled() {
        let providers = provider_catalog();
        let nelroot = providers
            .iter()
            .find(|provider| provider.id == "nelroot")
            .unwrap();
        assert_eq!(nelroot.state, ProviderState::PreflightOnly);
        assert!(nelroot.requires.contains(&"nelroot_cli"));
        assert!(nelroot
            .supports
            .contains(&"same_architecture_linux_execution"));
        assert!(nelroot.description.contains("remains disabled"));
    }
}
