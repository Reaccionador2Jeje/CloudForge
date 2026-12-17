# CloudForge Services Directory

CloudForge is a multi-product cloud platform. Compute and NELRoot are one
product family, not the entire platform. The public service directory is
exposed through `GET /v1/services` and consumed by the web console.

## Product divisions

| Division | Product families |
| --- | --- |
| Compute | NELRoot-backed Linux runtime capability, virtual machines, OCI workloads |
| Storage | Object storage, block volumes, backups and recovery |
| Network | DNS, virtual networks, IPAM, load balancing |
| Edge | CDN and edge functions |
| Functions | Event-driven serverless functions |
| Database | Managed PostgreSQL and cache services |
| Security | Identity, secrets management and audit |
| Developer Platform | API Gateway, application hosting, deployments, transactional email |
| Operations | Metrics, logs, traces and alerting |
| AI | Model registry and inference endpoints |
| Developer Tools | CLI, SDKs and deployment workflows |

## Service record contract

Each directory record contains:

- `id`: stable lowercase service identifier.
- `name`: product-facing name.
- `category`: division used for navigation and filtering.
- `state`: current implementation state.
- `maturity`: implementation maturity label.
- `description`: scope and current limitations.
- `dependencies`: service identifiers or platform foundations required.
- `api_prefix`: intended or current API namespace; this is not a promise that
  every route under that prefix exists.

## State semantics

- `available`: an implemented foundation exists. This does not imply a
  production SLA or every planned feature.
- `experimental`: a limited implementation exists, with explicit gaps.
- `preflight-only`: capability detection exists, but workload execution is
  not enabled.
- `planned`: roadmap entry only; no user-facing provisioning is available.
- `disabled`: intentionally unavailable.

The catalog is not a live health monitor. Service availability and maturity
must never be inferred from the presence of a catalog entry.

## Object storage implementation status

The first object-storage milestone currently provides an authenticated,
account-scoped bucket metadata API:

- `GET /v1/storage/buckets`
- `POST /v1/storage/buckets`
- `DELETE /v1/storage/buckets/{id}` (metadata-only buckets)

Bucket records remain `pending_provider`. This does **not** upload, download,
list or delete object bytes. The service is therefore marked
`experimental` with maturity `bucket-control-plane`, not production-ready.

The data plane must use a provider adapter with S3-compatible semantics.
CloudForge must not require Cloudflare R2 or Cloudflare Containers. Provider
selection is configuration-driven; no provider is considered connected until
credentials, endpoint validation, object operations, tenant isolation, limits,
and integration tests are in place. A Tigris-compatible endpoint can be
evaluated as one option, but is not assumed to be configured or free.

## API and console

```http
GET /v1/services
```

The endpoint is read-only and public. The Cloudflare Worker proxy allowlist
forwards this exact path to the protected API origin. The console's **Servicios
Cloud** screen filters the directory by division, state and text.

## Product architecture principles

1. Shared identity, projects, authorization, quotas, audit and API conventions.
2. Independent service modules and versioned API boundaries.
3. Provider-neutral interfaces so infrastructure vendors can change.
4. Services can be introduced progressively without requiring every division
   to depend on Linux guest execution.
5. Accurate state reporting: a roadmap record is never presented as a running
   service.
6. No claim of free or unlimited capacity without a real operating model.
7. Security, privacy, abuse controls, backups and operational support are
   release gates, not optional add-ons.

## Delivery order

1. Publish the service directory and product taxonomy.
2. Complete shared identity, projects, service authorization and audit.
3. Deliver the object data plane through a provider-neutral S3-compatible adapter; bucket metadata control-plane endpoints are experimental only.
4. Deliver deployable application workloads and managed networking.
5. Add DNS, edge caching and function execution.
6. Add managed database products and operational telemetry.
7. Expand AI and developer tooling through provider adapters.
