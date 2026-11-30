# PRD: Application & Version Dependency Graph

- **Status**: `draft`
- **Owner**: `PolecatWorks`
- **Last Updated**: `2026-11-30`
- **Related Specs**: [02-database-and-graph-schema-spec.md](../specs/02-database-and-graph-schema-spec.md), [04-app-dependency-graph-mcp-tools-spec.md](../specs/04-app-dependency-graph-mcp-tools-spec.md)
- **Canonical Contracts**: [Backend Foundations](../architecture/backend-foundations.md)

> [!NOTE]
> **PRD Scope Rule**: A PRD defines **Why** and **What** (product intent, user journeys, behavioral invariants, and measurable outcomes). It does not contain source code, data schemas, CLI flags, CI/CD definitions, or unit-test checklists.

---

## 1. Problem Statement & Why Now

Organizations operating a suite of applications often lack a unified, version-aware view of what each application depends on—spanning libraries, runtimes, internal services, APIs, databases, and messaging platforms. Dependency information is fragmented across lockfiles, spreadsheets, wikis, and tribal knowledge. When a critical vulnerability, breaking upgrade, or upstream service outage occurs, teams cannot quickly answer which applications and which exact versions share the affected dependency.

Capturing applications, their versions, and their versioned dependencies inside a persistent graph enables rapid cross-application commonality discovery and establishes the software layer for end-to-end failure risk analysis.

---

## 2. Target Personas & Access

| Persona | Goal / Job-to-be-Done | Role / Permission Boundary |
| :--- | :--- | :--- |
| **Application Engineer / Tech Lead** | Register an application version and its direct dependencies (with versions) as releases change. | Read & write application and dependency records. |
| **Platform / SRE Engineer** | Query all applications that depend on a given package, runtime, or shared service across versions. | Read, traverse, and curate dependency graph. |
| **Security / Risk Analyst** | Identify every application version exposed to a specific dependency version or version range. | Read & run commonality and impact queries. |
| **AI Chat Assistant (via MCP)** | Translate natural-language user descriptions or SBOM snippets into structured graph updates and answer portfolio dependency questions. | Delegated caller permissions via MCP interface. |

---

## 3. Core Capabilities & User Journeys

```mermaid
sequenceDiagram
    actor User as Operator / Chat Client
    participant Graph as Dependency Graph Service

    User->>Graph: Register application + version (e.g., billing-api v2.4.0)
    User->>Graph: Provide dependencies + versions (e.g., openssl 3.0.12, postgres-client 1.8.0, auth-svc v1.2.0)
    Graph-->>User: Confirm idempotent graph registration (app, version, dependency links)
    User->>Graph: Query shared dependencies across application suite
    Graph-->>User: Return common dependencies, version spread, and affected applications
```

### Key Capabilities
- **Application & Version Registration**: Capture an application name, its version identifier, and optional metadata (e.g., owning team, criticality tier, lifecycle status). Multiple versions of the same application can coexist in the graph so teams can compare active, staging, and legacy releases.
- **Versioned, Ecosystem-Qualified Dependency Capture**: Record dependencies for a specific application version, specifying each dependency's name, `ecosystem` qualifier (focusing first on Rust `crates.io` — using `dependency-graph-mcp` itself as the initial reference example — while keeping the model extensible to `npm`, `pypi`, `go`, `internal-service`, etc.), dependency kind, version or version constraint, and relationship nature (e.g., runtime, build-time, dev, optional).
- **Transitive Graph Construction**: When a dependency is itself an application or component with its own recorded dependencies, automatically connect the graph to support multi-hop transitive dependency traversal.
- **Common Dependency Discovery**: Query across a selected suite of applications (or the entire portfolio) to find dependencies shared by two or more applications, highlighting both exact version matches and version fragmentation across applications.
- **Graph Curation & Lifecycle Management**: Browse, inspect, update, and remove applications, versions, and dependency links as software evolves or is decommissioned.

---

## 4. Product Invariants & UX Edge / Error States

### Behavioral Invariants
- **Version-Scoped Identity**: Dependencies belong to a specific `(application, version)` release rather than overwriting a single unversioned application record, preserving historical and multi-environment accuracy.
- **Idempotent Registration**: Re-submitting the same application version and identical dependency declarations updates metadata cleanly without duplicating nodes or edges.
- **Cycle-Safe Traversal**: Circular dependencies (such as mutually dependent internal services) must be safely represented and traversed without infinite loops or timeouts.
- **Explicit Distinction Between Direct and Transitive Links**: Query results clearly distinguish direct dependencies from transitive (multi-hop) dependencies and report hop depth.

