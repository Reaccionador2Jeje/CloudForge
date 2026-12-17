# CloudForge

**CloudForge** is an open-source cloud infrastructure platform developed by **Atdev Dev**.

Its long-term goal is to let operators build, deploy, and manage virtual machines, containers, storage, networking, and cloud services on infrastructure they own and operate.

CloudForge is designed as a modular infrastructure platform, not merely a hosting control panel. It separates the control plane, which coordinates resources and desired state, from the data plane, where workloads run on physical nodes.

## Project goals

- Manage physical compute nodes and their available capacity.
- Provision and operate virtual machines using QEMU/KVM.
- Support container workloads.
- Provide persistent storage, volumes, snapshots, and backups.
- Manage virtual networks, IP addressing, and firewall policies.
- Expose documented APIs and cross-platform management clients.
- Build security, auditability, and least-privilege access into the architecture.

## Technology direction

| Area | Technology |
| --- | --- |
| Core services | Rust |
| HTTP API | Axum |
| Async runtime | Tokio |
| Virtualization | QEMU/KVM |
| Containers | containerd |
| Database | PostgreSQL |
| Storage | ZFS initially; evaluate Ceph for distributed deployments |
| Web client | TypeScript |
| Mobile client | Flutter |

These are architectural choices and targets, not a claim that every component is already implemented.

## Repository layout

```text
core/
  api-gateway/       Initial HTTP API service
docs/
  architecture/      System architecture
  decisions/         Architecture Decision Records
.github/
  workflows/         Continuous integration
```

## Current status

**Milestone 1.1 — Protected Cloudflare API proxy foundation**

- [x] Rust workspace and Axum API Gateway
- [x] Optional PostgreSQL integration and instance/node metadata registries
- [x] Read-only local Node Agent inventory and identity preflight
- [x] Self-service account registration, one-time admin bootstrap, Argon2id login, bearer sessions, RBAC, and audit events
- [x] Browser online/offline detection and Worker proxy configuration diagnostics
- [x] Cloudflare Worker entry point with allowlisted API proxy routes
- [x] HTTPS-only upstream validation and Cloudflare Access Service Token enforcement
- [x] Public console no longer fabricates sample infrastructure data
- [x] Add a Docker image and Compose deployment for the API Gateway and PostgreSQL
- [ ] Deploy and protect a real API Gateway origin behind Cloudflare Tunnel and Access; configure Worker origin and Access Service Token
- [ ] Production authentication hardening and security review
- [x] Read-only compute provider catalog with NELRoot preflight integration and QEMU/KVM prerequisite model
- [ ] VM specification, scheduling, trusted node operations, and QEMU/KVM lifecycle
- [ ] containerd, storage, networking, and node mTLS

The Cloudflare Worker and console code are prepared for a protected API connection. A Dockerfile and Compose service now package the Rust API Gateway with PostgreSQL for a Linux host. The host still needs to be provisioned and connected through Cloudflare Tunnel and Access. See [API host deployment](docs/deployment/api-host.md). Until that is configured, the public console reports the API as unavailable instead of displaying simulated data.

## Development

Requirements:

- Rust stable toolchain
- Cargo
- Docker Compose (for local PostgreSQL)

Start the API Gateway and PostgreSQL together on a Linux host:

```bash
docker compose up -d --build
```

For the complete protected-host deployment, including Cloudflare Tunnel and Access, see [API host deployment](docs/deployment/api-host.md).

Copy `.env.example` to `.env` and adjust it if necessary. The supplied database password is for local development only.

Run the API Gateway:

```bash
cargo run -p cloudforge-api-gateway
```

By default, the API listens on `127.0.0.1:8080`. When `DATABASE_URL` is configured, the gateway connects to PostgreSQL and applies embedded SQL migrations at startup. Without it, health and system-information endpoints remain available, while database-backed endpoints return `503 Service Unavailable`.

Configuration:

| Variable | Default | Description |
| --- | --- | --- |
| `CLOUDFORGE_HOST` | `127.0.0.1` | Bind address |
| `CLOUDFORGE_PORT` | `8080` | TCP port |
| `CLOUDFORGE_DATABASE_MAX_CONNECTIONS` | `5` | PostgreSQL connection pool limit |
| `DATABASE_URL` | unset | Optional PostgreSQL connection string |
| `RUST_LOG` | `info` | Logging filter |

