CREATE TABLE IF NOT EXISTS object_storage_buckets (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    region TEXT NOT NULL DEFAULT 'auto',
    provider TEXT NOT NULL DEFAULT 'unconfigured',
    status TEXT NOT NULL DEFAULT 'pending_provider'
        CHECK (status IN ('pending_provider', 'provisioning', 'ready', 'failed', 'deleting')),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (user_id, name)
);

CREATE INDEX IF NOT EXISTS object_storage_buckets_user_created_idx
    ON object_storage_buckets (user_id, created_at DESC);

CREATE INDEX IF NOT EXISTS object_storage_buckets_status_idx
    ON object_storage_buckets (status);
