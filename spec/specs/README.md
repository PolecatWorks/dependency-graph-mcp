# Specifications (Specs)

This directory contains the detailed technical specifications and Test-Driven Development (TDD) contracts derived from the [Product Requirements Documents](../prds/README.md) and [Architecture Standards](../architecture/README.md).

## Spec Lifecycle

* **`draft`**: Actively being authored or refined prior to implementation.
* **`complete`**: Marked once the spec features and tests are fully implemented. Cannot be modified except to mark `deprecated`.
* **`deprecated`**: Marked when a historical spec is superseded. Preserved for auditability.

## Index of Specifications (Execution Order)

* [01. Developer Tooling, CLI, Configuration Loader & Typed Errors](./01-developer-tooling-and-config-spec.md) - `complete`
* [02. PostgreSQL Database Layer & Property-Graph Schema](./02-database-and-graph-schema-spec.md) - `complete`
* [03. Minimal Axum Service, HaMS Sidecar & MCP HTTP JSON-RPC 2.0 Foundation](./03-axum-hams-and-mcp-foundation-spec.md) - `complete`
* [04. Application & Crate Dependency Graph Repository & MCP Tools](./04-app-dependency-graph-mcp-tools-spec.md) - `complete`
* [05. Deployment Topology Graph & Cross-Layer Common-Mode Failure / Lineage Risk Analysis](./05-deployment-topology-and-risk-analysis-spec.md) - `complete`
* [07. Enterprise Data, API-Enrichment & Event Pipeline Repository & MCP Tools](./07-enterprise-data-and-event-pipeline-spec.md) - `complete`
* [06. Containerization, Helm Chart, Garden, CI/CD & Robot Framework Integration Tests](./06-ci-cd-container-and-robot-integration-spec.md) - `complete`
* [08. MCP Prompts & Reference/Summary Resources](./08-mcp-prompts-and-resources-spec.md) - `complete`
* [09. Native `rmcp` ServerHandler, Macro Routers & Streamable HTTP Transport Refactor](./09-rmcp-native-server-and-transport-spec.md) - `complete`
* [10. Node/Edge Inspection, Single-Edge Deletion & Independent Environment Isolation / Coupling Analysis](./10-node-edge-curation-and-environment-isolation-spec.md) - `complete`
* [11. Reference Production Scenario, Structured Snapshot I/O, Prompt Pack Generator & Two-Layer Validator](./11-scenario-snapshot-io-and-validation-spec.md) - `complete`
* [12. Standalone Interactive Graph Viewer UI (`ui/`)](./12-graph-viewer-ui-spec.md) - `complete`
* [13. UI Pull Request CI Validation (`ci.yml` & `skip-merge-queue.yml`)](./13-ui-ci-pr-validation-spec.md) - `complete`
* [14. Robot Framework Tag Filtering & Graph Viewer UI E2E Suite (`robotframework-browser`)](./14-robot-tag-filtering-and-ui-e2e-spec.md) - `draft`
* [15. Opt-In Provider-Agnostic LLM MCP Evaluation Suite & Optional LLM-as-Judge](./15-robot-llm-mcp-eval-spec.md) - `draft`
