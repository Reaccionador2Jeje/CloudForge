-- Secure node enrollment and certificate lifecycle foundations.
-- This migration stores hashes and public certificate metadata only.
-- It does not create enrollment endpoints, issue certificates, or enable mTLS.

CREATE TABLE IF NOT EXISTS node_enrollment_tokens (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    node_id UUID NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    token_hash CHAR(64) NOT NULL UNIQUE,
    issued_by_user_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK (token_hash ~ '^[0-9a-f]{64}$'),
    CHECK (expires_at > created_at),
    CHECK (consumed_at IS NULL OR consumed_at >= created_at),
    CHECK (revoked_at IS NULL OR revoked_at >= created_at),
    CHECK (consumed_at IS NULL OR revoked_at IS NULL)
);

CREATE INDEX IF NOT EXISTS idx_node_enrollment_tokens_node_created
    ON node_enrollment_tokens (node_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_node_enrollment_tokens_active_expiry
    ON node_enrollment_tokens (expires_at)
    WHERE consumed_at IS NULL AND revoked_at IS NULL;

CREATE TABLE IF NOT EXISTS node_certificates (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    node_id UUID NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    fingerprint_sha256 CHAR(64) NOT NULL UNIQUE,
    serial_number VARCHAR(128) NOT NULL,
    not_before TIMESTAMPTZ NOT NULL,
    not_after TIMESTAMPTZ NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'active'
        CHECK (status IN ('active', 'revoked', 'expired')),
    issued_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    revoked_at TIMESTAMPTZ,
    revoked_by_user_id UUID REFERENCES users(id) ON DELETE SET NULL,
    CHECK (fingerprint_sha256 ~ '^[0-9a-f]{64}$'),
    CHECK (serial_number = BTRIM(serial_number)),
    CHECK (CHAR_LENGTH(serial_number) BETWEEN 1 AND 128),
    CHECK (not_after > not_before),
    CHECK (revoked_at IS NULL OR revoked_at >= issued_at),
    CHECK (
        (status = 'revoked' AND revoked_at IS NOT NULL)
        OR (status <> 'revoked' AND revoked_at IS NULL)
    )
);

CREATE INDEX IF NOT EXISTS idx_node_certificates_node_issued
    ON node_certificates (node_id, issued_at DESC);

CREATE UNIQUE INDEX IF NOT EXISTS idx_node_certificates_one_active_per_node
    ON node_certificates (node_id)
    WHERE status = 'active';

COMMENT ON TABLE node_enrollment_tokens IS
    'Hash-only, expiring, single-use enrollment credential records. No enrollment API or token issuance is enabled by this schema.';

COMMENT ON TABLE node_certificates IS
    'Public certificate metadata and revocation state only. Private keys and certificate PEM data must never be stored here.';
