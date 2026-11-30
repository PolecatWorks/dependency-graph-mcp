# Spec 02: PostgreSQL Database Layer & Property-Graph Schema

**Status:** `draft`
**Derived From:**
* [Backend Foundations](../architecture/backend-foundations.md)
* [Application & Version Dependency Graph PRD](../prds/application-dependency-graph-prd.md)
* [Deployment & Infrastructure Topology Graph PRD](../prds/deployment-topology-graph-prd.md)

## Objective
Implement `src/db.rs` (connection pool, file-based DB secrets resolution, automatic SQLx migrations) and the reversible PostgreSQL graph schema (`migrations/*.up.sql` / `*.down.sql`) supporting applications, versions, ecosystem-qualified software dependencies (starting with `crates.io`), deployment instances, and extensible infrastructure topology nodes/edges.

---

## Database Schema Design (Property-Graph in PostgreSQL)

A unified, strongly-typed property-graph schema in PostgreSQL allows both software dependencies (application -> version -> crate/service) and deployment/infrastructure topologies (app version -> deployment -> pod -> host -> cluster -> zone -> region -> cloud provider, plus WAF/filter/firewall/LB/DNS/network) to live in one connected graph so recursive CTE traversals work seamlessly across layers.

```mermaid
erDiagram
    GRAPH_NODES ||--o{ GRAPH_EDGES : "source_id"
    GRAPH_NODES ||--o{ GRAPH_EDGES : "target_id"

    GRAPH_NODES {
        uuid id PK
        text canonical_key UK "Unique normalized key (e.g. app:dependency-graph-mcp@0.1.0, crate:crates.io:axum@0.8.9, infra:waf:cloudflare-prod)"
        text layer "software | deployment | infrastructure"
        text node_kind "application | app_version | dependency | deployment | pod | host | cluster | zone | region | cloud_provider | network | waf | filter | firewall | load_balancer | dns | custom"
        text name "Human-readable name"
        text version "Optional version string (for app_version / dependency)"
        text ecosystem "Optional ecosystem (e.g. crates.io, npm, pypi, internal-service)"
        text environment "Optional environment (e.g. prod, staging, local)"
        jsonb metadata "Extensible structured attributes (criticality, owner, tier, vendor, cidr)"
        timestamptz created_at
        timestamptz updated_at
    }

    GRAPH_EDGES {
        uuid id PK
        uuid source_id FK
        uuid target_id FK
        text relation "HAS_VERSION | DEPENDS_ON | DEPLOYED_AS | RUNS_ON | SCHEDULED_ON | MEMBER_OF | LOCATED_IN | PART_OF | PROVIDED_BY | EXPOSED_VIA | PROTECTED_BY | ROUTES_THROUGH | ATTACHED_TO | RESOLVED_BY | USES"
        text dependency_scope "Optional: runtime | build | dev | optional"
        text redundancy "Optional: single | active-active | active-passive"
        jsonb metadata "Extensible edge metadata (version_req, weight, port, protocol)"
        timestamptz created_at
        timestamptz updated_at
    }
```

### Key Uniqueness & Indexing Constraints
1. `graph_nodes`:
   - `UNIQUE (canonical_key)` — guarantees idempotent upserts (`ON CONFLICT (canonical_key) DO UPDATE`).
   - Indexes on `(layer, node_kind)`, `(name)`, `(ecosystem, name, version)`, `(environment)`.
2. `graph_edges`:
   - `UNIQUE (source_id, target_id, relation)` — prevents duplicate identical edges on re-ingestion.
   - Indexes on `(source_id, relation)` and `(target_id, relation)` for fast bidirectional recursive CTE traversals.
   - `CHECK (source_id <> target_id)` — prevents trivial self-loops.
3. Canonical Key Conventions (enforced by `src/graph/keys.rs`):
   - Application: `app:<normalized_name>`
   - Application Version: `app_version:<normalized_name>@<version>`
   - Software Dependency: `dep:<ecosystem>:<normalized_name>@<version>` (default ecosystem for Rust crates: `crates.io`)
   - Deployment Instance: `deployment:<normalized_name>` (e.g., `deployment:depgraph-prod-eu`)
   - Infrastructure Component: `infra:<node_kind>:<normalized_name>` (e.g., `infra:waf:cloudflare-prod`, `infra:dns:route53-primary`)

---

## Detailed Requirements & Contracts

### 1. `src/db.rs` (`DatabaseConfig`, `DatabaseUrlConfig`, `DatabaseError`)
- `DatabaseUrlConfig` supports either:
  - Direct string: `url: "postgres://..."`
  - Structured file-based secrets:
    ```yaml
    database:
      url:
        url: "postgres://localhost:5432/dependency_graph"
        username_file: "db/username"
        password_file: "db/password"
    ```
- `DatabaseConfig`:
  - `url: DatabaseUrlConfig`
  - `pool_size: u32` (must be `> 0`)
  - `timeout_seconds: u64` (must be `> 0`)
- `DatabaseError` (`thiserror::Error`):
  - `EmptyUrl`, `InvalidUrl(#[from] url::ParseError)`, `SecretReadError { path: PathBuf, source: std::io::Error }`, `ZeroPoolSize`, `ZeroTimeout`, `ConnectionFailed(#[source] sqlx::Error)`, `MigrationFailed(#[from] sqlx::migrate::MigrateError)`.
- `init_db(config: &DatabaseConfig, secrets_dir: Option<&Path>) -> Result<PgPool, DatabaseError>`:
  - Resolves credentials (including `username_file` / `password_file` relative to `secrets_dir`).
  - Connects `PgPoolOptions::new().max_connections(config.pool_size).acquire_timeout(Duration::from_secs(config.timeout_seconds))`.
  - Executes `sqlx::migrate!("./migrations").run(&pool).await?`.

### 2. Migrations (`dependency-graph-container/migrations/`)
- `20261130000000_initial_graph_schema.up.sql`: Creates `graph_nodes` and `graph_edges` with all constraints, check constraints, and indexes.
- `20261130000000_initial_graph_schema.down.sql`: Drops `graph_edges` and `graph_nodes` cleanly.

---

## Test Strategy (TDD)

### Unit Tests (`src/db.rs`)
- Validates `DatabaseConfig::validate()` rejects empty URL, malformed URL, `pool_size == 0`, `timeout_seconds == 0`.
- Validates file-based secret resolution (`username_file` + `password_file` merged into `postgres://user:pass@host:port/db` using `tempfile::TempDir`).
- Rejects missing secret file with `DatabaseError::SecretReadError`.

### Integration Tests (PostgreSQL via `DATABASE_URL` or `testcontainers`)
- Runs `init_db()` against PostgreSQL, verifies `graph_nodes` and `graph_edges` tables exist.
- Verifies idempotent upsert on `canonical_key` and unique edge constraint on `(source_id, target_id, relation)`.
- Verifies self-loop check constraint (`source_id <> target_id`) rejects self-referential edges.
- Verifies `.down.sql` cleanly reverts the schema and `.up.sql` reapplies cleanly.

### Verification Gate
- `make test` passes cleanly.
