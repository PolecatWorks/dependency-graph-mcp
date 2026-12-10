# Architecture, Contracts & Platform Standards (`dependency-graph-mcp`)

This directory holds cross-cutting technical architecture documents, backend chassis standards, and CI/CD container integration patterns for **Dependency Graph MCP**, modeled on [`PolecatWorks/Graphrag`](https://github.com/PolecatWorks/Graphrag). Product capabilities belong in [`spec/prds/`](../prds/README.md); ephemeral TDD implementation plans live in [`spec/specs/`](../specs/README.md).

## Architecture & Platform Documents

| Document | Scope |
| :--- | :--- |
| [backend-foundations.md](./backend-foundations.md) | Rust backend chassis, `clap` derive CLI, fail-fast `AppConfig` (`DEPGRAPH_BE__`), `thiserror` domain error enums, HaMS health/metrics sidecar (`:8079`), PostgreSQL SQLx migrations, and `rmcp` HTTP JSON-RPC 2.0 MCP transport. |
| [ci-cd-container-integration.md](./ci-cd-container-integration.md) | Multi-arch `cargo-chef` Docker publishing, Helm OCI packaging, Istio zero-rewrite `VirtualService` routing, and ephemeral Kubernetes Robot Framework integration pipelines via Garden. |
| [robot-testing-and-llm-eval.md](./robot-testing-and-llm-eval.md) | Unified Robot Framework testing taxonomy (`api`/`ci`, `ui` via `robotframework-browser`, opt-in `llm` via provider-agnostic MCP client + optional `llm-judge`), tag filtering, and dependency isolation. |
