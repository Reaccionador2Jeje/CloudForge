//! Local Incus provider adapter with inventory and explicit lifecycle actions.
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

/// Explicit, reversible lifecycle operations supported by the local adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncusAction {
    Start,
    Stop,
    Restart,
}

impl IncusAction {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "start" => Some(Self::Start),
            "stop" => Some(Self::Stop),
            "restart" => Some(Self::Restart),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct IncusActionReport {
    pub schema_version: u32,
    pub provider: ProviderKind,
    pub action: &'static str,
    pub instance: String,
    pub success: bool,
    pub message: String,
}

/// Restrict names to a conservative Incus-compatible subset. In particular,
/// reject flags, paths, whitespace, and shell metacharacters.
fn validate_instance_name(name: &str) -> Result<(), &'static str> {
    let valid = !name.is_empty()
        && name.len() <= 63
        && name.as_bytes()[0].is_ascii_alphanumeric()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'));
    if valid {
        Ok(())
    } else {
        Err("invalid_instance_name")
    }
}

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
    std::fs::metadata("/dev/kvm").is_ok_and(|metadata| metadata.file_type().is_char_device())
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

    /// Executes one explicitly allowlisted operation against an existing local
    /// instance. No arbitrary Incus arguments or shell commands are accepted.
    pub fn execute_action(&self, action: IncusAction, instance_name: &str) -> IncusActionReport {
        let failure = |message: &str| IncusActionReport {
            schema_version: 1,
            provider: ProviderKind::Incus,
            action: action.as_str(),
            instance: instance_name.to_owned(),
            success: false,
            message: message.to_owned(),
        };

        if let Err(reason) = validate_instance_name(instance_name) {
            return failure(reason);
        }

        let Some(instances) = collect_instances() else {
            return failure("incus_inventory_unavailable");
        };
        if !instances
            .iter()
            .any(|instance| instance.name == instance_name)
        {
            return failure("instance_not_found");
        }

        let output = match action {
            IncusAction::Start => run_incus(&["start", instance_name]),
            IncusAction::Stop => run_incus(&["stop", "--timeout", "30", instance_name]),
            IncusAction::Restart => run_incus(&["restart", "--timeout", "30", instance_name]),
        };

        match output {
            Some(output) if output.status.success() => IncusActionReport {
                schema_version: 1,
                provider: ProviderKind::Incus,
                action: action.as_str(),
                instance: instance_name.to_owned(),
                success: true,
                message: "operation_completed".to_owned(),
            },
            Some(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let message = if stderr.trim().is_empty() {
                    "incus_operation_failed".to_owned()
                } else {
                    format!("incus_operation_failed: {}", stderr.trim())
                };
                failure(&message)
            }
            None => failure("incus_command_unavailable"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_instances, validate_instance_name, IncusAction};

    #[test]
    fn parses_empty_instance_inventory() {
        let instances = parse_instances("[]").expect("valid JSON inventory");
        assert!(instances.is_empty());
    }

    #[test]
    fn parses_instance_metadata_without_executing_commands() {
        let instances =
            parse_instances(r#"[{"name":"test-container","status":"Running","type":"container"}]"#)
                .expect("valid instance inventory");
        assert_eq!(instances.len(), 1);
        assert_eq!(instances[0].name, "test-container");
        assert_eq!(instances[0].status, "Running");
        assert_eq!(instances[0].instance_type, "container");
    }

    #[test]
    fn accepts_only_allowlisted_lifecycle_actions() {
        assert_eq!(IncusAction::parse("start"), Some(IncusAction::Start));
        assert_eq!(IncusAction::parse("stop"), Some(IncusAction::Stop));
        assert_eq!(IncusAction::parse("restart"), Some(IncusAction::Restart));
        assert_eq!(IncusAction::parse("delete"), None);
        assert_eq!(IncusAction::parse("exec"), None);
    }

    #[test]
    fn validates_instance_names_without_shell_or_flag_syntax() {
        assert!(validate_instance_name("web-01").is_ok());
        assert!(validate_instance_name("db_node.2").is_ok());
        assert!(validate_instance_name("--help").is_err());
        assert!(validate_instance_name("../other").is_err());
        assert!(validate_instance_name("web; reboot").is_err());
        assert!(validate_instance_name("").is_err());
    }

    #[test]
    fn rejects_invalid_inventory_shapes() {
        assert!(parse_instances("not-json").is_none());
        assert!(parse_instances(r#"[{"status":"Running"}]"#).is_none());
    }
}