Health and information endpoints:

- `GET /health/live`
- `GET /health/ready`
- `GET /v1/system/info`
- `GET /v1/system/components` — read-only capability and implementation-status registry.
- `GET /v1/services` — public product directory for Compute, Storage, Network, Edge, Functions, Database, Security, Developer Platform, Operations, AI and Developer Tools.

Initial instance registry endpoints (PostgreSQL required):

- `GET /v1/instances` — list registered instance records.
- `POST /v1/instances` — create a pending VM specification using JSON: `{"name":"my-server","vcpu":2,"memory_mib":2048,"image_ref":"ubuntu/24.04"}`. The compute fields are validated and persisted; they do not provision a VM.

The instance registry stores a validated desired VM specification (name, vCPU, memory, and optional image reference). It does **not** create or start virtual machines. The image reference is not yet resolved during VM creation. The authenticated image catalog is available separately at `GET /v1/images` and `POST /v1/images`; entries are metadata records in `draft` state, not downloadable or bootable artifacts.

Run quality checks:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Component integration status

The API exposes `GET /v1/system/components` as a read-only, versioned-by-API capability inventory. It distinguishes available services from optional, local-only, preflight-only, and planned components. This endpoint is descriptive: it does not imply that planned components are running or connected.

## Security

CloudForge is infrastructure software. Remote host operations must use authenticated service identities, explicit authorization, narrow operation interfaces, audit records, and secure communication. Do not expose node agents directly to untrusted networks.

## License

Licensed under the Apache License 2.0. See [LICENSE](LICENSE).

## Project

Developed by **Atdev Dev**.


## Milestone 0.3 — Node Agent Foundation

The standalone Rust crate `node/node-agent` collects a read-only host inventory and prints a versioned JSON snapshot:

```bash
cargo run -p cloudforge-node-agent
```

It reports operating system, kernel, architecture, logical CPU count, memory, and mounted filesystem capacity. It runs without elevated privileges, opens no network listener, executes no remote commands, and sends no data to the API Gateway. Inventory values are observations, not scheduler reservations.

The authenticated registration and heartbeat protocol is intentionally deferred until node identity, credential rotation/revocation, TLS validation, and authorization are implemented. See [Node Agent architecture](docs/architecture/node-agent.md).


## Milestone 0.4 — Node Identity Preflight

The Node Agent now includes an identity configuration preflight:

```bash
cargo run -p cloudforge-node-agent -- --check-identity
```

Configure the following environment variables before running it:

| Variable | Purpose |
| --- | --- |
| `CLOUDFORGE_NODE_ID` | Stable node UUID |
| `CLOUDFORGE_CONTROL_PLANE_URL` | Control Plane HTTPS URL |
| `CLOUDFORGE_NODE_CLIENT_CERT` | Client certificate PEM path |
| `CLOUDFORGE_NODE_CLIENT_KEY` | Private key PEM path |
| `CLOUDFORGE_NODE_CA_CERT` | Trusted CA certificate PEM path |

The preflight rejects non-HTTPS endpoints, checks required files and PEM markers, and on Unix requires owner-only private-key permissions. Its output reports that file preflight passed while explicitly stating that authentication has not been established and no TLS session exists.

**This is not remote authentication or enrollment yet.** It does not establish TLS, validate certificate chains, contact the API Gateway, or register a node. Actual mTLS transport, server-side certificate binding, authorization, revocation, and heartbeat persistence remain future work. See [Node identity and secure enrollment](docs/architecture/node-identity.md).


## Milestone 0.5 — Web Console

CloudForge now includes a responsive development console served directly by the API Gateway:

- Open `http://127.0.0.1:8080/` or `/console` after starting the gateway.
- Overview: API liveness/readiness, version, database state, and instance count.
- Instances: create and list pending metadata records.
- Nodes: Node Agent setup information and enrollment status.
- Diagnostics: test the current API endpoints from the browser.

The console is a static HTML/CSS/JavaScript application embedded into the gateway binary for local development. It can also be published on Cloudflare Workers, where a same-origin Worker proxy forwards an allowlist of API routes to a separate HTTPS API origin protected by Cloudflare Access. The public console no longer displays simulated sample rows.

