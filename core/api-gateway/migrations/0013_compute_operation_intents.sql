-- Durable user requests for compute lifecycle actions.
-- This table is intentionally NOT a dispatch queue: no agent may poll or execute it.
CREATE TABLE IF NOT EXISTS compute_operations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    instance_id UUID NOT NULL REFERENCES instances(id) ON DELETE CASCADE,
    requested_by_user_id UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    action VARCHAR(16) NOT NULL
        CHECK (action IN ('start', 'stop', 'restart')),
    status VARCHAR(16) NOT NULL DEFAULT 'requested'
        CHECK (status IN ('requested', 'cancelled')),
    execution_state VARCHAR(24) NOT NULL DEFAULT 'not_dispatched'
        CHECK (execution_state = 'not_dispatched'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_compute_operations_instance_created
    ON compute_operations (instance_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_compute_operations_requester_created
    ON compute_operations (requested_by_user_id, created_at DESC);

CREATE UNIQUE INDEX IF NOT EXISTS idx_compute_operations_one_pending_per_instance
    ON compute_operations (instance_id)
    WHERE status = 'requested';

COMMENT ON TABLE compute_operations IS
    'User lifecycle intents only. Dispatch is disabled until authenticated node enrollment, mTLS, and agent authorization are implemented.';
