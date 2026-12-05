CREATE TABLE IF NOT EXISTS graph_nodes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    canonical_key TEXT NOT NULL UNIQUE,
    layer TEXT NOT NULL CHECK (
        layer IN (
            'software',
            'deployment',
            'infrastructure',
            'data',
            'processing',
            'event'
        )
    ),
    node_kind TEXT NOT NULL,
    name TEXT NOT NULL,
    domain TEXT,
    version TEXT,
    ecosystem TEXT,
    environment TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_graph_nodes_layer_kind
    ON graph_nodes (layer, node_kind);

CREATE INDEX IF NOT EXISTS idx_graph_nodes_name
    ON graph_nodes (name);

CREATE INDEX IF NOT EXISTS idx_graph_nodes_ecosystem_name_version
    ON graph_nodes (ecosystem, name, version);

CREATE INDEX IF NOT EXISTS idx_graph_nodes_environment
    ON graph_nodes (environment);

CREATE INDEX IF NOT EXISTS idx_graph_nodes_domain
    ON graph_nodes (domain);

CREATE INDEX IF NOT EXISTS idx_graph_nodes_domain_env_layer_kind
    ON graph_nodes (domain, environment, layer, node_kind);

CREATE TABLE IF NOT EXISTS graph_edges (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    source_id UUID NOT NULL REFERENCES graph_nodes(id) ON DELETE CASCADE,
    target_id UUID NOT NULL REFERENCES graph_nodes(id) ON DELETE CASCADE,
    relation TEXT NOT NULL,
    dependency_scope TEXT CHECK (
        dependency_scope IS NULL
        OR dependency_scope IN ('runtime', 'build', 'dev', 'optional')
    ),
    criticality TEXT NOT NULL DEFAULT 'required' CHECK (
        criticality IN ('required', 'optional', 'redundant')
    ),
    redundancy TEXT CHECK (
        redundancy IS NULL
        OR redundancy IN ('single', 'active-active', 'active-passive')
    ),
    trigger_condition TEXT CHECK (
        trigger_condition IS NULL
        OR trigger_condition IN (
            'scheduled',
            'on_success',
            'on_arrival',
            'on_record',
            'on_completion',
            'on_failure'
        )
    ),
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_graph_edges_source_target_relation UNIQUE (source_id, target_id, relation),
    CONSTRAINT chk_graph_edges_no_self_loop CHECK (source_id <> target_id)
);

CREATE INDEX IF NOT EXISTS idx_graph_edges_source_relation
    ON graph_edges (source_id, relation);

CREATE INDEX IF NOT EXISTS idx_graph_edges_target_relation
    ON graph_edges (target_id, relation);