### Edge, Failure & Degraded States
| Scenario | Expected User / Caller Experience |
| :--- | :--- |
| **Empty / First-Run State** | Queries return an empty collection with clear metadata indicating zero registered applications rather than failing. |
| **Invalid or Missing Identifier** | Reject empty application names, empty version strings, or unnamed dependencies with a clear validation error before mutating state. |
| **Unknown Application or Version** | Read, update, or traversal requests targeting a non-existent application or version return an explicit not-found error. |
| **Conflicting Dependency Version Update** | Updating an existing dependency link replaces or versions the declared edge deterministically and reports what changed. |
| **Database Unavailable** | Fail fast with a structured service-unavailable error; never silently drop writes or return fabricated partial graphs. |

---

## 5. Measurable Success Metrics & Benchmarks

| Metric / Benchmark | Target | How Measured |
| :--- | :--- | :--- |
| **Common Dependency Recall** | 100% accuracy on multi-app reference suites (starting with Rust crates and `dependency-graph-mcp` as the dogfooding example) | Automated integration test suite |
| **Idempotent Re-Ingestion** | 0 duplicate nodes or edges after repeated registration of the same app version | Automated integration test suite |
| **Cycle Resilience** | 100% bounded termination on cyclic service graphs | Unit & integration test suite |
| **Traversal Latency** | p95 < 300 ms for graphs up to 10,000 nodes / 50,000 edges | Performance / integration telemetry |

---

## 6. Explicit Non-Goals / Out of Scope

- Automated parsing of every language-specific package manager lockfile format inside the initial release (focus first on Rust crates via structured MCP inputs; chat/MCP clients or external adapters may parse lockfiles and pass structured dependency lists).
- Automated CVE database synchronization or vulnerability scoring feeds (may be layered on later once the dependency graph is established).
- Source-code static analysis or build-pipeline instrumentation.

---

## 7. Risks, Trade-offs & Open Questions

- **Risks & Mitigations**: Naming inconsistencies (e.g., `postgres` vs `postgresql` vs `pg`) can hide common dependencies. Mitigation: normalize canonical identifiers and scope dependencies by `ecosystem` qualifier (`crates.io` first, extensible to other ecosystems).
- **Key Trade-offs**: Requiring strict Semantic Versioning (`semver`) vs. allowing arbitrary version strings (e.g., git SHAs, date tags, container digests). Allowing flexible version strings while parsing `semver` when present avoids blocking real-world registries.
- **Open Questions**:
  - [x] ~~Should dependencies carry an optional `ecosystem` / `namespace` qualifier (e.g., `crates.io`, `npm`, `pypi`, `internal-service`) to prevent name collisions across ecosystems?~~ **Resolved**: Yes — focus initially on Rust crates (`crates.io`) using `dependency-graph-mcp` as the reference example, while keeping `ecosystem` extensible for future ecosystems.
  - [ ] Should replacing an application version's dependency list support both additive upsert and full-snapshot replacement modes?

---

## 8. Cross-Repo Boundaries

| Dependency / Consumer | Direction | Canonical Contract |
| :--- | :--- | :--- |
| **Deployment & Infrastructure Topology Graph** | Internal sibling domain | [Deployment Topology Graph PRD](./deployment-topology-graph-prd.md) |
| **Commonality & Common-Mode Failure Analysis** | Downstream consumer | [Common-Mode Failure Analysis PRD](./common-mode-failure-analysis-prd.md) |
| **MCP HTTP Interface** | Upstream transport | [MCP HTTP Interface PRD](./mcp-http-interface-prd.md) |

---

## PRD Quality Gate (Pre-Review Checklist)

- [x] Metadata header (`Status`, `Owner`, `Last Updated`, `Related Specs`) is complete.
- [x] Problem statement, personas, measurable metrics, explicit non-goals, and risks are filled in.
- [x] Contains **zero** source code, structs/interfaces, SQL DDL, CSS/Tailwind classes, CI/CD YAML, or file paths.
- [x] Indexed in [`spec/prds/README.md`](./README.md) with relative Markdown links.
