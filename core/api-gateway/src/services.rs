use axum::Json;
use serde::Serialize;

/// Public product directory. Entries describe capability maturity, not live uptime.
#[derive(Debug, Serialize)]
pub struct CloudService {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub state: &'static str,
    pub maturity: &'static str,
    pub description: &'static str,
    pub dependencies: &'static [&'static str],
    pub api_prefix: &'static str,
}

fn catalog() -> Vec<CloudService> {
    vec![
        CloudService { id: "compute", name: "Cloud Compute", category: "Compute", state: "preflight-only", maturity: "foundation", description: "Provider-neutral compute direction with a first-party NELRoot host capability probe. Tenant workloads are not enabled.", dependencies: &["trusted-nodes", "scheduler", "isolation"], api_prefix: "/v1/compute" },
        CloudService { id: "virtual-machines", name: "Virtual Machines", category: "Compute", state: "planned", maturity: "roadmap", description: "Full virtual machines through QEMU/KVM with persistent disks and isolated networking.", dependencies: &["compute", "trusted-nodes", "storage", "network"], api_prefix: "/v1/compute" },
        CloudService { id: "containers", name: "Container Workloads", category: "Compute", state: "planned", maturity: "roadmap", description: "OCI container workloads with lifecycle, health checks, resource limits and logs.", dependencies: &["trusted-nodes", "container-runtime", "network"], api_prefix: "/v1/containers" },
        CloudService { id: "app-platform", name: "Application Platform", category: "Developer Platform", state: "planned", maturity: "roadmap", description: "Deploy websites, APIs, background workers and web applications from source or OCI images.", dependencies: &["containers", "builds", "network", "secrets"], api_prefix: "/v1/apps" },
        CloudService { id: "object-storage", name: "Object Storage", category: "Storage", state: "experimental", maturity: "presigned-object-transfer", description: "Tenant-scoped buckets and short-lived S3-compatible presigned PUT, GET and DELETE URLs are implemented. A provider endpoint and credentials must be configured; object listing, lifecycle, provider health checks and production hardening remain pending. Cloudflare R2 is not required.", dependencies: &["identity", "postgresql", "s3-compatible-provider"], api_prefix: "/v1/storage/buckets" },
        CloudService { id: "block-storage", name: "Block Storage", category: "Storage", state: "experimental", maturity: "metadata-foundation", description: "Account-scoped storage quotas, reservations and planned volume metadata exist; physical disk allocation is not connected.", dependencies: &["storage-provider", "trusted-nodes"], api_prefix: "/v1/storage" },
        CloudService { id: "backups", name: "Backup & Recovery", category: "Storage", state: "planned", maturity: "roadmap", description: "Scheduled backups, retention policies, restore workflows and recovery verification.", dependencies: &["block-storage", "object-storage"], api_prefix: "/v1/backups" },
        CloudService { id: "dns", name: "Managed DNS", category: "Network", state: "planned", maturity: "roadmap", description: "Managed zones, DNS records, validation and automated workload records.", dependencies: &["identity", "network"], api_prefix: "/v1/dns" },
        CloudService { id: "networking", name: "Virtual Networks", category: "Network", state: "planned", maturity: "roadmap", description: "Private networks, subnets, IP address management, routing and security groups.", dependencies: &["trusted-nodes", "network-provider"], api_prefix: "/v1/networks" },
        CloudService { id: "load-balancing", name: "Load Balancing", category: "Network", state: "planned", maturity: "roadmap", description: "Health-checked endpoints, traffic distribution and managed ingress.", dependencies: &["networking", "metrics"], api_prefix: "/v1/load-balancers" },
        CloudService { id: "cdn", name: "Content Delivery Network", category: "Edge", state: "planned", maturity: "roadmap", description: "Edge caching, cache invalidation and content delivery through distributed points of presence.", dependencies: &["network", "object-storage"], api_prefix: "/v1/edge/cdn" },
        CloudService { id: "edge-functions", name: "Edge Functions", category: "Edge", state: "planned", maturity: "roadmap", description: "Globally distributed request handlers for lightweight APIs and dynamic edge logic.", dependencies: &["runtime-isolation", "network"], api_prefix: "/v1/edge/functions" },
        CloudService { id: "serverless", name: "Cloud Functions", category: "Functions", state: "planned", maturity: "roadmap", description: "Event-driven functions with bounded execution, versioning, logs and usage limits.", dependencies: &["runtime-isolation", "events", "quotas"], api_prefix: "/v1/functions" },
        CloudService { id: "managed-postgres", name: "Managed PostgreSQL", category: "Database", state: "planned", maturity: "roadmap", description: "Provisioned PostgreSQL databases with backups, network policy and managed credentials.", dependencies: &["compute", "block-storage", "backups", "secrets"], api_prefix: "/v1/databases" },
        CloudService { id: "cache", name: "Managed Cache", category: "Database", state: "planned", maturity: "roadmap", description: "Managed Redis-compatible caching and ephemeral data services.", dependencies: &["compute", "networking"], api_prefix: "/v1/caches" },
        CloudService { id: "identity", name: "Cloud Identity", category: "Security", state: "available", maturity: "development-foundation", description: "Local account registration, login, bearer sessions and role-based authorization foundations. Production hardening remains required.", dependencies: &["postgresql", "audit"], api_prefix: "/v1/auth" },
        CloudService { id: "secrets", name: "Secrets Manager", category: "Security", state: "planned", maturity: "roadmap", description: "Encrypted application secrets, scoped delivery, versioning and rotation.", dependencies: &["identity", "key-management"], api_prefix: "/v1/secrets" },
        CloudService { id: "api-gateway", name: "API Gateway", category: "Developer Platform", state: "available", maturity: "development-foundation", description: "Axum API entry point with health, identity, component, compute, image and storage metadata routes.", dependencies: &["identity"], api_prefix: "/v1" },
        CloudService { id: "deployments", name: "Deployments", category: "Developer Platform", state: "planned", maturity: "roadmap", description: "Build and release pipelines, deployment history, rollbacks and environment promotion.", dependencies: &["app-platform", "object-storage", "secrets"], api_prefix: "/v1/deployments" },
        CloudService { id: "observability", name: "Observability", category: "Operations", state: "planned", maturity: "roadmap", description: "Metrics, logs, traces, dashboards and alert policies for services and workloads.", dependencies: &["events", "trusted-nodes"], api_prefix: "/v1/observability" },
        CloudService { id: "audit", name: "Audit Events", category: "Security", state: "available", maturity: "development-foundation", description: "Append-only authentication and authorization audit events in PostgreSQL.", dependencies: &["postgresql", "identity"], api_prefix: "/v1/audit" },
        CloudService { id: "email", name: "Transactional Email", category: "Developer Platform", state: "planned", maturity: "roadmap", description: "Authenticated email API, delivery events, domain verification and suppression controls.", dependencies: &["identity", "abuse-controls"], api_prefix: "/v1/email" },
        CloudService { id: "ai-inference", name: "AI Inference", category: "AI", state: "planned", maturity: "roadmap", description: "Model inference endpoints, model registry and usage controls through pluggable providers.", dependencies: &["compute", "quotas", "network"], api_prefix: "/v1/ai" },
        CloudService { id: "developer-cli", name: "CloudForge CLI", category: "Developer Tools", state: "planned", maturity: "roadmap", description: "Scriptable command-line access to projects, services, deployments and infrastructure.", dependencies: &["api-gateway", "identity"], api_prefix: "/v1" },
    ]
}

