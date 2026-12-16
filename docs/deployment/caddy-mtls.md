# Caddy and mTLS deployment boundary

## Topology

- `CLOUDFORGE_API_DOMAIN` is the human/control-plane HTTPS hostname. It does
  not request a client certificate.
- `CLOUDFORGE_AGENT_DOMAIN` is a separate hostname. Caddy requires and
  validates a client certificate against `secrets/node-ca.pem` during the
  TLS handshake.
- The API container is not published on a host port.
- PostgreSQL is attached only to `cloudforge-db`; the API is attached to both
  `cloudforge-db` and `cloudforge-proxy`; Caddy is attached to
  `cloudforge-proxy` and `cloudforge-public`. PostgreSQL cannot directly
  reach the API over the proxy network.
- Caddy removes incoming identity headers and overwrites them with values
  derived from the TLS-verified peer certificate.

The agent hostname is intentionally separate because TLS client-certificate
authentication is negotiated during the TLS handshake, before an HTTP path is
known. Do not try to enable mTLS for only one path on a shared HTTPS hostname.

## Required operator setup

1. Copy `.env.example` to `.env`; use unique random secrets and real DNS
   names whose A/AAAA records point to this host.
2. Create `secrets/` and place the operator-managed CA certificate at
   `secrets/node-ca.pem`.
3. Place the matching CA private key at `secrets/node-ca-key.pem`. This first
   implementation mounts it read-only into the API container because the API
   signs CSRs. The API runs as UID 10001: make the file owned by that UID and
   mode 0400 (for example, `chown 10001:10001 secrets/node-ca-key.pem && chmod
   0400 secrets/node-ca-key.pem`). The `secrets/` directory is excluded from
   Git and the Docker build context. A separate signer/HSM integration is
   still future hardening.
4. Ensure inbound TCP 80/443 and UDP 443 are routed to Caddy.
5. Start with `docker compose up -d --build` and inspect Caddy logs for
   successful automatic HTTPS certificate provisioning.

Never commit `.env`, CA private keys, node private keys, or issued client
private keys.

## Enrollment

1. An administrator creates a pending node through `POST /v1/nodes`.
2. An administrator requests a one-time enrollment token through
   `POST /v1/nodes/{id}/enrollment-tokens`.
3. On the node, generate a private key and CSR locally:
   `cloudforge-node-agent --generate-identity <node-uuid> <directory>`.
   This writes `node-private-key.pem` with Unix mode 0600 and
   `node.csr.pem`. The private key never leaves the node.
4. Run `cloudforge-node-agent --enroll <node-uuid> <control-plane-https-url>
   <directory>` and paste the one-time token into standard input. The token
   is not placed in shell arguments. The agent submits the CSR over HTTPS,
   checks that the issued certificate contains the public key matching its
   local private key, and saves `node-client-cert.pem`.
5. Send a heartbeat through the dedicated mTLS hostname:
   `cloudforge-node-agent --agent-heartbeat <agent-https-url>
   <directory>/node-client-cert.pem <directory>/node-private-key.pem
   <agent-version>`.
6. Send a fresh host inventory snapshot:
   `cloudforge-node-agent --agent-inventory <agent-https-url>
   <directory>/node-client-cert.pem <directory>/node-private-key.pem`.

Enrollment uses the normal control-plane HTTPS hostname because a node does
not have a client certificate yet. Heartbeats and inventory use the dedicated
agent hostname, which requires mTLS. The agent uses the platform's native TLS
trust roots to validate Caddy's HTTPS certificate. The private key remains on
the node and is combined with the certificate only in memory for TLS client
authentication.

## Security boundary

Caddy's mTLS listener is transport enforcement. The API also checks that the
verified certificate fingerprint belongs to an active, unexpired database
certificate bound to an active node. Heartbeat and inventory requests reject
replayed message UUIDs and write telemetry and audit records transactionally.

Do not add a direct host mapping for port 8080: doing so would let clients
bypass Caddy and invalidate the proxy-header trust boundary. Do not enable
remote compute dispatch; the agent has no operation polling or execution path.