**Security:** local user authentication, bearer sessions, and RBAC are implemented as an initial development foundation. Production rate limiting, account recovery, security review, and operational hardening remain pending. Keep the Rust API bound to `127.0.0.1` behind Cloudflare Tunnel and Access; do not expose port 8080 directly to the Internet. See [Web Console documentation](docs/web-console.md) and [Cloudflare Workers deployment](docs/deployment/cloudflare-workers.md).

## Milestone 0.6 — Node Registry Foundation

The PostgreSQL schema now includes a node registry foundation through
`0002_create_nodes.sql`. It stores stable node IDs, names, lifecycle states
(`pending`, `active`, `quarantined`, `revoked`), optional agent version,
verified-certificate fingerprint, inventory snapshot, and heartbeat timestamp.

This is database groundwork only. No node enrollment or heartbeat endpoint is
enabled, and no node is trusted or marked active from an unauthenticated report.
The Node Agent remains local and read-only. See
[Node Registry data model](docs/architecture/node-registry.md).


## Milestone 0.7 — Node Agent Protocol Design

The proposed communication contract is now documented in
[Node Agent communication protocol](docs/architecture/node-agent-protocol.md).
It specifies the future mTLS trust model, node identity binding, versioned
message envelope, replay/idempotency expectations, validation limits, and
rollout gates.

This milestone is documentation and truthful preflight reporting only. It does
not add a network client, TLS session, enrollment endpoint, heartbeat endpoint,
or remote node operations.


## Milestone 0.8 — Console Design System and Component Catalog

The console now uses a dedicated responsive stylesheet at
`web/console/styles.css`, with expanded navigation, mobile layouts, cards,
tables, status pills, component cards, search, and state filtering.

The new **Components** screen reads `GET /v1/system/components` from the API
Gateway. The public console no longer substitutes a simulated component
catalog when the API is unavailable. The API catalog now tracks the control plane, node registry, identity,
mTLS, compute, containers, scheduling, images, storage, networking,
observability, audit, and client integrations.

The catalog is a truthful implementation-status inventory. Components marked
`planned` are not running services and do not provision infrastructure.


## Milestone 0.9 — Shared Security Schema and Full Component Map

The capability catalog now tracks 41 platform subsystems across the control
plane, data plane, security, observability, clients, and extensibility. The
public demo catalog mirrors the API catalog and labels future providers as
planned rather than active.

Migration 0003_identity_rbac_audit.sql adds foundational PostgreSQL tables
for users, roles, permissions, role assignments, hashed session-token storage,
and append-only audit events. It seeds role definitions only; it does not
create users, assign privileges, enable login, or activate authorization
middleware.

See the full component map and implementation order in
docs/architecture/component-map.md.
QEMU/KVM, containerd, and storage providers remain intentionally deferred until
identity, authorization, node trust, provider-neutral APIs, and scheduling
foundations have been built and tested.


## Milestone 1.0 — Local Identity, Sessions, RBAC, and Audit

The API Gateway now provides:

- One-time first-administrator bootstrap, guarded by the
  `CLOUDFORGE_BOOTSTRAP_TOKEN` environment variable (minimum 32 characters).
- Argon2id password hashing and password verification.
- Login and logout endpoints with random 256-bit bearer tokens.
- Only SHA-256 token hashes are stored in PostgreSQL; sessions expire after
  12 hours and can be revoked.
- RBAC middleware protects instance listing/creation and node listing.
- Authentication successes, failures, bootstrap attempts, and permission
  denials are written to the append-only audit table.

### Local first-time setup

Generate a unique bootstrap token and keep it private:

```bash
openssl rand -hex 32
```

Set the generated value as `CLOUDFORGE_BOOTSTRAP_TOKEN` in the local
environment or an untracked `.env` file, start PostgreSQL, and start the API
Gateway. Then make the one-time request:

```bash
curl -X POST http://127.0.0.1:8080/v1/auth/bootstrap \
  -H "Content-Type: application/json" \
  -d '{"bootstrap_token":"YOUR_BOOTSTRAP_TOKEN","email":"admin@example.com","password":"YOUR_LONG_PASSWORD","display_name":"CloudForge Admin"}'
```

