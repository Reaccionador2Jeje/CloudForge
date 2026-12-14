# Node Agent communication protocol

## Current status

CloudForge now has a Caddy deployment boundary for a dedicated agent hostname.
Caddy requires a client certificate signed by the operator-managed node CA.
The API container is private to the Compose network and is not published on a
host port. Caddy strips client-supplied identity headers and overwrites them
with TLS peer-certificate metadata.

**This is not yet a complete authenticated node protocol.** The API does not
yet consume those headers, validate certificate metadata against
`node_certificates`, issue certificates, consume enrollment tokens, or accept
heartbeats/inventory. Do not enroll nodes or send agent traffic yet.

## Hostname separation

Use two distinct DNS names:
- Control-plane hostname: normal HTTPS for the web console and user API.
- Agent hostname: HTTPS with mandatory mTLS at the TLS handshake.

This separation is required because client-certificate negotiation occurs
before HTTP routing. A path-only rule on a shared TLS hostname cannot reliably
make the TLS handshake require a client certificate only for selected paths.

## Caddy trust boundary

The agent site uses Caddy `client_auth` with
`mode require_and_verify` and the configured public node CA certificate.
Caddy overwrites the following headers after TLS verification:
- `X-CloudForge-Verified-Client-Fingerprint`
- `X-CloudForge-Verified-Client-Subject`
- `X-CloudForge-Verified-Client-Serial`

The API may trust these headers only because the API container is not
published and only Caddy can reach it on the private Compose network. Never
publish port 8080 directly or place an untrusted proxy on that network.
The API must additionally validate the fingerprint, certificate status,
validity, node binding, and authorization in PostgreSQL.

## Enrollment and certificates

Migrations 0014 and 0015 provide storage foundations:
- Enrollment tokens store only SHA-256 hashes, target node, issuer and expiry.
- Certificates store public metadata, fingerprint and revocation state only.

The following application behaviors are still required before the agent
hostname is considered usable:

1. Operator-authorized issuance of short-lived, single-use enrollment tokens;
   only a SHA-256 hash is persisted.
2. Atomic token consumption in a database transaction, with expiry,
   revocation, node state, and CSR proof-of-possession checked before commit.
3. Local agent key generation and CSR creation; the private key never leaves
   the node. An offline/operator-controlled CA signer issues the certificate.
4. Certificate fingerprint and serial derived by the server from the issued
   certificate, then bound to one node. Rotation and revocation must be
   supported.
5. Authenticated heartbeat and bounded inventory endpoints that bind the
   request to the certificate's node, reject replayed message IDs, and use
   server receipt time for liveness.

No private key or CA signing key may be stored in the database or repository.
No remote command dispatch is enabled by this protocol milestone.

## Existing administrative node registry

- `POST /v1/nodes` creates a pending record with a server-generated UUID.
- `GET /v1/nodes` lists safe node metadata.
- Creation requires an authenticated session and `nodes:create`.
- Names are unique lowercase DNS-label-like identifiers.

Registry creation does not enroll or authenticate a node.

## Existing compute operation intents

The API records owner-scoped start/stop/restart intents only. They remain
`execution_state=not_dispatched`; there is no worker, polling endpoint, node
assignment, or agent delivery path. This must remain disabled until node
enrollment, authorization, acknowledgements, replay protection and audit /
reconciliation are complete.
