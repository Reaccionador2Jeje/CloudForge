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

The object-storage service provides an authenticated, account-scoped bucket
control plane and a provider-neutral S3-compatible transfer adapter:

- `GET /v1/storage/buckets`
- `POST /v1/storage/buckets`
- `DELETE /v1/storage/buckets/{id}` (metadata-only buckets not yet provisioned)
- `POST /v1/storage/buckets/{id}/objects/presign`

The presign endpoint accepts `key`, `method` (`PUT`, `GET` or `DELETE`),
and for `PUT` requires `content_length` from 1 byte through 100 MiB. Optional
`content_type` is also signed. It returns a 15-minute URL and the exact
headers the client must send. File bytes move directly between the client and
the S3-compatible provider; CloudForge does not proxy object contents.

Logical bucket objects are namespaced under
`accounts/{user_id}/buckets/{bucket_id}/`, preventing one account from
guessing another account's object namespace. The API verifies bucket ownership
before issuing a URL. Presigned URLs are bearer capabilities: keep them
private and treat them as temporary credentials.

Configure the API gateway with these environment variables:

- `CLOUDFORGE_S3_ENDPOINT`: HTTPS S3-compatible endpoint. Plain HTTP is
  accepted only for localhost development.
- `CLOUDFORGE_S3_BUCKET`: an already-created physical provider bucket.
- `CLOUDFORGE_S3_REGION`: signing region (defaults to `auto`).
- `CLOUDFORGE_S3_ACCESS_KEY_ID` and `CLOUDFORGE_S3_SECRET_ACCESS_KEY`:
  provider credentials, stored only in backend secrets.

The physical bucket must already exist and its CORS policy must permit the
CloudForge console origin and the required PUT/GET/DELETE methods and headers.
This adapter does not create provider buckets or validate credentials against
the provider at startup. A generated URL can still fail if the provider
configuration, physical bucket or CORS policy is wrong.

Cloudflare R2 and Cloudflare Containers are not required. Tigris or another
S3-compatible service may be configured if its endpoint, credentials, region
and CORS settings are available; no provider is assumed to be free or already
connected.

The service remains `experimental`: object listing, multipart uploads,
lifecycle/retention, quota accounting against actual bytes, provider health
checks, automatic bucket provisioning/deletion and production security review
are still pending. A logical bucket marked ready means provider settings were
present when a transfer URL was issued; it is not a provider health guarantee.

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
