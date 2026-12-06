# PRD: MCP HTTP Interface

- **Status**: `draft`
- **Owner**: `PolecatWorks`
- **Last Updated**: `2026-12-06`
- **Related Specs**: [03-axum-hams-and-mcp-foundation-spec.md](../specs/03-axum-hams-and-mcp-foundation-spec.md), [04-app-dependency-graph-mcp-tools-spec.md](../specs/04-app-dependency-graph-mcp-tools-spec.md), [05-deployment-topology-and-risk-analysis-spec.md](../specs/05-deployment-topology-and-risk-analysis-spec.md), [07-enterprise-data-and-event-pipeline-spec.md](../specs/07-enterprise-data-and-event-pipeline-spec.md), [08-mcp-prompts-and-resources-spec.md](../specs/08-mcp-prompts-and-resources-spec.md), [09-rmcp-native-server-and-transport-spec.md](../specs/09-rmcp-native-server-and-transport-spec.md), [10-node-edge-curation-and-environment-isolation-spec.md](../specs/10-node-edge-curation-and-environment-isolation-spec.md), [11-scenario-snapshot-io-and-validation-spec.md](../specs/11-scenario-snapshot-io-and-validation-spec.md)
- **Canonical Contracts**: [Backend Foundations](../architecture/backend-foundations.md), [CI/CD & Container Integration](../architecture/ci-cd-container-integration.md)

> [!NOTE]
> **PRD Scope Rule**: A PRD defines **Why** and **What** (product intent, user journeys, behavioral invariants, and measurable outcomes). It does not contain source code, data schemas, CLI flags, CI/CD definitions, or unit-test checklists.

---

## 1. Problem Statement & Why Now

Manually maintaining a rich software, infrastructure, and enterprise data/event dependency graph through rigid forms or raw SQL is tedious and slows adoption. By exposing dependency graph authoring, lineage traversal, and common-mode failure analysis capabilities through a standard **Model Context Protocol (MCP) over HTTP** interface, users can connect any MCP-compatible chat interface, IDE assistant, or autonomous agent directly to the service.

Through natural-language conversation, a user can describe an application, paste a dependency list or architecture summary, capture multi-step enterprise data and event pipelines (batch exports, SFTP/object stores, ingest/split jobs, API-driven enrichment steps, streams, transforms, aggregations, joins, timed schedules, and triggered actions), incrementally refine deployment topologies (pods, hosts, clusters, zones, regions, cloud providers, networks, WAFs, firewalls, load balancers, DNS), and immediately ask complex lineage, commonality, and failure-risk questions grounded in deterministic graph queries.

---

## 2. Target Personas & Access

| Persona | Goal / Job-to-be-Done | Role / Permission Boundary |
| :--- | :--- | :--- |
| **Chat Interface User (Engineer / Architect)** | Populate applications, versions, dependencies, enterprise data/event pipelines, and infrastructure topologies conversationally and ask lineage and common-mode failure questions. | Interacts via MCP-connected chat client. |
| **Autonomous AI Agent / IDE Assistant** | Discover available tools, inspect input schemas, populate graph state from repositories/manifests/pipeline specs, and run lineage and risk checks. | Standard MCP HTTP JSON-RPC 2.0 client. |
| **Platform Operator** | Deploy the MCP server behind Kubernetes/Istio ingress with standard health probes, observability, and configurable API prefix. | Operates service & monitors health/metrics. |

---

## 3. Core Capabilities & User Journeys