The response contains a bearer token. Send it as
`Authorization: Bearer YOUR_ACCESS_TOKEN` when calling protected endpoints.
Use `POST /v1/auth/login`, `GET /v1/auth/me`, and `POST /v1/auth/logout`
for session management. Bootstrap can succeed only once, while the users table
is empty.

**Deployment boundary:** this is an initial local-development security
milestone, not a public-production authentication system. Login rate limiting,
TLS termination, CSRF protections for browser-based credentials, account
recovery, key rotation, and a full security review are still required before
exposing the API to untrusted networks. Keep `CLOUDFORGE_HOST=127.0.0.1`.
Never commit the bootstrap token, passwords, bearer tokens, or a populated
`.env` file.


## Milestone 1.1 — Protected Cloudflare API Proxy

The public Cloudflare Worker now serves the static console and routes only
approved `/health/*` and `/v1/*` endpoints through a server-side proxy.
The proxy validates an HTTPS upstream origin, requires a Cloudflare Access
Service Token, restricts each endpoint to its intended HTTP methods, and
returns an explicit unavailable response when the backend or credentials are
not configured.

The browser no longer contains a public demo switch or simulated instance
rows. It queries the real API contract and shows an unavailable state until
the protected backend is connected.

The Worker still does not host the Rust API or database. Deployment requires
a Linux API host, private PostgreSQL, Cloudflare Tunnel, an Access application
with a Service Auth policy, and Worker configuration values/secrets. See
[Cloudflare Workers deployment](docs/deployment/cloudflare-workers.md).


## Milestone 1.2 — Compute Provider Foundation

The API now exposes `GET /v1/compute/providers`, a read-only catalog describing the QEMU/KVM target, intended capabilities, and required infrastructure. A compute architecture document defines the provider-neutral control plane, initial VM resource model, and delivery gates.

This is the first compute control-plane foundation, not a hypervisor integration. The QEMU/KVM provider remains `planned`; no host commands are executed and no virtual machines can be created yet. See [Compute architecture](docs/architecture/compute.md).


## Milestone 1.4 — Operating-System Image Catalog

The API now provides an RBAC-protected PostgreSQL catalog for operating-system image metadata:

- `GET /v1/images` lists registered image records.
- `POST /v1/images` registers a draft image record (platform administrators only).
- Metadata includes a stable slug, display name, OS family/version, architecture, artifact type, disk format, optional HTTPS source, and optional SHA-256 checksum.
- Supported architectures are `x86_64` and `aarch64`; disk images use `qcow2` or `raw`, while installation media use `iso` with artifact type `installer_iso`.
- Migration `0006_image_installer_media.sql` adds draft entries for Windows Server 2025 and Windows Server 2022 installer ISOs.
- New records are always created as `draft`. A verified state requires a checksum at the database level.

The catalog does not download, inspect, sign, verify, distribute, or boot images. The source URL and checksum are metadata supplied by an administrator and must not be treated as independently verified. VM provisioning still does not resolve `image_ref` against a catalog.


### Windows Server image catalog

Windows Server 2025 and Windows Server 2022 are represented as draft installer-media entries. Installer ISO media are distinguished from prepared virtual disk images through the `artifact_type` field. The catalog does not host Microsoft installation media, download ISO files, provide activation, or grant Windows Server licenses. Operators must obtain installation media through authorized channels and comply with licensing terms.

Windows guest provisioning still requires a future installation workflow, virtual hardware/firmware compatibility testing, VirtIO driver handling, license/activation policy, and image verification before production use.


### Windows Server guest installation profiles

`GET /v1/compute/guest-profiles` exposes planned profiles for Windows Server 2025 and 2022. They describe proposed UEFI/Q35, VirtIO storage/network, and installation stages. The profiles report `readiness: planned` and `execution_enabled: false`; CloudForge does not install Windows or launch QEMU/KVM guests.


### Installation plan API

Authenticated installation-plan endpoints are available:

- `GET /v1/compute/installations`
- `GET /v1/compute/installations/{id}`
- `POST /v1/compute/installations`

Plans remain `planned`, expose blocker identifiers, and enforce `execution_enabled: false`. This is a persistent plan registry only; no hypervisor, worker, disk creation, media download, or guest installation is active.


### QEMU/KVM host preflight

