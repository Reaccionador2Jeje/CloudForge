# Caddy and mTLS deployment boundary

## Topology

- `CLOUDFORGE_API_DOMAIN` is the human/control-plane HTTPS hostname. It does
  not request a client certificate.
- `CLOUDFORGE_AGENT_DOMAIN` is a separate hostname. Caddy requires and
  validates a client certificate against `secrets/node-ca.pem` during the
  TLS handshake.
- The API container is not published on a host port. It is reachable only on
  the private Compose network shared with Caddy and PostgreSQL.
- Caddy removes incoming identity headers and overwrites them with values
  derived from the TLS-verified peer certificate.

The agent hostname is intentionally separate because TLS client-certificate
authentication is negotiated during the TLS handshake, before an HTTP path is
known. Do not try to enable mTLS for only one path on a shared HTTPS hostname.

## Required operator setup

1. Copy `.env.example` to `.env`; use unique random secrets and real DNS
   names whose A/AAAA records point to this host.
2. Create `secrets/` and place only the public PEM certificate of the
   operator-managed node CA at `secrets/node-ca.pem`.
3. Keep the CA private key outside this repository and outside the Caddy
   container. Use an offline signer or a dedicated secret manager for
   certificate issuance.
4. Ensure inbound TCP 80/443 and UDP 443 are routed to Caddy.
5. Start with `docker compose up -d --build` and inspect Caddy logs for
   successful automatic HTTPS certificate provisioning.

Never commit `.env`, CA private keys, node private keys, or issued client
private keys.

## Security boundary

Caddy's mTLS listener is transport enforcement, not the complete CloudForge
node protocol. The API must still validate the verified certificate against
the database, reject unknown/expired/revoked certificates, bind it to one node,
and enforce replay protection and request limits.

The API currently does not consume Caddy's verified identity headers, and
enrollment, certificate signing, heartbeat, and inventory endpoints remain
disabled until those checks are implemented. Do not expose the agent hostname
to nodes or treat this Caddyfile as proof that enrollment is operational.

Do not add a direct host mapping for port 8080: doing so would let clients
bypass Caddy and invalidate the proxy-header trust boundary.