```mermaid
sequenceDiagram
    actor User as Engineer in Chat UI
    participant Chat as Chat Interface / AI Client
    participant MCP as Dependency Graph MCP Server
    participant DB as Persistent Graph Store

    Chat->>MCP: Initialize handshake & discover available tools
    MCP-->>Chat: Server info, instructions & tool catalog with schemas

    User->>Chat: "Model nightly billing & sales exports to SFTP/S3, ingest+split to Kafka, enrich via Customer & FX APIs, join into revenue report, and trigger GL posting"
    Chat->>MCP: Invoke composite pipeline registration & cross-layer bridge tools
    MCP->>DB: Persist normalized data assets, platforms, called APIs, jobs, events & links transactionally
    DB-->>MCP: Committed graph state
    MCP-->>Chat: Structured confirmation
    Chat-->>User: Confirms enterprise data, enrichment & event pipeline is recorded

    User->>Chat: "What breaks if sftp-partner-eu, customer-master-api, or airflow-prod goes down?"
    Chat->>MCP: Invoke blast-radius & common-mode failure analysis tools
    MCP->>DB: Traverse software, infrastructure & data/event graph with AND/OR semantics
    DB-->>MCP: Impacted apps, reports, streams, actions & provenance paths
    MCP-->>Chat: Structured impact & risk report with path evidence
    Chat-->>User: Explains total-outage vs degraded impact across domains with recommendations
```

### Key Capabilities
- **Standard MCP over HTTP Lifecycle**: Support stateless HTTP JSON-RPC 2.0 handshakes (`initialize`, `notifications/initialized`, `ping`), dynamic discovery and execution across **tools** (`tools/list`, `tools/call`), **prompts** (`prompts/list`, `prompts/get`), and **resources** (`resources/list`, `resources/read`).
- **Connectivity Smoke Test**: Provide a lightweight baseline greeting/echo tool so chat clients and integration suites can verify end-to-end MCP connectivity before mutating graph state.
- **Conversational Graph Population & Curation Tools (Atomic & Composite)**: Expose ergonomic, self-describing MCP tools for registering, inspecting, and managing:
  - Applications, application versions, and versioned software/service dependencies (atomic BREAD + bulk registration).
  - Deployments and infrastructure topology components (pods, hosts, clusters, zones, regions, cloud providers, networks, WAFs, filters, firewalls, load balancers, DNS, etc.) and their directed relationships across independent environments (`dev`, `staging`, `prod`) and shared global components.
  - Enterprise data assets, storage/streaming/orchestration platforms, callable internal/external APIs, processing/enrichment/action steps, schedules, and events — offering **both atomic curation tools** for incremental edits **and a composite transactional pipeline registration tool** so chat agents can record multi-step batch, streaming, API-enrichment, and event-triggered flows in a single call.
  - **Cross-Layer Node/Edge Inspection & Edge Deletion**: Inspect any single node's attributes alongside its immediate incoming and outgoing edges (with full relationship criticality, redundancy, trigger condition, dependency scope, and metadata) or inspect a specific edge directly, and remove any individual directed edge cleanly without deleting either endpoint node.