pub async fn list_services() -> Json<Vec<CloudService>> {
    Json(catalog())
}

#[cfg(test)]
mod tests {
    use super::catalog;
    use std::collections::HashSet;

    #[test]
    fn service_ids_are_unique() {
        let items = catalog();
        let ids: HashSet<_> = items.iter().map(|item| item.id).collect();
        assert_eq!(ids.len(), items.len());
    }

    #[test]
    fn every_service_has_a_clear_maturity_and_api_prefix() {
        for item in catalog() {
            assert!(matches!(
                item.state,
                "available" | "experimental" | "preflight-only" | "planned" | "disabled"
            ));
            assert!(!item.api_prefix.is_empty());
            assert!(!item.description.is_empty());
        }
    }

    #[test]
    fn catalog_is_not_linux_only() {
        let items = catalog();
        for category in [
            "Compute",
            "Storage",
            "Network",
            "Edge",
            "Functions",
            "Database",
            "Security",
            "AI",
            "Developer Tools",
        ] {
            assert!(
                items.iter().any(|item| item.category == category),
                "missing category: {category}"
            );
        }
    }

    #[test]
    fn planned_services_are_not_claimed_as_available() {
        let items = catalog();
        assert!(items
            .iter()
            .any(|item| item.id == "object-storage" && item.state == "experimental"));
        assert!(items
            .iter()
            .any(|item| item.id == "dns" && item.state == "planned"));
        assert!(items
            .iter()
            .any(|item| item.id == "cdn" && item.state == "planned"));
    }
}
