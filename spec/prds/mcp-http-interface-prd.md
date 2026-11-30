# PRD: MCP HTTP Interface

- **Status**: `draft`
- **Owner**: `PolecatWorks`
- **Last Updated**: `2026-11-30`
- **Related Specs**: [03-axum-hams-and-mcp-foundation-spec.md](../specs/03-axum-hams-and-mcp-foundation-spec.md), [04-app-dependency-graph-mcp-tools-spec.md](../specs/04-app-dependency-graph-mcp-tools-spec.md), [05-deployment-topology-and-risk-analysis-spec.md](../specs/05-deployment-topology-and-risk-analysis-spec.md)
- **Canonical Contracts**: [Backend Foundations](../architecture/backend-foundations.md), [CI/CD & Container Integration](../architecture/ci-cd-container-integration.md)

> [!NOTE]
> **PRD Scope Rule**: A PRD defines **Why** and **What** (product intent, user journeys, behavioral invariants, and measurable outcomes). It does not contain source code, data schemas, CLI flags, CI/CD definitions, or unit-test checklists.

---

## 1. Problem Statement & Why Now

Manually maintaining a rich dependency and infrastructure graph through rigid forms or raw SQL is tedious and slows adoption. By exposing the dependency graph and common-mode failure analysis capabilities through a standard **Model Context Protocol (MCP) over HTTP** interface, users can connect any MCP-compatible chat interface, IDE assistant, or autonomous agent directly to the service.

Through natural-language conversation, a user can describe an application, paste a dependency list or architecture summary, incrementally refine deployment topologies (pods, hosts, clusters, zones, regions, cloud providers, networks, WAFs, firewalls, load balancers, DNS), and immediately ask complex commonality and failure-risk questions grounded in deterministic graph queries.

---

## 2. Target Personas & Access

| Persona | Goal / Job-to-be-Done | Role / Permission Boundary |
| :--- | :--- | :--- |
| **Chat Interface User (Engineer / Architect)** | Populate applications, versions, dependencies, and infrastructure topologies conversationally and ask common-mode failure questions. | Interacts via MCP-connected chat client. |
| **Autonomous AI Agent / IDE Assistant** | Discover available tools, inspect input schemas, populate graph state from repositories/manifests, and run risk checks. | Standard MCP HTTP JSON-RPC 2.0 client. |
| **Platform Operator** | Deploy the MCP server behind Kubernetes/Istio ingress with standard health probes, observability, and configurable API prefix. | Operates service & monitors health/metrics. |

---

## 3. Core Capabilities & User Journeys

```mermaid
sequenceDiagram
    actor User as Engineer in Chat UI
    participant Chat as Chat Interface / AI Client
    participant MCP as Dependency Graph MCP Server
    participant DB as PostgreSQL Graph Store

    Chat->>MCP: Initialize handshake & discover available tools
    MCP-->>Chat: Server info, instructions & tool catalog with schemas

    User->>Chat: "Add payments-api v1.4.0 with openssl 3.0.12, deployed on prod-k8s-eu behind cloudflare-waf and aws-alb-eu"
    Chat->>MCP: Invoke application/dependency & deployment topology tools
    MCP->>DB: Persist normalized nodes, versions & directed edges
    DB-->>MCP: Committed graph state
    MCP-->>Chat: Structured confirmation
    Chat-->>User: Confirms payments-api v1.4.0 and topology are recorded

    User->>Chat: "What common-mode failure risks exist between payments-api and checkout-api?"
    Chat->>MCP: Invoke commonality & common-mode failure analysis tools
    MCP->>DB: Traverse software & infrastructure graph
    DB-->>MCP: Shared nodes, SPOFs & provenance paths
    MCP-->>Chat: Structured risk report with path evidence
    Chat-->>User: Explains shared WAF, DNS, and library risks with recommendations
```

### Key Capabilities
- **Standard MCP over HTTP Lifecycle**: Support stateless HTTP JSON-RPC 2.0 handshakes (`initialize`, `notifications/initialized`, `ping`), dynamic tool discovery (`tools/list`) with self-describing input schemas, and structured tool execution (`tools/call`).
- **Connectivity Smoke Test**: Provide a lightweight baseline greeting/echo tool so chat clients and integration suites can verify end-to-end MCP connectivity before mutating graph state.
- **Conversational Graph Population Tools**: Expose ergonomic, self-describing MCP tools for registering and managing:
  - Applications, application versions, and versioned software/service dependencies (BREAD + bulk registration).
  - Deployments and infrastructure topology components (pods, hosts, clusters, zones, regions, cloud providers, networks, WAFs, filters, firewalls, load balancers, DNS, etc.) and their directed relationships.
- **Conversational Exploration & Risk Analysis Tools**: Expose structured MCP tools for browsing/searching graph entities, inspecting upstream/downstream neighborhoods, finding shared dependencies across applications, simulating component failure blast radius, and ranking common-mode failure / SPOF risks.
- **Clear Agent Instructions & Self-Describing Schemas**: Return concise server instructions and strict parameter schemas during discovery so LLM-backed chat clients reliably pick the right tools and supply valid inputs without guesswork.

---

## 4. Product Invariants & UX Edge / Error States

