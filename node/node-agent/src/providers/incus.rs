//! Read-only Incus provider adapter.
//!
//! This adapter talks only to the local Incus socket using fixed CLI
//! arguments. It never accepts a remote name, shell fragment, or user command.

use std::process::{Command, Output};

use serde::Serialize;
use serde_json::Value;

use super::{ComputeProvider, ProviderHealth, ProviderKind};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct IncusInstance {
    pub name: String,
    pub status: String,
    pub instance_type: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IncusPreflight {
    pub health: ProviderHealth,
    pub instances: Vec<IncusInstance>,
    pub virtual_machine_support: bool,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct IncusProvider;

fn run_incus(args: &[&str]) -> Option<Output> {
    Command::new("incus")
        .arg("--force-local")
        .args(args)
        .output()
        .ok()
}

fn successful_output(args: &[&str]) -> Option<String> {
    let output = run_incus(args)?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout).ok()
}

fn client_available() -> bool {
    successful_output(&["version"]).is_some()
}

fn daemon_reachable() -> bool {
    successful_output(&["info"]).is_some()
}

fn parse_instances(input: &str) -> Option<Vec<IncusInstance>> {
    let values: Vec<Value> = serde_json::from_str(input).ok()?;
    let mut instances = Vec::with_capacity(values.len());

    for value in values {
        let name = value.get("name")?.as_str()?.trim();
        if name.is_empty() {
            return None;
        }
        let status = value
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();
        let instance_type = value
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();
        instances.push(IncusInstance {
            name: name.to_owned(),
            status,
            instance_type,
        });
    }

    Some(instances)
}

fn collect_instances() -> Option<Vec<IncusInstance>> {
    let output = successful_output(&["list", "--format=json"])?;
    parse_instances(&output)
}

#[cfg(target_os = "linux")]
fn kvm_available() -> bool {
    use std::os::unix::fs::FileTypeExt;
    std::fs::metadata("/dev/kvm")
        .is_ok_and(|metadata| metadata.file_type().is_char_device())
}

#[cfg(not(target_os = "linux"))]
fn kvm_available() -> bool {
    false
}

impl ComputeProvider for IncusProvider {
    fn health(&self) -> ProviderHealth {
        let client_available = client_available();
        let daemon_reachable = client_available && daemon_reachable();
        let instances = if daemon_reachable {
            collect_instances()
        } else {
            None
        };
        let inventory_available = instances.is_some();
        let mut blockers = Vec::new();

        if !cfg!(target_os = "linux") {
            blockers.push("linux_host_required");
        }
        if !client_available {
            blockers.push("incus_client_unavailable");
        }
        if client_available && !daemon_reachable {
            blockers.push("incus_local_daemon_unreachable");
        }
        if daemon_reachable && !inventory_available {
            blockers.push("incus_instance_inventory_failed");
        }

        ProviderHealth {
            schema_version: 1,
            provider: ProviderKind::Incus,
            client_available,
            daemon_reachable,
            inventory_available,
            provider_ready: blockers.is_empty(),
            version: successful_output(&["version"]).map(|value| value.trim().to_owned()),
            instance_count: instances.as_ref().map_or(0, Vec::len),
            blockers,
        }
    }
}

impl IncusProvider {
    /// Collects a read-only status report and local instance inventory.
    pub fn preflight(&self) -> IncusPreflight {
        let health = self.health();
        let instances = if health.inventory_available {
            collect_instances().unwrap_or_default()
        } else {
            Vec::new()
        };
        IncusPreflight {
            health,
            instances,
            virtual_machine_support: kvm_available(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_instances;

    #[test]
    fn parses_empty_instance_inventory() {
        let instances = parse_instances("[]").expect("valid JSON inventory");
        assert!(instances.is_empty());
    }

    #[test]
    fn parses_instance_metadata_without_executing_commands() {
        let instances = parse_instances(
            r#"[{"name":"test-container","status":"Running","type":"container"}]"#,
        )
        .expect("valid instance inventory");
        assert_eq!(instances.len(), 1);
        assert_eq!(instances[0].name, "test-container");
        assert_eq!(instances[0].status, "Running");
        assert_eq!(instances[0].instance_type, "container");
    }

    #[test]
    fn rejects_invalid_inventory_shapes() {
        assert!(parse_instances("not-json").is_none());
        assert!(parse_instances(r#"[{"status":"Running"}]"#).is_none());
    }
}
