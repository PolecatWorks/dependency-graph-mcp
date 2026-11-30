# PRD: Commonality & Common-Mode Failure Risk Analysis

- **Status**: `draft`
- **Owner**: `PolecatWorks`
- **Last Updated**: `2026-11-30`
- **Related Specs**: [05-deployment-topology-and-risk-analysis-spec.md](../specs/05-deployment-topology-and-risk-analysis-spec.md)
- **Canonical Contracts**: [Backend Foundations](../architecture/backend-foundations.md)

> [!NOTE]
> **PRD Scope Rule**: A PRD defines **Why** and **What** (product intent, user journeys, behavioral invariants, and measurable outcomes). It does not contain source code, data schemas, CLI flags, CI/CD definitions, or unit-test checklists.

---

## 1. Problem Statement & Why Now

The primary reason for capturing both software dependencies and deployment/infrastructure topologies in a single graph is to uncover **hidden commonalities** and **common-mode failure risks**. A common-mode failure occurs when a single fault—such as a buggy shared library, an expired TLS/WAF rule, a misconfigured firewall, a DNS outage, a cluster control-plane failure, or a cloud region outage—simultaneously degrades or takes down multiple applications that were assumed to be independent.

Manual architecture reviews rarely catch multi-hop shared dependencies across both software and infrastructure layers. Automated graph analysis gives engineers, architects, and AI chat assistants deterministic, explainable visibility into shared failure domains and blast radius.

---

## 2. Target Personas & Access

| Persona | Goal / Job-to-be-Done | Role / Permission Boundary |
| :--- | :--- | :--- |
| **Resilience / Reliability Architect** | Identify common-mode failure risks across critical application suites before an outage occurs. | Read & execute risk analysis queries. |
| **SRE / On-Call Engineer** | Run instant blast-radius ("what breaks if X fails?") and root-cause commonality ("what do these failing apps share?") analyses. | Read & execute impact/commonality queries. |
| **Engineering / Risk Leadership** | Review ranked concentration risks (e.g., % of production apps dependent on a single DNS, WAF, cloud region, or library). | Read executive risk summaries. |
| **AI Chat Assistant (via MCP)** | Run structured graph analytics and synthesize human-readable risk reports and mitigation recommendations in chat. | Delegated caller permissions via MCP interface. |

---

## 3. Core Capabilities & User Journeys

```mermaid
flowchart LR
    Q1["Query: What do App A, App B, App C share?"] --> Engine["Common-Mode Failure\nAnalysis Engine"]
    Q2["Query: What is the blast radius if Component X fails?"] --> Engine
    Q3["Query: Rank top SPOFs & concentration risks"] --> Engine

    Engine --> R1["Shared Dependencies\n(Software + Infrastructure\nwith exact paths)"]
    Engine --> R2["Blast Radius Report\n(Impacted deployments,\napps & hop paths)"]
    Engine --> R3["Common-Mode Risk Ranking\n(Fan-in, criticality,\nlack of redundancy)"]
```

### Key Capabilities
- **Cross-Application Commonality Analysis**: Given two or more applications (or deployments, or an entire suite), compute all shared direct and transitive dependencies across both software and infrastructure layers, returning the exact dependency paths from each application to each shared node.
- **Blast-Radius / "What-If Failure" Simulation**: Given one or more failed components (e.g., a library version, a specific firewall, a load balancer, an availability zone, a DNS provider, or a cloud provider), compute every affected deployment and application along with the dependency paths explaining *why* each is affected.
- **Single Point of Failure (SPOF) & Concentration Risk Detection**: Identify high-fan-in nodes and shared bottlenecks where multiple applications converge on a single dependency without an alternate/redundant path (e.g., all production apps routing through one WAF or one DNS provider, or running in one region).
- **Layer-Filtered & Cross-Layer Views**: Allow analysts to filter commonality and risk queries by layer (software-only, deployment/compute-only, network/security/edge-only, cloud/location-only, or full cross-layer) and by environment (e.g., `production`).
- **Explainable Path Evidence**: Every risk finding and commonality result must include the concrete node/edge chains connecting the affected applications to the shared failure point so operators and chat interfaces can verify and explain the finding without guesswork.

---

## 4. Product Invariants & UX Edge / Error States

