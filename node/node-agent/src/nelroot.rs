//! Read-only integration probe for the NELRoot runtime.
//!
//! CloudForge never treats a successful CLI probe as proof of tenant isolation.
//! This module invokes only the fixed, machine-readable capability command.

use serde::Serialize;
use serde_json::Value;
use std::process::Command;

const MAX_STATUS_BYTES: usize = 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct NelRootPreflight {
    pub schema_version: u8,
    pub provider: &'static str,
    pub installed: bool,
    pub version: Option<String>,
    pub host_os: Option<String>,
    pub host_architecture: Option<String>,
    pub execution_available: bool,
    pub backend: Option<String>,
    pub same_architecture_only: Option<bool>,
    pub workload_execution_enabled: bool,
    pub status: &'static str,
    pub detail: Option<String>,
}

impl NelRootPreflight {
    fn unavailable(detail: impl Into<String>) -> Self {
        Self {
            schema_version: 1,
            provider: "nelroot",
            installed: false,
            version: None,
            host_os: None,
            host_architecture: None,
            execution_available: false,
            backend: None,
            same_architecture_only: None,
            workload_execution_enabled: false,
            status: "unavailable",
            detail: Some(detail.into()),
        }
    }
}

fn string_at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut current = value;
    for key in path {
        current = current.get(*key)?;
    }
    current.as_str()
}

/// Runs `nelroot engine status --json`; no image, shell or guest command is run.
pub fn collect_preflight() -> NelRootPreflight {
    let executable =
        std::env::var_os("CLOUDFORGE_NELROOT_BIN").unwrap_or_else(|| "nelroot".into());

    let output = match Command::new(executable)
        .args(["engine", "status", "--json"])
        .env("NO_COLOR", "1")
        .output()
    {
        Ok(output) => output,
        Err(error) => {
            return NelRootPreflight::unavailable(format!("could not start NELRoot: {error}"));
        }
    };

    if !output.status.success() {
        return NelRootPreflight::unavailable(format!(
            "NELRoot capability probe exited with status {}",
            output
                .status
                .code()
                .map_or_else(|| "unknown".to_owned(), |code| code.to_string())
        ));
    }
    if output.stdout.len() > MAX_STATUS_BYTES {
        return NelRootPreflight::unavailable(
            "NELRoot status response exceeded the 1 MiB limit",
        );
    }

    let value: Value = match serde_json::from_slice(&output.stdout) {
        Ok(value) => value,
        Err(_) => return NelRootPreflight::unavailable("NELRoot returned invalid JSON"),
    };
    if value.get("schema_version").and_then(Value::as_u64) != Some(1) {
        return NelRootPreflight::unavailable(
            "unsupported NELRoot status schema; expected version 1",
        );
    }
    let execution = match value.get("guest_execution") {
        Some(execution) => execution,
        None => {
            return NelRootPreflight::unavailable("NELRoot status omitted guest_execution");
        }
    };
    let available = match execution.get("available").and_then(Value::as_bool) {
        Some(available) => available,
        None => {
            return NelRootPreflight::unavailable(
                "NELRoot status omitted guest_execution.available",
            );
        }
    };

    NelRootPreflight {
        schema_version: 1,
        provider: "nelroot",
        installed: true,
        version: string_at(&value, &["version"])
            .map(str::to_owned)
            .or_else(|| string_at(&value, &["product", "version"]).map(str::to_owned)),
        host_os: value
            .get("host_os")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| string_at(&value, &["host", "os"]).map(str::to_owned)),
        host_architecture: value
            .get("host_architecture")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| string_at(&value, &["host", "architecture"]).map(str::to_owned)),
        execution_available: available,
        backend: execution
            .get("backend")
            .and_then(Value::as_str)
            .map(str::to_owned),
        same_architecture_only: execution
            .get("same_architecture_only")
            .and_then(Value::as_bool),
        // The preflight is informational. CloudForge's tenant workload broker
        // remains disabled until node trust, isolation and lifecycle controls ship.
        workload_execution_enabled: false,
        status: if available {
            "host_capability_available"
        } else {
            "installed_but_unavailable"
        },
        detail: Some(
            "Capability probe only; CloudForge has not enabled tenant workload execution."
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_report_never_enables_workloads() {
        let report = NelRootPreflight::unavailable("not installed");
        assert!(!report.execution_available);
        assert!(!report.workload_execution_enabled);
        assert_eq!(report.provider, "nelroot");
    }

    #[test]
    fn parses_supported_execution_contract() {
        let value: Value = serde_json::json!({
            "schema_version": 1,
            "version": "0.1.0",
            "host_os": "linux",
            "host_architecture": "x86_64",
            "guest_execution": {
                "available": true,
                "backend": "linux_chroot_host_kernel",
                "same_architecture_only": true
            }
        });
        let execution = value.get("guest_execution").unwrap();
        assert_eq!(value["schema_version"].as_u64(), Some(1));
        assert_eq!(execution["available"].as_bool(), Some(true));
        assert_eq!(
            execution["backend"].as_str(),
            Some("linux_chroot_host_kernel")
        );
        assert_eq!(execution["same_architecture_only"].as_bool(), Some(true));
    }
}