- **Conversational Exploration, Lineage, Environment-Isolation & Risk Analysis Tools**: Expose structured MCP tools for browsing/searching graph entities (filtered by layer, kind, domain, or environment), tracing end-to-end provenance sources and dependent blast radius, finding shared dependencies across apps or pipelines, simulating component/platform/job failure blast radius with environment-independent redundancy semantics, auditing cross-environment shared dependencies and environment-boundary crossings (`dev` vs. `prod`), and ranking common-mode failure / SPOF risks.
- **Guided MCP Workflow Prompts (`prompts/list`, `prompts/get`)**: Serve reusable, parameterized prompt templates directly from the MCP server so any connected chat UI or CLI agent can launch standardized multi-step workflows (modeling an enterprise data/enrichment/event pipeline, investigating an outage blast radius, auditing common-mode/SPOF and cross-environment isolation risks, or registering an application's dependencies and deployment topology) without maintaining separate client-side prompt copies.
- **Self-Served MCP Reference & Summary Resources (`resources/list`, `resources/read`)**: Serve authoritative, read-only reference resources directly from the MCP server—including a modeling & dependency-polarity guide, the canonical node-kind and relation taxonomy, a worked enterprise pipeline example, and a live read-only graph inventory summary (counts by layer and domain)—so assistants stay grounded in exact server conventions.
- **Clear Agent Instructions & Self-Describing Schemas**: Return concise server instructions (including natural relation polarity, criticality conventions, and pointers to available prompts/resources) and strict parameter schemas during discovery so LLM-backed chat clients reliably pick the right tools and supply valid inputs without guesswork.

---

## 4. Product Invariants & UX Edge / Error States

### Behavioral Invariants
- **Stateless HTTP Transport**: Each MCP HTTP request is self-contained without requiring sticky server-side SSE sessions, enabling clean horizontal scaling and simple integration behind Kubernetes/Istio gateways.
- **Single Source of Truth for Guidance**: Advertised capabilities (`tools`, `prompts`, `resources`) and served reference resources reflect the server's actual canonical layers, node kinds, relations, and polarity rules so client assistants never drift out of sync with server validation.
- **Protocol vs. Tool Error Separation**: Malformed JSON-RPC requests, unknown methods, missing required prompt arguments, or unknown prompt/resource identifiers return standard JSON-RPC protocol errors, whereas domain/validation/not-found failures during tool execution return structured MCP tool error responses with actionable messages so the chat model can self-correct.
- **Deterministic Outputs**: Every tool, prompt render, and live summary resource returns structured, predictable payloads grounded directly in persisted graph state and canonical server definitions so chat interfaces can cite exact entity IDs, versions, domains, criticality classifications, and provenance paths.
- **Observability Without Noise**: All MCP invocations emit structured trace metadata (method, tool/prompt/resource name, latency, outcome) for debugging and operations without leaking sensitive credentials.

### Edge, Failure & Degraded States
| Scenario | Expected User / Caller Experience |
| :--- | :--- |
| **Malformed JSON-RPC Request** | Return standard JSON-RPC invalid-request / invalid-params error with descriptive message. |
| **Unknown Tool Name** | Return a standard JSON-RPC invalid-params error indicating the tool is not registered so the client can re-check `tools/list`. |
| **Invalid Tool Arguments** | Return a structured MCP tool error identifying the invalid or missing field so the chat agent can prompt the user or retry cleanly. |
| **Unknown Prompt or Missing Prompt Argument** | Return a standard JSON-RPC invalid-params error identifying the unknown prompt name or missing required argument so the client can re-check `prompts/list`. |
| **Unknown Resource URI** | Return a standard JSON-RPC error indicating the resource URI was not found so the client can inspect `resources/list`. |
| **Empty Graph on First Query** | Return empty structured collections (and zero-count live summary resource) with helpful status rather than errors. |
| **Database Connectivity Degraded** | Readiness probe reports unhealthy and database-backed tool/resource calls fail fast with an explicit unavailable error, while static reference resources remain readable. |

---

## 5. Measurable Success Metrics & Benchmarks

| Metric / Benchmark | Target | How Measured |
| :--- | :--- | :--- |
| **MCP Protocol Compliance** | 100% pass on handshake, discovery (`tools`, `prompts`, `resources`), ping, tool call, prompt rendering, resource reads, and error-envelope tests | Automated unit & Robot Framework integration suites |
| **Schema Clarity** | Every registered tool exposes valid, complete input and structured output JSON Schemas | Automated schema validation tests |
| **End-to-End Chat Usability** | A chat client can discover server prompts/resources, populate a multi-app software + infrastructure + enterprise data/event pipeline topology, and run lineage and common-mode failure queries exclusively via MCP | End-to-end Robot Framework journey suite |

---

## 6. Explicit Non-Goals / Out of Scope

- Building a custom web chat frontend inside this repository (this service provides the MCP HTTP server that external chat interfaces and IDE agents connect to).
- Embedding an internal LLM inference client inside the dependency graph service (reasoning and conversational UX live in the connected MCP chat client).
- Keycloak, OIDC, or per-user HTTP authentication (the service runs locally without user auth; any credentials such as database access are supplied at startup via environment variables or secrets files).
- Separate per-entity REST BREAD endpoints alongside MCP (all interactive entity curation and analysis lives on MCP Streamable HTTP; non-MCP HTTP endpoints are strictly limited to connectivity check, HaMS probes, and bulk machine-to-machine **Structured Snapshot I/O** for seeding, export, and diff as defined in [Reference Production Scenarios, Structured Snapshot I/O & Validation PRD](./scenario-snapshot-and-validation-prd.md)).
- WebSocket or stdio-only MCP transports in the initial release (stateless MCP Streamable HTTP is the primary transport).

---

## 7. Risks, Trade-offs & Open Questions

- **Risks & Mitigations**: Overly granular tools can force chat agents into dozens of round-trips to populate an application's dependencies, deployment stack, or multi-step enterprise data pipeline. Mitigation: provide both atomic BREAD tools *and* ergonomic composite/bulk transactional tools (e.g., registering an application version with its dependencies or registering a multi-step data & event pipeline in one call), while routing full-graph bulk import/export/diff to dedicated machine-to-machine Snapshot I/O endpoints so unbounded payloads stay out of LLM context windows.
- **Key Trade-offs**: Stateless MCP Streamable HTTP (preferring direct JSON responses without server-side session state) vs. stateful persistent SSE sessions. Stateless Streamable HTTP simplifies Kubernetes/Istio horizontal scaling while remaining 100% compliant with modern MCP HTTP clients.
- **Open Questions**:
  - [x] ~~Should authentication (e.g., Keycloak JWKS bearer token verification matching `PolecatWorks/Graphrag`) be included in the initial release?~~ **Resolved**: No — local execution without Keycloak/user auth; only startup-configured env/secrets (e.g. DB credentials) are needed.
  - [x] ~~Should REST read/admin endpoints be exposed alongside MCP (for debugging/UI), or should HTTP surface area stay strictly minimal?~~ **Resolved**: Keep interactive curation and analysis strictly on MCP Streamable HTTP (no per-entity REST BREAD endpoints), while exposing minimal machine-to-machine Structured Snapshot I/O endpoints (export, bulk import, structural diff in JSON/YAML) for deterministic seeding, GitOps, and automated scenario/LLM validation.

---

## 8. Cross-Repo Boundaries

| Dependency / Consumer | Direction | Canonical Contract |
| :--- | :--- | :--- |
| **MCP Chat Clients / IDE Agents** | Upstream consumer | Standard MCP Streamable HTTP (stateless JSON response mode; negotiates `2024-11-05` through `2026-07-28`) |
| **Enterprise Data & Event Dependency Graph** | Downstream domain | [Enterprise Data & Event Dependency Graph PRD](./enterprise-data-flow-dependency-graph-prd.md) |
| **Reference Scenarios & Snapshot I/O** | Sibling machine-to-machine boundary | [Reference Production Scenarios, Structured Snapshot I/O & Validation PRD](./scenario-snapshot-and-validation-prd.md) |
| **Backend Foundations & Deployment** | Platform chassis | [Backend Foundations](../architecture/backend-foundations.md) |
| **CI/CD & Container Integration** | Delivery pipeline | [CI/CD & Container Integration](../architecture/ci-cd-container-integration.md) |

---

## PRD Quality Gate (Pre-Review Checklist)

- [x] Metadata header (`Status`, `Owner`, `Last Updated`, `Related Specs`) is complete.
- [x] Problem statement, personas, measurable metrics, explicit non-goals, and risks are filled in.
- [x] Contains **zero** source code, structs/interfaces, SQL DDL, CSS/Tailwind classes, CI/CD YAML, or file paths.
- [x] Indexed in [`spec/prds/README.md`](./README.md) with relative Markdown links.
