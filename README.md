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

1. **Primary Axum Service (`:8080`)**: Serves the stateless HTTP JSON-RPC 2.0 MCP endpoint (built with `rmcp` + `schemars`) and lightweight operational/REST endpoints under a configurable `api_prefix` (default `/api/dependency-graph/v1`) for zero-rewrite Istio `VirtualService` routing.
2. **Health Monitoring Sidecar (`:8079`)**: Powered by the [`hams`](https://github.com/PolecatWorks/hams) crate, serving Kubernetes liveness/readiness/startup probes, Prometheus metrics, version metadata, and graceful shutdown coordination via `CancellationToken`.

```mermaid
flowchart LR
    Chat["AI Chat UI / IDE Agent\n(MCP HTTP Client)"]
    Robot["Robot Framework\nIntegration Suite"]

    subgraph "Dependency Graph MCP Process (Rust)"
        subgraph "Primary Axum API (:8080)"
            Hello["GET /hello"]
            MCP["POST /api/dependency-graph/v1/mcp\n(POST /mcp, POST /api/v1/mcp)"]
            RPC["JSON-RPC 2.0 Dispatcher\n(src/mcp/rpc.rs)"]
            ToolRouter["DependencyGraphMcpServer\n(rmcp #[tool_router])"]
        end

        subgraph "Domain Engines"
            GraphEngine["Dependency Graph Store\n(Apps, Versions, Topology)"]
            RiskEngine["Common-Mode Failure &\nBlast-Radius Analyzer"]
        end

        subgraph "HaMS Sidecar (:8079)"
            Alive["GET /hams/alive"]
            Ready["GET /hams/ready"]
            Metrics["GET /hams/metrics"]
            Shutdown["GET /hams/shutdown"]
        end
    end

    Postgres[("PostgreSQL\n(Nodes, Versions, Topology,\nDirected Dependency Edges)")]

    Chat -->|"HTTP POST JSON-RPC 2.0"| MCP
    Robot --> Hello
    Robot --> MCP
    Robot --> Alive
    Robot --> Ready
    Robot --> Metrics

    MCP --> RPC
    RPC --> ToolRouter
    ToolRouter --> GraphEngine
    ToolRouter --> RiskEngine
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
│       ├── state.rs                   # Shared AppState (PgPool, AppConfig, GraphService, McpServer)
│       ├── routes.rs                  # Axum router with configurable api_prefix & TraceLayer
│       ├── graph/                     # Application, version & deployment topology graph repository
│       ├── analysis/                  # Shared dependency, SPOF & common-mode failure risk engine
│       └── mcp/
│           ├── mod.rs                 # McpConfig & McpError (thiserror)
│           ├── rpc.rs                 # Stateless HTTP JSON-RPC 2.0 dispatcher
│           └── server.rs              # rmcp #[tool_router] tool definitions & schemars schemas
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
| `POST` | `${api_prefix}/mcp` (and `/mcp`, `/api/v1/mcp`) | `200 OK` / `204 No Content` | Stateless MCP HTTP JSON-RPC 2.0 endpoint supporting `initialize`, `notifications/initialized`, `ping`, `tools/list`, and `tools/call`. |

#### Example: MCP Handshake & Tool Discovery

```bash
# 1. Initialize Handshake
curl -X POST http://localhost:8080/api/dependency-graph/v1/mcp \
  -H "Content-Type: application/json" \
  -d '{
    "jsonrpc": "2.0",
    "id": 1,
    "method": "initialize",
    "params": {}
  }'

# 2. List Available Tools (auto-generated Draft-07 JSON Schemas)
curl -X POST http://localhost:8080/api/dependency-graph/v1/mcp \
  -H "Content-Type: application/json" \
  -d '{
    "jsonrpc": "2.0",
    "id": 2,
    "method": "tools/list",
    "params": {}
  }'
```

#### Connecting Local Agents (Gemini CLI & MCP Clients)

This repository includes preconfigured project-level MCP client configs pointing to the local server (`http://127.0.0.1:8080/api/dependency-graph/v1/mcp`):

- **Gemini CLI**: [`.gemini/settings.json`](./.gemini/settings.json) (uses `httpUrl` for Streamable HTTP). Start the server with `make dev` or `make watch`, then run `gemini` in the repo root (verify with `gemini mcp list` or `/mcp`).
- **Other MCP Clients (Claude Code, Cursor, etc.)**: [`.mcp.json`](./.mcp.json) (uses `type: "http"` and `url`).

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
make migrate
```

### 2. Run the Development Server

```bash
# Standard dev run (cleans ports 8080/8079 and runs with default config.yaml)
make dev

# Hot-reload watch mode with DEBUG logging (via cargo-watch)
make watch
```

### 3. Container & Kubernetes Workflows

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
