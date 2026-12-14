-- Authenticated node protocol: enrollment replay protection and bounded inventory.
CREATE TABLE IF NOT EXISTS node_agent_messages (
    node_id UUID NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    message_id UUID NOT NULL,
    message_type VARCHAR(24) NOT NULL CHECK (message_type IN ('heartbeat', 'inventory')),
    received_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (node_id, message_id)
);

CREATE INDEX IF NOT EXISTS idx_node_agent_messages_received
    ON node_agent_messages (received_at DESC);

COMMENT ON TABLE node_agent_messages IS
    'Replay protection for authenticated agent messages. Message IDs are scoped to a node.';
