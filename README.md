# Dependency Graph MCP

[![Rust](https://img.shields.io/badge/rust-1.85%2B-blue.svg)](https://www.rust-lang.org)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

**Dependency Graph MCP** is a Rust microservice backed by PostgreSQL that exposes a **Model Context Protocol (MCP) HTTP JSON-RPC 2.0** interface for capturing, querying, and analyzing software and infrastructure dependency graphs across a suite of applications.

It allows operators and AI chat interfaces to:
1. **Model Application & Library Dependencies**: Register applications, application versions, and their versioned dependencies (libraries, shared services, databases, queues) to build a queryable dependency graph and uncover shared dependencies across a portfolio.
2. **Model Deployment & Infrastructure Topologies**: Capture how application versions are deployed across pods, hosts, clusters, availability zones, regions, cloud providers, networks, WAFs, traffic filters, firewalls, load balancers, DNS providers, and other infrastructure components.
3. **Analyze Commonalities & Common-Mode Failure Risk**: Traverse the combined software and infrastructure graph to identify shared dependencies, single points of failure (SPOFs), blast-radius impact, and correlated common-mode failure risks.
4. **Interact via Chat & AI Agents (MCP over HTTP)**: Connect any MCP-compatible chat interface or IDE agent to populate, curate, and interrogate the dependency graph conversationally.

---

## Table of Contents

- [Architecture Overview](#architecture-overview)
- [Backend Code Structure](#backend-code-structure)
- [API & MCP Interface](#api--mcp-interface)
  - [Primary Service & MCP HTTP API (`:8080`)](#primary-service--mcp-http-api-8080)
  - [MCP Tools Catalog & Example Prompts](#mcp-tools-catalog--example-prompts)
  - [Health Monitoring Sidecar (HaMS) API (`:8079`)](#health-monitoring-sidecar-hams-api-8079)
- [Quickstart & Local Setup](#quickstart--local-setup)
- [Configuration](#configuration)
- [Testing](#testing)
- [CI/CD & Container Patterns](#cicd--container-patterns)
- [Documentation & Guidelines](#documentation--guidelines)
- [Contributing](#contributing)

---

## Architecture Overview

Following the microservice chassis patterns established in [`PolecatWorks/Graphrag`](https://github.com/PolecatWorks/Graphrag), the service runs as a concurrent Rust process exposing two independent HTTP listeners:

1. **Primary Axum Service (`:8080`)**: Mounts `rmcp`'s stateless `StreamableHttpService` (`NeverSessionManager`, `json_response: true`) and `ServerHandler` (`#[tool_router]` + `#[prompt_router]` + native `Resource`s + `schemars` input/output schemas) alongside `/hello` under a configurable `api_prefix` (default `/api/dependency-graph/v1`) for zero-rewrite Istio `VirtualService` routing.
2. **Health Monitoring Sidecar (`:8079`)**: Powered by the [`hams`](https://github.com/PolecatWorks/hams) crate, serving Kubernetes liveness/readiness/startup probes, Prometheus metrics, version metadata, and graceful shutdown coordination via `CancellationToken`.

```mermaid
flowchart LR
    Chat["AI Chat UI / IDE Agent\n(MCP Streamable HTTP Client)"]
    Robot["Robot Framework\nIntegration Suite"]

    subgraph "Dependency Graph MCP Process (Rust)"
        subgraph "Primary Axum API (:8080)"
            Hello["GET /hello"]
            MCP["POST /api/dependency-graph/v1/mcp\n(POST /mcp, POST /api/v1/mcp)"]
            Transport["rmcp::StreamableHttpService\n(Stateless NeverSessionManager, json_response: true)"]
            Handler["DependencyGraphMcpServer\n(rmcp ServerHandler + #[tool_router] + #[prompt_router] + resources)"]
        end

        subgraph "Domain Engines"
            GraphEngine["Dependency Graph Store\n(Apps, Topology, Data/Events)"]
            RiskEngine["Lineage, Common-Mode Failure &\nBlast-Radius Analyzer"]
        end

        subgraph "HaMS Sidecar (:8079)"
            Alive["GET /hams/alive"]
            Ready["GET /hams/ready"]
            Metrics["GET /hams/metrics"]
            Shutdown["GET /hams/shutdown"]
        end
    end

    Postgres[("PostgreSQL\n(Unified 6-Layer Property Graph)")]

    Chat -->|"MCP Streamable HTTP"| MCP
    Robot --> Hello
    Robot --> MCP
    Robot --> Alive
    Robot --> Ready
    Robot --> Metrics

    MCP --> Transport
    Transport --> Handler
    Handler --> GraphEngine
    Handler --> RiskEngine
    GraphEngine --> Postgres
    RiskEngine --> Postgres
```

---

## Backend Code Structure

The repository follows the container, Helm, Garden, and Rust module layout from `PolecatWorks/Graphrag`:

```text
dependency-graph-mcp/
├── AGENTS.md                          # Agent workflow, PRD/Spec/TDD rules, and coding standards
├── README.md                          # Project overview and developer guide
├── Makefile                           # Standardized dev, test, migration, Docker, Helm & Garden targets
├── garden.yml                         # Ephemeral local & PR Kubernetes environments (Garden)
├── .github/workflows/                 # Path-filtered CI, multi-arch Docker publish, Helm OCI & K8s integration tests
├── charts/dependency-graph-mcp/       # Kubernetes Helm chart + zero-rewrite Istio VirtualService
├── dependency-graph-container/        # Rust backend crate & multi-stage cargo-chef Dockerfile
│   ├── Cargo.toml
│   ├── Dockerfile
│   ├── config.yaml                    # Default local configuration
│   ├── migrations/                    # Reversible SQLx PostgreSQL migrations (*.up.sql / *.down.sql)
│   └── src/
│       ├── main.rs                    # Fail-fast boot sequence & graceful shutdown
│       ├── cli.rs                     # clap derive CLI (-c/--config, -s/--secrets-dir)
│       ├── config.rs                  # Centralized AppConfig (figment + DEPGRAPH_BE__ overrides)
│       ├── db.rs                      # DatabaseConfig, DatabaseError, SQLx PgPool & auto-migrations
│       ├── hams_tools.rs              # HaMS health/metrics sidecar harness (:8079)
│       ├── logging.rs                 # LoggingConfig & tracing-subscriber EnvFilter setup
│       ├── state.rs                   # Shared AppState (PgPool, AppConfig, DependencyGraphMcpServer, CancellationToken)
│       ├── routes.rs                  # Axum router mounting rmcp StreamableHttpService with api_prefix & TraceLayer
│       ├── graph/                     # Software, topology, and enterprise data/event graph repository
│       ├── analysis/                  # Lineage, commonality, blast-radius, and SPOF risk engine
│       └── mcp/
│           ├── mod.rs                 # McpConfig (incl. allowed_hosts), McpError, McpToolError
│           ├── server.rs              # rmcp ServerHandler, #[tool_router]/#[tool_handler], typed Json<T> outputs
│           ├── prompts.rs             # rmcp #[prompt_router]/#[prompt] workflow handlers
│           └── resources.rs           # Native rmcp::model::{Resource, ReadResourceResult, ResourceContents}
├── integration-tests/                 # Robot Framework integration tests & local/in-cluster runners
└── spec/
    ├── prds/                          # Product Requirements Documents (Why & What)
    ├── architecture/                  # Backend chassis & CI/CD architecture contracts
    ├── specs/                         # Ephemeral TDD engineering specifications (How)
    └── research/                      # Exploratory evaluations & trade-off analyses
```

---

## API & MCP Interface

### Primary Service & MCP HTTP API (`:8080`)

By default, the primary Axum service listens on `http://127.0.0.1:8080` and mounts routes under `api_prefix` (`/api/dependency-graph/v1`) as well as root aliases for local development.

| Method | Path | Success Status | Description |
| :--- | :--- | :--- | :--- |
| `GET` | `/hello` (and `${api_prefix}/hello`) | `200 OK` | Connectivity and routing sanity check. |
| `POST` | `${api_prefix}/mcp` (and `/mcp`, `/api/v1/mcp`) | `200 OK` / `202 Accepted` | Native `rmcp` stateless Streamable HTTP endpoint supporting protocol negotiation (`2024-11-05`–`2026-07-28`), `initialize`, `notifications/initialized`, `ping`, `tools/*`, `prompts/*`, and `resources/*`. |
| `GET` | `${api_prefix}/snapshot` (and `/snapshot`) | `200 OK` | Exports a deterministic canonical graph snapshot in `application/json` or `application/yaml` (`?format=yaml\|json`, optional `environment`, `layer`, `domain` filters). |
| `POST` | `${api_prefix}/snapshot/import` (and `/snapshot/import`) | `200 OK` | Transactionally imports a domain-style scenario YAML/JSON or canonical snapshot (`?replace=true\|false`, defaults to additive upsert). |
| `POST` | `${api_prefix}/snapshot/diff` (and `/snapshot/diff`) | `200 OK` | Non-mutating structural diff comparing a submitted scenario/snapshot against the live graph (missing/extra nodes & edges, reversed edges, attribute mismatches). |

#### Example: MCP Handshake & Tool Discovery

```bash
# 1. Initialize Handshake (Streamable HTTP requires Accept: application/json, text/event-stream)
curl -X POST http://localhost:8080/api/dependency-graph/v1/mcp \
  -H "Content-Type: application/json" \
  -H "Accept: application/json, text/event-stream" \
  -d '{
    "jsonrpc": "2.0",
    "id": 1,
    "method": "initialize",
    "params": {
      "protocolVersion": "2025-03-26",
      "capabilities": {},
      "clientInfo": { "name": "curl-demo", "version": "0.1.0" }
    }
  }'

# 2. List Available Tools (auto-generated inputSchema, outputSchema, and annotations)
curl -X POST http://localhost:8080/api/dependency-graph/v1/mcp \
  -H "Content-Type: application/json" \
  -H "Accept: application/json, text/event-stream" \
  -d '{
    "jsonrpc": "2.0",
    "id": 2,
    "method": "tools/list",
    "params": {}
  }'
```

#### Connecting Local Agents (Antigravity & MCP Clients)

This repository includes preconfigured project-level MCP client configs pointing to the local server (`http://127.0.0.1:8080/api/dependency-graph/v1/mcp`):

- **Antigravity**: [`.agents/plugins/dg/mcp_config.json`](./.agents/plugins/dg/mcp_config.json) (uses `url` for Streamable HTTP, packaged as a workspace plugin with [`plugin.json`](./.agents/plugins/dg/plugin.json)). Start the server with `make dev` or `make watch`, then launch Antigravity in the repo root.
- **Other MCP Clients (Claude Code, Cursor, etc.)**: [`.mcp.json`](./.mcp.json) (uses `type: "http"` and `url`).

### MCP Tools Catalog & Example Prompts

The MCP server exposes 25 structured tools (defined across [Spec 03](./spec/specs/03-axum-hams-and-mcp-foundation-spec.md), [Spec 04](./spec/specs/04-app-dependency-graph-mcp-tools-spec.md), [Spec 05](./spec/specs/05-deployment-topology-and-risk-analysis-spec.md), [Spec 07](./spec/specs/07-enterprise-data-and-event-pipeline-spec.md), and [Spec 10](./spec/specs/10-node-edge-curation-and-environment-isolation-spec.md)). Below is each tool along with typical natural-language phrases you can type in Gemini CLI or any connected chat client to trigger it.

#### 1. Connectivity Smoke Test

| Tool | Purpose | Typical Chat Prompts / Phrases |
| :--- | :--- | :--- |
| `hello` | Verifies end-to-end MCP connectivity and returns `"Hello, <name>!"`. | • *"Say hello to Ben using the dependency graph MCP server."*<br>• *"Test that the dependency-graph MCP connection is working."* |

#### 2. Application & Crate Dependencies (`crates.io` first, ecosystem-extensible)

| Tool | Purpose | Typical Chat Prompts / Phrases |
| :--- | :--- | :--- |
| `app_register_dependencies` | Registers an application, version, and its versioned dependencies (default ecosystem `crates.io`; supports `replace_existing` or additive upsert). | • *"Register `dependency-graph-mcp` v0.1.0 with its crates from `Cargo.toml`: `clap` 4, `figment` 0.10, `serde` 1, `thiserror` 2, and `tracing` 0.1."*<br>• *"Add `graphrag` version 0.1.0 with dependencies `axum` 0.8.9, `sqlx` 0.8.6, and `tokio` 1.54.1."* |
| `dependency_register_transitive` | Records dependencies of a crate/component itself to build multi-hop transitive dependency chains. | • *"Record that crate `axum` 0.8.9 depends on `tower` 0.5.3 and `tokio` 1.54.1."*<br>• *"Add transitive dependencies for `sqlx` 0.8.6."* |
| `app_browse` | Lists registered applications and their versions with optional search/pagination. | • *"What applications and versions are currently in the dependency graph?"*<br>• *"List all apps matching `graph`."* |
| `app_get_dependencies` | Traverses direct and transitive dependencies for a specific `(app_name, app_version)` with hop depth and paths. | • *"Show all direct and transitive crate dependencies of `dependency-graph-mcp` v0.1.0."*<br>• *"What does `graphrag` 0.1.0 depend on up to 3 hops deep?"* |
| `dependencies_find_common` | Finds dependencies shared across two or more applications, highlighting exact matches and version fragmentation. | • *"Which Rust crates are shared between `dependency-graph-mcp` and `graphrag`?"*<br>• *"Find all common dependencies across our application suite and flag version mismatches."* |
| `app_delete` | Removes a specific application version (or an entire application) and its outgoing dependency links. | • *"Remove `dependency-graph-mcp` v0.0.1-alpha from the graph."*<br>• *"Delete the test app `sample-svc` and its dependency links."* |

#### 3. Deployment & Infrastructure Topology

| Tool | Purpose | Typical Chat Prompts / Phrases |
| :--- | :--- | :--- |
| `deployment_register` | Registers a deployment instance for an `(app_name, app_version)` and optionally links it to environment-dedicated (`infra:<kind>:<env>:<name>`) or global shared (`shared: true` → `infra:<kind>:<name>`) infrastructure nodes in one call. | • *"Register deployment `depgraph-prod-eu` for `dependency-graph-mcp` v0.1.0 running on cluster `prod-k8s-eu`, exposed via `prod-alb`, protected by shared WAF `cloudflare-global`, and resolved by `route53-primary`."*<br>• *"Record that `graphrag` v0.1.0 is deployed in `prod` and `dev` with separate `egress-fw` firewalls."* |
| `infra_upsert_node` | Idempotently creates or updates an infrastructure node (`pod`, `host`, `cluster`, `zone`, `region`, `cloud_provider`, `network`, `waf`, `filter`, `firewall`, `load_balancer`, `dns`, or `custom`). Scoped by `environment` when provided, or global/shared when omitted. | • *"Add a prod firewall `egress-fw`, a dev firewall `egress-fw`, and a global shared WAF `cloudflare-global`."*<br>• *"Upsert cluster `prod-k8s-eu` and availability zones `eu-west-1a` and `eu-west-1b` in prod."* |
| `topology_link` | Connects two topology nodes with a typed relation (`RUNS_ON`, `SCHEDULED_ON`, `MEMBER_OF`, `LOCATED_IN`, `PART_OF`, `PROVIDED_BY`, `EXPOSED_VIA`, `PROTECTED_BY`, `ROUTES_THROUGH`, `ATTACHED_TO`, `RESOLVED_BY`, `USES`) and optional `criticality`, `redundancy`, or `redundancy_group`. | • *"Link `prod-k8s-eu` as `LOCATED_IN` `eu-west-1a`, `eu-west-1a` as `PART_OF` `eu-west-1`, and `eu-west-1` as `PROVIDED_BY` `aws`."*<br>• *"Connect `depgraph-prod-eu` to `egress-fw-1` via `ROUTES_THROUGH` with criticality `redundant` and redundancy_group `egress-pair`."* |
| `topology_browse` | Lists deployment and infrastructure nodes filtered by `layer`, `node_kind`, `environment`, or search query. | • *"List all firewalls, WAFs, and load balancers in production."*<br>• *"Show every cluster and availability zone modeled in the graph."* |
| `infra_delete_node` | Deletes an infrastructure node (blocks if active dependents exist unless `force: true`). | • *"Delete unused load balancer `staging-alb-old`."*<br>• *"Force-remove decommissioned host `node-04` from the topology."* |

#### 4. Enterprise Data, API-Enrichment & Event Pipelines

| Tool | Purpose | Typical Chat Prompts / Phrases |
| :--- | :--- | :--- |
| `dataflow_upsert_node` | Idempotently creates or updates a logical data asset (`table`, `report`, `file_drop`, `record_stream`, `topic`), hosting platform (`sftp_server`, `object_store`, `message_broker`, `database`), callable API (`api_endpoint`, `external_service`), processing/enrichment/action step (`batch_export`, `ingest`, `split`, `enrich`, `transform`, `aggregate`, `join`, `action`), or event/schedule (`schedule`, `file_arrival`, `job_completion`, `scheduler`, `event_bus`). | • *"Add the `billing` table `invoices` and SFTP server `sftp-partner-eu` in prod."*<br>• *"Register an enrichment step `invoice-enrichment-step` and callable API `crm/customer-master-api`."* |
| `dataflow_link` | Connects nodes with natural flow/enrichment/trigger/hosting relations (`READS`, `WRITES`, `CALLS`, `TRIGGERS`, `EMITS`, `STORED_IN`, `STREAMED_VIA`, `HOSTED_ON`, `EXECUTED_BY`, `ROUTES_THROUGH`) plus `criticality` (`required`/`optional`/`redundant`), `redundancy_group`, and `trigger_condition` (`scheduled`, `on_success`, `on_arrival`, `on_failure`). | • *"Link `invoice-enrichment-step` to `CALLS` `crm/customer-master-api` as `required` and `external/fx-rates-api` as `optional`."*<br>• *"Connect `nightly-close` to `TRIGGERS` `billing-export-job` on `scheduled`."* |
| `dataflow_register_pipeline` | Transactionally upserts a full multi-step enterprise data, API-enrichment, and event pipeline (with local aliases and cross-layer bridges to `deployment:*`, `infra:*`, `app_version:*`) in one idempotent call. | • *"Register our nightly Billing & Sales exports to SFTP/S3, ingest+split to Kafka, Customer/FX API enrichment, revenue reconciliation join, and GL posting action in one pipeline."* |
| `dataflow_browse` | Lists data assets, platforms, callable APIs, processing steps, schedules, and events filtered by `layer`, `node_kind`, `domain`, `environment`, `delivery_mode`, or query `q`. | • *"List all `processing` and `data` nodes in the `billing` domain in production."*<br>• *"Show all external APIs and SFTP servers modeled in the enterprise graph."* |
| `dataflow_delete_node` | Deletes a data, processing, or event node (blocks with `HasDependents` if polarity-normalized dependents exist unless `force: true`). | • *"Remove deprecated report `billing/legacy_summary`."* |

#### 5. Granular Node & Edge Curation (All Layers)

| Tool | Purpose | Typical Chat Prompts / Phrases |
| :--- | :--- | :--- |
| `node_get` | Inspects a single node's metadata and immediate incoming/outgoing edges with full stored relationship attributes (`criticality`, `redundancy`, `redundancy_group`, `trigger_condition`, `dependency_polarity`, `metadata`), with optional `direction` and `relation` filters. | • *"Inspect all outgoing and incoming edges of `deployment:billing-prod`."*<br>• *"Show me the exact criticality and redundancy_group settings on `invoice-enrichment-step`."* |
| `edge_get` | Inspects a single directed edge `(source_key, relation, target_key)` with all stored attributes and timestamps. | • *"Inspect the `ROUTES_THROUGH` edge from `deployment:billing-prod` to `infra:firewall:prod:egress-fw`."* |
| `edge_delete` | Deletes a single directed edge `(source_key, relation, target_key)` without deleting either endpoint node. Fails with `EdgeNotFound` if the edge does not exist. | • *"Remove the accidental `ROUTES_THROUGH` edge from `deployment:billing-prod` to `infra:firewall:dev:egress-fw` without deleting either node."* |

#### 6. Lineage, Commonality, Blast-Radius, SPOF & Environment-Coupling Analysis

| Tool | Purpose | Typical Chat Prompts / Phrases |
| :--- | :--- | :--- |
| `analyze_lineage` | Traces polarity-normalized dependency/provenance sources and/or dependent impact across all 6 layers, flagging any detected data/event feedback loops. | • *"Trace the full provenance of `finance/daily_revenue_summary` back to source tables, APIs, schedulers, and crates."*<br>• *"Check if our event-triggered actions contain any feedback loops."* |
| `analyze_common_mode_failures` | Finds shared software, infrastructure, data-platform, API, and scheduler dependencies across applications or arbitrary target keys with provenance paths. | • *"What common-mode failure dependencies do `billing/daily_invoices.csv` and `sales/daily_orders.parquet` share?"*<br>• *"Find all shared crates, WAFs, firewalls, and schedulers across our production apps."* |
| `analyze_blast_radius` | Simulates failure of one or more nodes across any layer and classifies each impacted entity as `total_outage` vs. `degraded` using environment-independent AND/OR/optional semantics while isolating `on_failure` handlers and reporting `impacted_environments`. | • *"What breaks if `external/fx-rates-api`, `crm/customer-master-api`, or `openssl` 3.0.12 fails — what suffers total outage vs. degraded mode?"*<br>• *"What is the blast radius if `sftp-partner-eu` or `infra:firewall:prod:egress-fw` goes down?"* |
| `analyze_spof_risks` | Ranks top single points of failure (SPOFs) and concentration risks across software, infrastructure, and enterprise data/event layers, including coverage indicators. | • *"Rank our top single points of failure across production apps and data pipelines, and flag unbridged platforms."* |
| `analyze_environment_coupling` | Audits environment isolation across two or more environments (`dev`, `staging`, `prod`, etc.), detecting shared runtime/data/API/scheduler dependencies (and optionally software crates) plus direct or transitive environment boundary crossings. | • *"Are `dev` and `prod` truly isolated? Find any shared firewalls, WAFs, SFTP servers, brokers, or accidental cross-environment links."* |

### MCP Prompts & Reference Resources

Alongside the 25 model-controlled tools (all read, browse, inspection, and analysis operations stay as tools so LLMs can pass structured filters and chain queries autonomously), the MCP server advertises and serves guided **Prompts** (`prompts/list`, `prompts/get`) and read-only **Resources** (`resources/list`, `resources/read`) defined in [Spec 08](./spec/specs/08-mcp-prompts-and-resources-spec.md) and [Spec 10](./spec/specs/10-node-edge-curation-and-environment-isolation-spec.md):

#### Guided Prompts (`prompts/list`, `prompts/get`)

| Prompt | Arguments | Purpose |
| :--- | :--- | :--- |
| `model_enterprise_pipeline` | `domain` (opt), `environment` (opt) | Guides modeling of multi-step batch/stream/API-enrichment/event pipelines and atomic registration via `dataflow_register_pipeline`. |
| `investigate_outage_blast_radius` | `failed_component` (req), `environment` (opt) | Guides resolving a failed component, running `analyze_blast_radius` & `analyze_lineage`, separating `total_outage` vs. `degraded`, and highlighting `activated_failure_handlers`. |
| `audit_spof_and_common_mode_risks` | `environment` (opt), `domain` (opt), `targets` (opt) | Guides ranking cross-layer SPOFs, inspecting shared provenance, and surfacing unmodeled coverage gaps. |
| `register_application_and_topology` | `app_name` (req), `app_version` (opt), `environment` (opt) | Guides registering versioned dependencies and linking deployments to environment-scoped or shared infrastructure nodes. |
| `audit_environment_isolation` | `environments` (opt), `include_software` (opt), `domain` (opt) | Guides auditing cross-environment shared dependencies and accidental `prod` ↔ `dev`/`staging` boundary crossings, inspecting edges with `node_get`/`edge_get`, and remediating accidental links with `edge_delete`. |

#### Reference & Summary Resources (`resources/list`, `resources/read`)

| URI | MIME Type | Purpose |
| :--- | :--- | :--- |
| `depgraph://docs/modeling-guide` | `text/markdown` | Concise modeling guide (6 layers, canonical keys, natural relation polarity, AND/OR/`on_failure` rules, API enrichment). |
| `depgraph://docs/taxonomy` | `application/json` | Authoritative taxonomy generated directly from the server's canonical layer, node-kind, relation, and polarity constants. |
| `depgraph://docs/examples/enterprise-pipeline` | `application/json` | Schema-validated worked JSON payload for `dataflow_register_pipeline`. |
| `depgraph://graph/summary` | `application/json` | Live PostgreSQL inventory snapshot (node/edge totals, counts by layer/domain/environment, registered apps). |

### Health Monitoring Sidecar (HaMS) API (`:8079`)

The embedded HaMS sidecar listens on `127.0.0.1:8079` by default (`hams.address` in `config.yaml`) and exposes probes and metrics independently of the primary API:

| Method | Path | Description |
| :--- | :--- | :--- |
| `GET` | `/hams/alive` | Liveness probe (`200 OK` / `503 Service Unavailable`). |
| `GET` | `/hams/ready` | Readiness probe (`200 OK` once PostgreSQL and migrations are ready). |
| `GET` | `/hams/startup` | Startup probe endpoint. |
| `GET` | `/hams/version` | Service and HaMS version metadata (`JSON`). |
| `GET` | `/hams/metrics` | Prometheus metrics (`text/plain; version=0.0.4`). |
| `GET` | `/hams/shutdown` | Triggers graceful shutdown via `CancellationToken`. |

---

## Quickstart & Local Setup

All developer workflows are standardized through the root `Makefile` (run `make help` to view all targets). Prerequisites: Rust/Cargo, PostgreSQL (`localhost:5432`), and optionally Docker, Helm, Garden, and Python 3 (for Robot Framework tests).

### 1. Database Setup & Migrations

```bash
# Start local PostgreSQL container via Docker Compose
make db-up

# Create database (if needed) and run SQLx migrations
make migrate
```

### 2. Run the Development Server

```bash
# Standard dev run (cleans ports 8080/8079 and runs with default config.yaml)
make dev

# Hot-reload watch mode with DEBUG logging (via cargo-watch)
make watch
```

### 3. Reference Production Scenario & LLM-via-MCP Evaluation

The repository ships with a realistic multi-environment production scenario (**Acme FinOps**: multi-AZ `prod` + `dev` across all 6 layers) in [`examples/acme-finops/`](./examples/acme-finops/README.md):

```bash
# Deterministic Path: Seed Acme FinOps YAML via REST Snapshot I/O & verify (structural diff + 8 behavioral assertions)
make scenario-seed
make scenario-check
make scenario-export

# LLM-via-MCP Path: Generate/refresh multi-turn Markdown prompt pack, feed to Gemini/Claude over MCP, then grade!
make scenario-prompts
make scenario-check-behavioral
```

### 4. Container & Kubernetes Workflows

```bash
# Build local Docker image (multi-stage cargo-chef)
make build-docker

# Run container locally exposing :8080 and :8079
make docker-run

# Lint Kubernetes Helm chart
make helm-lint

# Deploy ephemeral stack & run in-cluster integration tests via Garden
make garden-up
make garden-test
make garden-down
```

---

## Configuration

Configuration is managed centrally via `AppConfig` (`src/config.rs`) using `figment` with fail-fast startup validation and zero direct runtime `std::env::var` reads:

- **CLI Flags (`clap` Derive)**: `-c` / `--config <PATH>` and `-s` / `--secrets-dir <DIR>`.
- **YAML Configuration**: `dependency-graph-container/config.yaml` provides the local baseline.
- **File-Based Secrets**: Supports `username_file` and `password_file` resolved relative to `--secrets-dir` for Kubernetes secret mounts.
- **Environment Variable Overrides**: Any configuration key can be overridden using the `DEPGRAPH_BE__` prefix with `__` nesting (e.g., `DEPGRAPH_BE__DATABASE__URL`, `DEPGRAPH_BE__SERVER_PORT`, `DEPGRAPH_BE__LOGGING__LEVEL`).

---

## Testing

### 1. Rust Unit & Repository Tests

```bash
make test
```

Runs `cargo test -- --test-threads=1` covering CLI parsing, modular config validation, PostgreSQL graph queries/migrations, common-mode failure analysis algorithms, and MCP JSON-RPC 2.0 protocol/tool handlers.

### 2. End-to-End Robot Framework Integration Tests

With the service running locally (`make dev` or `make watch`):

```bash
make test-robot
```

Executes Robot Framework suites (`integration-tests/tests/*.robot`) against the live HTTP API (`:8080`) and HaMS sidecar (`:8079`), verifying probes, MCP lifecycle handshakes, application/deployment graph population, common-mode failure analysis queries, and teardown isolation.

---

## CI/CD & Container Patterns

GitHub Actions workflows follow the multi-arch container and ephemeral Kubernetes integration testing architecture documented in [spec/architecture/ci-cd-container-integration.md](./spec/architecture/ci-cd-container-integration.md):

- **Fast PR Checks (`ci.yml`, `helm-ci-pr.yaml`, `skip-merge-queue.yml`)**: Path-filtered `cargo check`, `cargo test` against a PostgreSQL service container, and `helm lint`.
- **Multi-Arch Container Publish (`docker-publish.yml`)**: Content-SHA-addressed `linux/amd64` + `linux/arm64` `cargo-chef` builds pushed to GHCR (`ghcr.io/polecatworks/dependency-graph-mcp:sha-<CONTENT_SHA>`), zero-rebuild retagging to `:main`/`:latest` on merge, and automated dev rollout.
- **Ephemeral K8s Integration Tests (`integration-test.yaml`)**: Provisions isolated `dependency-graph-mcp-pr-<PR>` namespaces via Garden + Helm, runs Robot Framework suites with direct pod IP HaMS checks, publishes HTML reports to `gh-pages`, comments the report link on the PR, and tears down the namespace.
- **Helm OCI & Retention (`helm-ci-main.yaml`, `cleanup-dev-packages.yml`)**: Publishes charts to GHCR OCI and prunes stale dev packages after 2 weeks.

---

## Documentation & Guidelines

- **Product Requirements (PRDs):** [spec/prds/README.md](./spec/prds/README.md)
  - [Application & Version Dependency Graph](./spec/prds/application-dependency-graph-prd.md)
  - [Deployment & Infrastructure Topology Graph](./spec/prds/deployment-topology-graph-prd.md)
  - [Commonality & Common-Mode Failure Risk Analysis](./spec/prds/common-mode-failure-analysis-prd.md)
  - [MCP HTTP Interface](./spec/prds/mcp-http-interface-prd.md)
- **Architecture & Platform Standards:** [spec/architecture/README.md](./spec/architecture/README.md)
  - [Backend Foundations](./spec/architecture/backend-foundations.md)
  - [CI/CD, Multi-Arch Docker & Ephemeral K8s Integration Testing](./spec/architecture/ci-cd-container-integration.md)
- **Technical Specifications (TDD Specs):** [spec/specs/README.md](./spec/specs/README.md)
- **Research Notes:** [spec/research/README.md](./spec/research/README.md)
- **Agent & Contributor Rules:** [AGENTS.md](./AGENTS.md)

---

## Contributing

1. **Review or Author PRDs:** Document product capabilities in [spec/prds/](./spec/prds/) using [PRD_TEMPLATE.md](./spec/prds/PRD_TEMPLATE.md). Capture platform/chassis/CI decisions in [spec/architecture/](./spec/architecture/).
2. **Derive Build Specs:** Once PRDs are approved, author TDD specifications in [spec/specs/](./spec/specs/) before writing source code.
3. **Branch & Build (Strict TDD):** Create a feature branch (never push directly to `main`), write failing unit and integration tests first, and implement the feature.
4. **Verify & Open PR:** Run `make test` and `make test-robot`, push the feature branch, and open a Pull Request via `gh pr create`.