### Behavioral Invariants
- **Stateless HTTP Transport**: Each MCP HTTP request is self-contained without requiring sticky server-side SSE sessions, enabling clean horizontal scaling and simple integration behind Kubernetes/Istio gateways.
- **Protocol vs. Tool Error Separation**: Malformed JSON-RPC requests or unknown methods return standard JSON-RPC protocol errors, whereas domain/validation/not-found failures during tool execution return structured MCP tool error responses with actionable messages so the chat model can self-correct.
- **Deterministic Tool Outputs**: Every tool returns structured, predictable payloads grounded directly in PostgreSQL state so chat interfaces can cite exact entity IDs, versions, and dependency paths.
- **Observability Without Noise**: All MCP invocations emit structured trace metadata (method, tool name, latency, outcome) for debugging and operations without leaking sensitive credentials.

### Edge, Failure & Degraded States
| Scenario | Expected User / Caller Experience |
| :--- | :--- |
| **Malformed JSON-RPC Request** | Return standard JSON-RPC invalid-request / invalid-params error with descriptive message. |
| **Unknown Tool Name** | Return a structured MCP tool error indicating the tool is not registered so the client can re-check `tools/list`. |
| **Invalid Tool Arguments** | Return a structured MCP tool error identifying the invalid or missing field so the chat agent can prompt the user or retry cleanly. |
| **Empty Graph on First Query** | Return empty structured collections with helpful status rather than errors. |
| **Database Connectivity Degraded** | Readiness probe reports unhealthy and tool calls fail fast with an explicit unavailable error. |

---

## 5. Measurable Success Metrics & Benchmarks

| Metric / Benchmark | Target | How Measured |
| :--- | :--- | :--- |
| **MCP Protocol Compliance** | 100% pass on handshake, discovery, ping, tool call, and error-envelope tests | Automated unit & Robot Framework integration suites |
| **Schema Clarity** | Every registered tool exposes a valid, complete Draft-07 JSON Schema | Automated schema validation tests |
| **End-to-End Chat Usability** | A chat client can populate a multi-app software + infrastructure topology and run a common-mode failure query exclusively via MCP tools | End-to-end Robot Framework journey suite |

---

## 6. Explicit Non-Goals / Out of Scope

- Building a custom web chat frontend inside this repository (this service provides the MCP HTTP server that external chat interfaces and IDE agents connect to).
- Embedding an internal LLM inference client inside the dependency graph service (reasoning and conversational UX live in the connected MCP chat client).
- Keycloak, OIDC, or per-user HTTP authentication (the service runs locally without user auth; any credentials such as database access are supplied at startup via environment variables or secrets files).
- Separate REST BREAD endpoints alongside MCP (HTTP surface area stays strictly minimal: connectivity check `/hello`, MCP HTTP JSON-RPC 2.0, and HaMS health/metrics sidecar).
- WebSocket or stdio-only MCP transports in the initial release (HTTP JSON-RPC 2.0 is the primary transport).

---

## 7. Risks, Trade-offs & Open Questions

- **Risks & Mitigations**: Overly granular tools can force chat agents into dozens of round-trips to populate one application's dependencies or deployment stack. Mitigation: provide both atomic BREAD tools *and* ergonomic composite/bulk tools (e.g., register an application version with its full dependency list in one call).
- **Key Trade-offs**: Stateless HTTP POST JSON-RPC 2.0 vs. streaming SSE transport. Stateless HTTP POST matches `PolecatWorks/Graphrag` and simplifies Kubernetes/Istio deployment while remaining compatible with modern MCP HTTP clients.
- **Open Questions**:
  - [x] ~~Should authentication (e.g., Keycloak JWKS bearer token verification matching `PolecatWorks/Graphrag`) be included in the initial release?~~ **Resolved**: No — local execution without Keycloak/user auth; only startup-configured env/secrets (e.g. DB credentials) are needed.
  - [x] ~~Should REST read/admin endpoints be exposed alongside MCP (for debugging/UI), or should HTTP surface area stay strictly minimal (`/hello`, `/mcp`, and HaMS probes)?~~ **Resolved**: Keep HTTP surface strictly minimal — `/hello`, MCP, and HaMS probes only.

---

## 8. Cross-Repo Boundaries

| Dependency / Consumer | Direction | Canonical Contract |
| :--- | :--- | :--- |
| **MCP Chat Clients / IDE Agents** | Upstream consumer | Standard MCP HTTP JSON-RPC 2.0 (`2024-11-05`) |
| **Backend Foundations & Deployment** | Platform chassis | [Backend Foundations](../architecture/backend-foundations.md) |
| **CI/CD & Container Integration** | Delivery pipeline | [CI/CD & Container Integration](../architecture/ci-cd-container-integration.md) |

---

## PRD Quality Gate (Pre-Review Checklist)

- [x] Metadata header (`Status`, `Owner`, `Last Updated`, `Related Specs`) is complete.
- [x] Problem statement, personas, measurable metrics, explicit non-goals, and risks are filled in.
- [x] Contains **zero** source code, structs/interfaces, SQL DDL, CSS/Tailwind classes, CI/CD YAML, or file paths.
- [x] Indexed in [`spec/prds/README.md`](./README.md) with relative Markdown links.
