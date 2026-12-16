-- Administrative node registry creation.
-- Enrollment credentials are intentionally issued by a later HTTPS-only flow.

INSERT INTO permissions (resource, action, description)
VALUES ('nodes', 'create', 'Register pending infrastructure nodes.')
ON CONFLICT (resource, action) DO NOTHING;

INSERT INTO role_permissions (role_id, permission_id)
SELECT r.id, p.id
FROM roles r
JOIN permissions p ON p.resource = 'nodes' AND p.action = 'create'
WHERE r.name = 'platform_admin'
ON CONFLICT DO NOTHING;

-- Node names are stable operator-facing identifiers and must be unique.
CREATE UNIQUE INDEX IF NOT EXISTS idx_nodes_name_unique ON nodes (name);
