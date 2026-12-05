# Spec 02: PostgreSQL Database Layer & Property-Graph Schema

**Status:** `complete`
**Derived From:**
* [Backend Foundations](../architecture/backend-foundations.md)
* [Application & Version Dependency Graph PRD](../prds/application-dependency-graph-prd.md)
* [Deployment & Infrastructure Topology Graph PRD](../prds/deployment-topology-graph-prd.md)
* [Enterprise Data & Event Dependency Graph PRD](../prds/enterprise-data-flow-dependency-graph-prd.md)

## Objective
Implement `src/db.rs` (connection pool, file-based DB secrets resolution, automatic SQLx migrations), the reversible PostgreSQL unified property-graph schema (`migrations/*.up.sql` / `*.down.sql`), canonical key normalization (`src/graph/keys.rs`), and the canonical relation dependency-polarity map (`src/graph/polarity.rs`) supporting applications, versions, ecosystem-qualified software dependencies (starting with `crates.io`), deployment instances, extensible infrastructure topology, and enterprise data, API-enrichment, processing, and event-driven pipelines.

---

## Database Schema Design (Unified Property-Graph in PostgreSQL)

A unified, strongly-typed property-graph schema in PostgreSQL allows software dependencies (`software`), deployments (`deployment`), runtime/network/cloud topologies (`infrastructure`), enterprise data assets/platforms/callable APIs (`data`), batch/stream/enrichment/action steps (`processing`), and schedules/events/orchestrators (`event`) to live in one connected graph so polarity-normalized recursive CTE traversals work seamlessly across all layers.

```mermaid
erDiagram
    GRAPH_NODES ||--o{ GRAPH_EDGES : "source_id"
    GRAPH_NODES ||--o{ GRAPH_EDGES : "target_id"

    GRAPH_NODES {
        uuid id PK
        text canonical_key UK "Unique normalized key (e.g. app:depgraph@0.1.0, infra:waf:cloudflare-prod, data:table:billing:prod:invoices)"
        text layer "software | deployment | infrastructure | data | processing | event"
        text node_kind "Canonical kind per layer (plus custom)"
        text name "Human-readable name"
        text domain "Optional enterprise domain/namespace (e.g. billing, sales, finance, crm, external)"
        text version "Optional version string (for app_version / dependency)"
        text ecosystem "Optional ecosystem (e.g. crates.io, npm, pypi, internal-service)"
        text environment "Optional environment (e.g. prod, staging, uat, local)"
        jsonb metadata "Extensible attributes (criticality, owner, tier, operations, delivery_mode, cadence, schema, cidr)"
        timestamptz created_at
        timestamptz updated_at
    }

    GRAPH_EDGES {
        uuid id PK
        uuid source_id FK
        uuid target_id FK
        text relation "Software/Infra + Data/Enrichment/Event relations (READS, WRITES, CALLS, TRIGGERS, EMITS, STORED_IN, STREAMED_VIA, HOSTED_ON, EXECUTED_BY, ...)"
        text dependency_scope "Optional: runtime | build | dev | optional"
        text criticality "NOT NULL DEFAULT required: required | optional | redundant"
        text redundancy "Optional: single | active-active | active-passive"
        text trigger_condition "Optional: scheduled | on_success | on_arrival | on_record | on_completion | on_failure"
        jsonb metadata "Extensible edge metadata (version_req, weight, port, protocol, redundancy_group)"
        timestamptz created_at
        timestamptz updated_at
    }
```

### Layer & Node Kind Taxonomy
- **`software`**: `application`, `app_version`, `dependency`
- **`deployment`**: `deployment`
- **`infrastructure`**: `pod`, `host`, `cluster`, `zone`, `region`, `cloud_provider`, `network`, `waf`, `filter`, `firewall`, `load_balancer`, `dns`, `custom`
- **`data`**:
  - Logical data assets: `table`, `dataset`, `report`, `file_drop`, `object_prefix`, `record_stream`, `topic`, `queue`
  - Storage & transport platforms: `database`, `warehouse`, `object_store`, `sftp_server`, `file_share`, `message_broker`, `streaming_platform`
  - Callable API / service interfaces: `api_endpoint`, `external_service`
  - Extensible: `custom`
- **`processing`**: `batch_export`, `ingest`, `split`, `enrich`, `transform`, `aggregate`, `join`, `stream_processor`, `action`, `webhook`, `notification`, `custom`
- **`event`**: `schedule`, `timer`, `file_arrival`, `job_completion`, `record_event`, `domain_event`, `failure_event`, `scheduler`, `event_bus`, `custom`

### Canonical Relations & Dependency Polarity (`src/graph/polarity.rs`)
Every canonical relation maps to a deterministic `EdgePolarity` so natural flow sentences and dependency/impact queries never conflict:

| Polarity | Relations | Dependency Meaning |
| :--- | :--- | :--- |
| **`SourceDependsOnTarget`** | `HAS_VERSION`, `DEPENDS_ON`, `RUNS_ON`, `SCHEDULED_ON`, `MEMBER_OF`, `LOCATED_IN`, `PART_OF`, `PROVIDED_BY`, `EXPOSED_VIA`, `PROTECTED_BY`, `ROUTES_THROUGH`, `ATTACHED_TO`, `RESOLVED_BY`, `USES`, `READS`, `CALLS`, `STORED_IN`, `STREAMED_VIA`, `HOSTED_ON`, `EXECUTED_BY` | `source` depends on `target` (failure of `target` impacts `source`). |
| **`TargetDependsOnSource`** | `WRITES`, `EMITS`, `TRIGGERS` | `target` depends on `source` (failure of `source` impacts `target`, except when `trigger_condition = 'on_failure'`). |
| **`DeploymentBridge`** | `DEPLOYED_AS` (`app_version -> deployment`) | Dual runtime bridge: software failures on `app_version` propagate to `deployment` (`required`), while `deployment` availability rolls up to `app_version` (OR across multiple active deployments; single if only one deployment). Not flagged as a data/event feedback loop. |

### Key Uniqueness & Indexing Constraints
1. `graph_nodes`:
   - `UNIQUE (canonical_key)` — guarantees idempotent upserts (`ON CONFLICT (canonical_key) DO UPDATE`).
   - `CHECK (layer IN ('software', 'deployment', 'infrastructure', 'data', 'processing', 'event'))`.
   - Indexes on `(layer, node_kind)`, `(name)`, `(ecosystem, name, version)`, `(environment)`, `(domain)`, and `(domain, environment, layer, node_kind)`.
2. `graph_edges`:
   - `UNIQUE (source_id, target_id, relation)` — prevents duplicate identical edges on re-ingestion.
   - `CHECK (source_id <> target_id)` — prevents trivial self-loops.
   - `CHECK (criticality IN ('required', 'optional', 'redundant'))`.
   - `CHECK (redundancy IS NULL OR redundancy IN ('single', 'active-active', 'active-passive'))`.
   - `CHECK (trigger_condition IS NULL OR trigger_condition IN ('scheduled', 'on_success', 'on_arrival', 'on_record', 'on_completion', 'on_failure'))`.
   - Indexes on `(source_id, relation)` and `(target_id, relation)` for fast bidirectional recursive CTE traversals.
3. Canonical Key Conventions (enforced by `src/graph/keys.rs`):
   - Application: `app:<normalized_name>`
   - Application Version: `app_version:<normalized_name>@<version>`
   - Software Dependency: `dep:<ecosystem>:<normalized_name>@<version>` (default ecosystem for Rust crates: `crates.io`)
   - Deployment Instance: `deployment:<normalized_name>` (e.g., `deployment:depgraph-prod-eu`)
   - Infrastructure Component: `infra:<node_kind>:<normalized_name>` (e.g., `infra:waf:cloudflare-prod`, `infra:dns:route53-primary`)
   - Enterprise Data / Processing / Event Node (fixed-position segments so optional `domain` and `environment` never collide):
     - `<layer>:<node_kind>:<domain_or_default>:<env_or_default>:<normalized_name>`
     - Examples: `data:table:billing:prod:invoices`, `data:sftp_server:default:prod:sftp-partner-eu`, `data:api_endpoint:crm:prod:customer-master-api`, `data:external_service:external:prod:fx-rates-api`, `processing:enrich:billing:prod:invoice-enrichment-step`, `event:schedule:default:prod:nightly-close`.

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
- `20261130000000_initial_graph_schema.up.sql`: Creates `graph_nodes` and `graph_edges` with all columns (`domain`, `criticality`, `trigger_condition`), check constraints, and indexes.
- `20261130000000_initial_graph_schema.down.sql`: Drops `graph_edges` and `graph_nodes` cleanly.

---

## Test Strategy (TDD)

### Unit Tests (`src/db.rs`, `src/graph/keys.rs`, `src/graph/polarity.rs`)
- Validates `DatabaseConfig::validate()` rejects empty URL, malformed URL, `pool_size == 0`, `timeout_seconds == 0`.
- Validates file-based secret resolution (`username_file` + `password_file` merged into `postgres://user:pass@host:port/db` using `tempfile::TempDir`).
- Rejects missing secret file with `DatabaseError::SecretReadError`.
- Validates fixed-position enterprise keys prevent collisions between `(domain="prod", env=None)` and `(domain=None, env="prod")`, and separate `billing/daily_summary` from `sales/daily_summary`.
- Validates `EdgePolarity::for_relation` covers every canonical relation deterministically and rejects unknown relations with `GraphError::InvalidRelation`.

### Integration Tests (PostgreSQL via `DATABASE_URL` or `testcontainers`)
- Runs `init_db()` against PostgreSQL, verifies `graph_nodes` (including `domain` and 6-layer check constraint) and `graph_edges` (including `criticality` and `trigger_condition` check constraints) exist.
- Verifies idempotent upsert on `canonical_key` and unique edge constraint on `(source_id, target_id, relation)`.
- Verifies check constraints reject self-loops (`source_id <> target_id`), invalid `layer`, invalid `criticality`, and invalid `trigger_condition`.
- Verifies `.down.sql` cleanly reverts the schema and `.up.sql` reapplies cleanly.

### Verification Gate
- `make test` passes cleanly.
