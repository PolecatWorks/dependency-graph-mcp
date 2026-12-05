# Backend Foundations Architecture (`dependency-graph-mcp`)

## Overview
This document defines the Rust microservice chassis, code structure, configuration, error handling, database, MCP transport, and observability standards for **Dependency Graph MCP**, modeled directly on [`PolecatWorks/Graphrag`](https://github.com/PolecatWorks/Graphrag).

Unlike Graphrag, this service does not embed an internal LLM inference client (`rig-core`), does not require `pgvector` embeddings, and does not include Keycloak/JWKS user authentication (as it is intended to run locally, relying only on startup-configured environment variables or file-based secrets such as PostgreSQL credentials). Instead, it persists a relational property-graph network in PostgreSQL and exposes deterministic graph population and common-mode failure analysis tools over HTTP JSON-RPC 2.0 MCP so external chat interfaces and AI agents can drive the workflow.

---

## System Architecture

```mermaid
flowchart TD
    subgraph External["External Clients"]
        Chat["AI Chat UI / IDE Agent\n(MCP HTTP JSON-RPC 2.0)"]
        Robot["Robot Framework Runner"]
    end

    subgraph Container["dependency-graph-container (Rust)"]
        CLI["Clap Derive CLI (src/cli.rs)\n(-c / --config, -s / --secrets-dir)"]
        ConfigLoader["AppConfig Loader (src/config.rs)\n(YAML + DEPGRAPH_BE__ Env + File Secrets)"]

        subgraph Core["Application Core (Tokio + Axum :8080)"]
            Routes["Axum Router (src/routes.rs)\n(${api_prefix}/mcp, /mcp, /api/v1/mcp, /hello)"]
            HttpTransport["rmcp StreamableHttpService\n(Stateless NeverSessionManager, json_response: true)"]
            McpServer["DependencyGraphMcpServer\n(rmcp ServerHandler + #[tool_router] + #[prompt_router] + resources)"]
            GraphMod["Graph Store & Repository\n(src/graph/)"]
            AnalysisMod["Common-Mode Risk & Blast-Radius\n(src/analysis/)"]
            State["AppState (src/state.rs)\n(PgPool, AppConfig, DependencyGraphMcpServer)"]
        end

        HaMS["HaMS Sidecar (:8079)\n(src/hams_tools.rs)"]
    end

    PG[("PostgreSQL\n(SQLx Pool + Reversible Migrations)")]

    CLI --> ConfigLoader
    ConfigLoader -->|Validated AppConfig| State
    Chat -->|MCP Streamable HTTP| Routes
    Robot -->|HTTP + Probes| Routes
    Robot -->|Probes & Metrics| HaMS
    Routes --> HttpTransport
    HttpTransport --> McpServer
    McpServer --> GraphMod
    McpServer --> AnalysisMod
    GraphMod <-->|SQLx| PG
    AnalysisMod <-->|SQLx| PG
```

---

## Backend Module Structure (`dependency-graph-container/src/`)

Mirroring `graphrag-container/src/` in `PolecatWorks/Graphrag`, the crate is structured into focused domain modules where each module owns its configuration struct, `thiserror` error enum, validation logic, and unit tests:

```text
dependency-graph-container/
├── Cargo.toml
├── Dockerfile
├── config.yaml
├── migrations/
│   ├── <timestamp>_initial.up.sql
│   └── <timestamp>_initial.down.sql
└── src/
    ├── main.rs            # BootError enum, fail-fast boot sequence, graceful shutdown
    ├── cli.rs             # clap #[derive(Parser)] (-c/--config, -s/--secrets-dir)
    ├── config.rs          # AppConfig, ConfigError, figment loader, delegated validation
    ├── db.rs              # DatabaseConfig, DatabaseUrlConfig, DatabaseError, init_db & migrations
    ├── logging.rs         # LoggingConfig, LoggingError, tracing-subscriber EnvFilter
    ├── hams_tools.rs      # HamsHarness, HamsError (:8079 liveness/readiness/metrics/shutdown)
    ├── state.rs           # AppState (PgPool, Arc<AppConfig>, DependencyGraphMcpServer)
    ├── routes.rs          # Axum router mounting rmcp StreamableHttpService with api_prefix & TraceLayer
    ├── graph/             # Software, topology, and enterprise data/event graph models + SQLx queries
    ├── analysis/          # Lineage, commonality, blast-radius, and SPOF risk engine
    └── mcp/
        ├── mod.rs         # McpConfig (incl. allowed_hosts), McpError, McpToolError
        ├── server.rs      # rmcp ServerHandler, #[tool_router]/#[tool_handler], typed Json<T> tools
        ├── prompts.rs     # rmcp #[prompt_router]/#[prompt] handlers with typed Parameters<T>
        └── resources.rs   # Native rmcp::model::{Resource, ReadResourceResult, ResourceContents}
```

---

## Core Components & Standards

### 1. Developer Tooling (`Makefile`)
A root-level `Makefile` provides standardized targets matching `PolecatWorks/Graphrag`:
- `make dev` / `make dg-be-dev`: Frees ports `8080`/`8079` and runs `cargo run --manifest-path dependency-graph-container/Cargo.toml -- -c $(CONFIG_FILE)`.
- `make watch` / `make dg-be-watch`: Runs `cargo watch` with `DEPGRAPH_BE__LOGGING__LEVEL=debug` for hot-reloading and verbose request/MCP tracing.
- `make migrate` / `make dg-be-migrate`: Ensures `sqlx-cli` is installed, creates the database if needed, and executes `sqlx migrate run`.
- `make test` / `make dg-be-test`: Runs `cargo test -- --test-threads=1`.
- `make test-robot` / `make robot-test`: Executes `./integration-tests/run-tests-local.sh` against the already-running backend.
- `make build-docker` / `make docker`, `make docker-run`, `make helm-lint`, `make garden-up`, `make garden-test`, `make garden-down`.

### 2. CLI, Configuration & Typed Errors
- **CLI (`src/cli.rs`)**: Uses `clap` with `#[derive(Parser)]` (`-c` / `--config <FILE>`, `-s` / `--secrets-dir <DIR>`).
- **Centralized `AppConfig` (`src/config.rs`)**: Loaded via `figment` (YAML + `DEPGRAPH_BE__` env prefix + `figment_file_provider_adapter` for file-based DB credentials `username_file`/`password_file` relative to `--secrets-dir`).
- **Configurable `api_prefix`**: Defaults to `"/api/dependency-graph/v1"`, validated non-empty, starting with `'/'`, and without a trailing `'/'` when length > 1.
- **Modular Config Ownership**: `DatabaseConfig`, `McpConfig`, `LoggingConfig`, and `HamsConfig` are owned and validated by their respective modules; `AppConfig::validate()` delegates via `?`.
- **Typed Error Hierarchy (`thiserror`)**: Every module defines its own `thiserror::Error` enum (`ConfigError`, `DatabaseError`, `GraphError`, `AnalysisError`, `McpError`, `HamsError`, `LoggingError`, `BootError`). Zero `Result<_, String>` and zero runtime `std::env::var` calls.

```mermaid
classDiagram
    class ConfigError {
        <<enumeration>>
        ZeroServerPort
        InvalidApiPrefix(String)
        Database(DatabaseError)
        Mcp(McpError)
        Logging(LoggingError)
    }
    class McpError {
        <<enumeration>>
        EmptyServerName
        EmptyInstructions
        EmptyAllowedHosts
        InvalidAllowedHost(String)
        EmptyGreetingName
        Graph(GraphError)
        Analysis(AnalysisError)
        Database(sqlx::Error)
        Serialization(serde_json::Error)
    }
    class DatabaseError {
        <<enumeration>>
        EmptyUrl
        ZeroPoolSize
        ZeroTimeout
        ConnectionFailed(sqlx::Error)
        MigrationFailed(MigrateError)
    }
    ConfigError --> DatabaseError : #[from]
    ConfigError --> McpError : #[from]
```

### 3. PostgreSQL Storage Layer (`src/db.rs` & `migrations/`)
- Uses `sqlx` (`tls-rustls`, `runtime-tokio`, `postgres`, `uuid`) with an explicit connection pool (`pool_size`, `timeout_seconds`).
- Supports both direct `database.url` strings and structured `{ url, username_file, password_file }` secret resolution for Kubernetes mounts.
- Runs embedded `sqlx::migrate!("./migrations")` automatically during startup before marking readiness.
- Graph traversal (transitive dependencies, upstream blast radius, shared commonalities, SPOF detection) leverages PostgreSQL recursive CTEs (`WITH RECURSIVE`) with explicit cycle detection (`CYCLE` / visited-path arrays) and depth bounds, combined with Rust-side analysis for risk ranking and provenance path formatting.

### 4. Axum Web Service & Native `rmcp` Streamable HTTP Transport (`src/routes.rs`, `src/mcp/`)
- **Minimal HTTP Surface Area**: Primary Axum routes are intentionally kept minimal — only `GET /hello` and the mounted MCP Streamable HTTP endpoints (`.../mcp`), with health/metrics isolated on HaMS `:8079`.
- **Zero-Rewrite Istio Prefix Nesting**: Mounts routes under `config.api_prefix` (`/api/dependency-graph/v1/hello`, `/api/dependency-graph/v1/mcp`) plus root-level compatibility aliases (`/hello`, `/mcp`, `/api/v1/mcp`).
- **Native `rmcp::ServerHandler` + Macro Routers**:
  - `DependencyGraphMcpServer` implements `rmcp::ServerHandler` using stacked `#[tool_handler]` and `#[prompt_handler]` macros.
  - All 21 tools are dispatched directly through `#[tool_router]` with `Parameters<T>`, `ToolAnnotations`, and strongly-typed `rmcp::Json<T>` outputs (auto-generating both `inputSchema` and `outputSchema` plus `structuredContent` and text `content`), mapping domain/validation errors cleanly to `CallToolResult::error` (`isError: true`) via `McpToolError`.
  - All 4 workflow prompts use `#[prompt_router]` + `#[prompt]` with strongly-typed `Parameters<T>` argument structs and native `rmcp::model::{Prompt, GetPromptResult, PromptMessage}`.
  - All 4 reference and live-summary resources use native `rmcp::model::{Resource, ListResourcesResult, ReadResourceResult, ResourceContents}` in `ServerHandler::list_resources` / `read_resource`.
- **Native Stateless `StreamableHttpService`**:
  - Mounts `rmcp::transport::streamable_http_server::StreamableHttpService` directly as an Axum Tower service using `NeverSessionManager`, `legacy_session_mode: false`, `json_response: true`, `allowed_hosts` from `McpConfig` (DNS-rebinding protection covering local and Kubernetes service hostnames), and the HaMS `CancellationToken` for graceful shutdown.
  - Handles full MCP protocol negotiation (`2024-11-05` through `2026-07-28`), `server/discover`, `initialize`, `notifications/initialized` (`202 Accepted`), `ping`, `tools/*`, `prompts/*`, and `resources/*` without bespoke JSON-RPC parsing code.
- **Observability**: Wraps the router in `tower_http::trace::TraceLayer` and emits structured `tracing` events across MCP lifecycle and tool/resource execution.

### 5. Health Monitoring Sidecar (`src/hams_tools.rs`)
- Runs the `hams` crate on a dedicated port (`:8079` by default) exposing `/hams/alive`, `/hams/ready`, `/hams/startup`, `/hams/version`, `/hams/metrics` (Prometheus), and `/hams/shutdown`.
- Coordinates graceful shutdown of the primary Axum server via `tokio_util::sync::CancellationToken`.

---

## Fail-Fast Application Startup Lifecycle

```mermaid
sequenceDiagram
    participant Main as main.rs
    participant CLI as Cli::parse()
    participant Config as AppConfig (figment)
    participant Log as tracing-subscriber
    participant DB as PostgreSQL (sqlx)
    participant HaMS as HaMS Sidecar (:8079)
    participant Axum as Axum Listener (:8080)

    Main->>CLI: Parse -c/--config & -s/--secrets-dir
    Main->>Config: Load YAML + DEPGRAPH_BE__ + File Secrets
    Main->>Config: config.validate() (Fail-fast)
    Main->>Log: Build EnvFilter & init tracing
    Main->>DB: Connect PgPool & run sqlx migrations
    Main->>Axum: Build Router + AppState & bind :8080
    Main->>HaMS: Start HaMS (:8079) & register CancellationToken
    Note over Main,Axum: Service Ready (/hams/ready -> 200 OK)
```

---

## Integration Testing (`make test-robot`)

Following `PolecatWorks/Graphrag`, end-to-end integration tests use **Robot Framework** (`integration-tests/tests/*.robot`) with a custom Python keyword library (`integration-tests/lib/DependencyGraphApiLibrary.py`) targeting a running service:
- **Local Mode (`./integration-tests/run-tests-local.sh`)**: Targets `http://localhost:8080` and `http://localhost:8079`.
- **In-Cluster Mode (`./integration-tests/run-tests.sh`)**: Resolves the pod IP for direct `:8079` HaMS telemetry verification and tests `http://dependency-graph-mcp:80` via Kubernetes Service.
- Every suite cleans up created graph fixtures in `[Teardown]` hooks so test runs remain isolated and repeatable.