### Behavioral Invariants
- **Deterministic & Grounded Results**: Analysis outputs are computed deterministically from the persisted PostgreSQL graph—never guessed or hallucinated.
- **Explainable Provenance**: Every reported shared dependency, blast-radius hit, or SPOF includes the exact path(s) from affected applications/deployments to the shared component.
- **Cycle-Safe & Bounded Graph Algorithms**: All commonality, blast-radius, and SPOF traversals handle cycles gracefully and enforce configurable depth/result limits while explicitly reporting if a result was truncated.
- **Redundancy Awareness**: When an application has multiple independent paths across redundant infrastructure (e.g., deployed across two availability zones), the analysis distinguishes *partial degradation* (losing one of N redundant paths) from *total outage* (losing the only path or a shared upstream bottleneck like a single WAF or DNS).

### Edge, Failure & Degraded States
| Scenario | Expected User / Caller Experience |
| :--- | :--- |
| **No Shared Dependencies Found** | Return an explicit empty commonality set (confirming independence within the modeled graph) rather than an error. |
| **Unknown Application or Component in Query** | Fail fast with a clear error listing which requested application or component IDs do not exist in the graph. |
| **Large Graph / Depth Limit Reached** | Return results up to the configured traversal bound and include an explicit truncation flag and metadata so callers know to narrow filters. |
| **Disconnected / Incomplete Topology** | Clearly report applications that have no recorded deployments or dependencies so missing data is never mistaken for "zero risk." |

---

## 5. Measurable Success Metrics & Benchmarks

| Metric / Benchmark | Target | How Measured |
| :--- | :--- | :--- |
| **SPOF & Common-Mode Detection Accuracy** | 100% precision & recall on reference multi-app failure scenarios (shared lib, shared WAF, shared DNS, shared AZ, redundant vs. non-redundant) | Automated Robot Framework & unit test suites |
| **Blast-Radius Completeness** | 100% of transitively impacted applications identified with valid provenance paths | Automated integration test suite |
| **Analysis Query Latency** | p95 < 500 ms for commonality and blast-radius queries on graphs up to 10,000 nodes | Performance / integration telemetry |

---

## 6. Explicit Non-Goals / Out of Scope

- Probabilistic Monte Carlo availability modeling or automated SLA percentage math in the initial release (focus first on deterministic structural commonalities, SPOFs, redundancy awareness, and concentration ranking).
- Live incident alerting or integration with PagerDuty/alerting pipelines.

---

## 7. Risks, Trade-offs & Open Questions

- **Risks & Mitigations**: Incomplete graph data can create false confidence ("no shared dependency found" simply because DNS wasn't modeled yet). Mitigation: report coverage/completeness indicators alongside risk summaries (e.g., how many queried apps have deployment/network/DNS edges recorded).
- **Key Trade-offs**: Exact path enumeration can explode combinatorially in dense graphs. Mitigation: return shortest paths (or capped K-shortest paths) per `(application, shared_node)` pair.
- **Open Questions**:
  - [ ] Should risk ranking incorporate optional user-supplied `criticality` tiers on applications (e.g., `tier-0`, `tier-1`, `tier-2`) to weight shared failure points?
  - [ ] Should multi-component simultaneous failure simulation ("what if Zone A AND Firewall B fail together?") be included in v1 or deferred to v2?

---

## 8. Cross-Repo Boundaries

| Dependency / Consumer | Direction | Canonical Contract |
| :--- | :--- | :--- |
| **Application & Version Dependency Graph** | Upstream data | [Application Dependency Graph PRD](./application-dependency-graph-prd.md) |
| **Deployment & Infrastructure Topology Graph** | Upstream data | [Deployment Topology Graph PRD](./deployment-topology-graph-prd.md) |
| **MCP HTTP Interface** | Consumer / Exposure layer | [MCP HTTP Interface PRD](./mcp-http-interface-prd.md) |

---

## PRD Quality Gate (Pre-Review Checklist)

- [x] Metadata header (`Status`, `Owner`, `Last Updated`, `Related Specs`) is complete.
- [x] Problem statement, personas, measurable metrics, explicit non-goals, and risks are filled in.
- [x] Contains **zero** source code, structs/interfaces, SQL DDL, CSS/Tailwind classes, CI/CD YAML, or file paths.
- [x] Indexed in [`spec/prds/README.md`](./README.md) with relative Markdown links.