The Node Agent includes a local read-only QEMU/libvirt preflight. It checks Linux, `/dev/kvm`, QEMU, `virsh`, the system libvirt connection, and defined domain states. This is not VM provisioning. Node enrollment/mTLS, tenant isolation, scheduler, storage, and networking must be completed before remote VM management is enabled. See [Compute architecture](docs/architecture/compute.md).


### Storage capacity and pool preflight

The Node Agent can inspect requested disk capacity and the default storage pool without changing the host. These commands do not reserve space, create directories, or create disk images. See [Compute architecture](docs/architecture/compute.md).


### Storage quota and volume metadata API

The authenticated API provides personal storage quota accounting and idempotent reservations, plus planned volume metadata. These are control-plane accounting records, not physical storage provisioning. No QCOW2/RAW file is created and no node capacity is reserved. See [Storage quota and volume API](docs/storage-quotas.md).


### Combined VM provisioning plan

The Node Agent can compose a validated QCOW2 disk plan and matching Q35/KVM domain XML into one non-executable JSON plan. The result includes `execution_enabled: false`; it does not create disks or VMs, run QEMU, or modify the host. See [Compute architecture](docs/architecture/compute.md).


## OpenWeb Linux terminal integration

OpenWeb Linux is planned to use CloudForge as its control plane and a
dedicated Ubuntu 24.04 guest as its execution environment. The architecture,
proposed terminal-session API, security requirements, and delivery gates are
documented in [OpenWeb Linux terminal integration](docs/architecture/terminal-sessions.md).

This integration is **not active yet**: the current instance registry is
metadata-only, QEMU/KVM provisioning is planned, and no authenticated terminal
session broker or WebSocket PTY gateway exists. OpenWeb Linux must not claim
that a real Ubuntu host is available until those components are implemented
and tested.


## Real Hosting Platform

CloudForge's product direction is real, multi-workload hosting on trusted compute infrastructure—not a mock cloud. The platform is designed for virtual machines, OCI containers, web applications, APIs, databases, background workers, game servers, and isolated development environments. Provider support will be enabled progressively and only when the underlying infrastructure is operational.

See the [Hosting Platform Charter](docs/hosting-platform.md) for workload scope, security principles, current implementation truth, and delivery roadmap.

**Current reality:** the API and console are control-plane foundations. VM/container provisioning, trusted remote nodes, physical storage allocation, and tenant-isolated networking are not yet operational. A metadata record is not a running server.


## Milestone 1.3 — NELRoot Runtime Provider Preflight

CloudForge now recognizes the first-party NELRoot runtime as a compute provider
with the explicit `preflight_only` state. The Node Agent can invoke the fixed,
machine-readable `nelroot engine status --json` probe, validate schema version
1, and report whether NELRoot exposes a host execution capability.

Run the local probe:

```bash
cargo run -p cloudforge-node-agent -- --nelroot-preflight
```

Set `CLOUDFORGE_NELROOT_BIN` only when the NELRoot executable is not named
`nelroot` or is not available on PATH. The probe never starts a guest or
executes a tenant command. Even when NELRoot reports host execution as
available, `workload_execution_enabled` remains false.

This integration does not yet provide public Linux shells. Authenticated node
enrollment, workload scheduling, tenant isolation, process supervision,
network policy, persistent workspace lifecycle, and terminal WebSocket
brokering remain required. See
[ NELRoot provider integration ](docs/architecture/nelroot-provider.md) and
[ local development instructions ](docs/development/nelroot-local.md).


## Milestone 1.5 — Multi-product Cloud Services Directory

CloudForge is explicitly a multi-product cloud platform, not a Linux-only
hosting console. The API now exposes a public read-only service directory at
`GET /v1/services`, and the console includes a **Servicios Cloud** screen with
search, division and maturity filters.

The initial directory includes 24 product services across Compute, Storage,
Network, Edge, Functions, Database, Security, Developer Platform, Operations,
AI and Developer Tools. Each entry includes a stable ID, category, current
state, maturity, description, dependencies and intended API prefix.

The directory distinguishes implemented foundations from experimental
metadata and roadmap-only products. A listed service is not automatically
deployable, and an API prefix is not a promise that every route already exists.
The Cloudflare Worker proxy allowlists only the read-only `GET /v1/services`
route. See [Services Directory](docs/platform/services-directory.md).
