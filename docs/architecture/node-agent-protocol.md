# Node Agent communication protocol

## Current implementation

CloudForge uses Caddy as the TLS terminator for the dedicated agent hostname.
Caddy requires a client certificate signed by the operator-managed node CA and
overwrites the identity headers sent to the private API container. The API
validates the SHA-256 fingerprint against an active, unexpired certificate
record and its bound active node.

The API container is not published on a host port. Never expose port 8080 or
allow untrusted services onto the private Compose network.

## Hostname separation

Use two distinct DNS names:
- Control-plane hostname: normal HTTPS for the web console and user API.
- Agent hostname: HTTPS with mandatory mTLS at the TLS handshake.

Client-certificate negotiation happens before HTTP routing, so a separate
agent hostname is required.

## Enrollment flow

1. An administrator creates a pending node with `POST /v1/nodes`.
2. An administrator issues a one-time enrollment token with
   `POST /v1/nodes/{id}/enrollment-tokens`. This requires an authenticated
   user with `nodes:create`. The token contains 256 bits of random entropy,
   is returned only once, stored as a SHA-256 hash, and expires after 15 minutes.
3. The node generates and retains its own private key and creates a CSR. The
   CSR commonName must equal the server-assigned node UUID.
4. The node sends the CSR and one-time token to `POST /v1/nodes/enroll`.
   The API verifies the CSR signature and minimum RSA key size, atomically
   consumes the token, signs a 90-day client certificate, stores its public
   metadata, and activates the node.
5. The node connects to the agent hostname using its private key and issued
   certificate.

The API calculates the fingerprint and serial from the certificate it issued.
Private node keys are never transmitted or stored by CloudForge.

### CA signer boundary

The current implementation reads an operator-managed CA certificate and key
from read-only files mounted into the API container. Configure
`CLOUDFORGE_NODE_CA_CERT_PATH` and `CLOUDFORGE_NODE_CA_KEY_PATH` in the
container environment. The CA private key must never be committed to Git or
stored in PostgreSQL. Because the API process can read it in this first
implementation, the deployment host and API container must be isolated and
the key file must have strict host permissions. A dedicated remote signer or
HSM-backed signer is a future hardening step.

## Authenticated agent endpoints

- `POST /v1/agent/heartbeat`: accepts a message UUID and agent version.
- `POST /v1/agent/inventory`: accepts a message UUID and JSON object.
  Inventory is capped at 64 KiB and 64 top-level fields.

Both endpoints:
- derive identity only from Caddy's verified client-certificate fingerprint;
- require a matching active, unexpired certificate bound to an active node;
- reject duplicate message UUIDs per node;
- use the server receipt timestamp for liveness;
- write audit events.

The agent must not be allowed to choose a node ID in these requests. Identity
is derived from the certificate record.

## Remaining protocol work

The server endpoints are implemented, but the node-agent executable does not
yet generate keys/CSRs or send authenticated HTTPS requests. Certificate
rotation, administrator-driven revocation, rate limits, and a dedicated
remote signer remain outstanding. Until the agent client is implemented and
the full deployment is tested with a real CA and DNS, do not treat the
protocol as production-ready.

## Compute operation boundary

The API records owner-scoped start/stop/restart intents only. They remain
`execution_state=not_dispatched`; there is no worker, polling endpoint, node
assignment, or agent delivery path. Remote dispatch remains disabled until
per-node authorization, acknowledgements, replay protection, and audit /
reconciliation are complete.
