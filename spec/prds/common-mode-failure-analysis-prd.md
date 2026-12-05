# PRD: Commonality & Common-Mode Failure Risk Analysis

- **Status**: `draft`
- **Owner**: `PolecatWorks`
- **Last Updated**: `2026-12-05`
- **Related Specs**: [05-deployment-topology-and-risk-analysis-spec.md](../specs/05-deployment-topology-and-risk-analysis-spec.md), [07-enterprise-data-and-event-pipeline-spec.md](../specs/07-enterprise-data-and-event-pipeline-spec.md)
- **Canonical Contracts**: [Backend Foundations](../architecture/backend-foundations.md)

> [!NOTE]
> **PRD Scope Rule**: A PRD defines **Why** and **What** (product intent, user journeys, behavioral invariants, and measurable outcomes). It does not contain source code, data schemas, CLI flags, CI/CD definitions, or unit-test checklists.

---

## 1. Problem Statement & Why Now

The primary reason for capturing software dependencies, deployment/infrastructure topologies, and enterprise data & event flows in a single graph is to uncover **hidden commonalities**, **end-to-end lineage impact**, and **common-mode failure risks**. A common-mode failure occurs when a single fault—such as a buggy shared library, an expired TLS/WAF rule, a misconfigured firewall, a DNS outage, a cluster control-plane failure, a cloud region outage, an SFTP server outage, a stalled upstream table, a degraded streaming broker, or a shared job scheduler—simultaneously degrades or takes down multiple applications, reports, streams, or triggered business actions that were assumed to be independent.

Manual architecture reviews rarely catch multi-hop shared dependencies spanning software, infrastructure, data stores, batch/stream transforms, joins, and event triggers. Automated graph analysis gives engineers, architects, and AI chat assistants deterministic, explainable visibility into shared failure domains, end-to-end data provenance, and blast radius.

---

## 2. Target Personas & Access

| Persona | Goal / Job-to-be-Done | Role / Permission Boundary |
| :--- | :--- | :--- |
| **Resilience / Reliability Architect** | Identify common-mode failure risks across critical application suites, data pipelines, and shared orchestration/storage platforms before an outage occurs. | Read & execute risk analysis queries. |
| **SRE / On-Call Engineer** | Run instant blast-radius ("what apps, reports, streams, and actions break if X fails?") and root-cause commonality ("what do these failing apps or pipelines share?") analyses. | Read & execute impact/commonality queries. |
| **Data / Enterprise Architect** | Trace end-to-end provenance sources and blast-radius impact across batch exports, SFTP/object stores, streams, joins, and triggered actions across enterprise domains. | Read & execute lineage, commonality, and SPOF queries. |
| **Engineering / Risk Leadership** | Review ranked concentration risks (e.g., % of production apps and business reports dependent on a single DNS, WAF, cloud region, SFTP server, scheduler, or library). | Read executive risk summaries. |
| **AI Chat Assistant (via MCP)** | Run structured graph analytics and synthesize human-readable lineage, impact, and risk reports with mitigation recommendations in chat. | Delegated caller permissions via MCP interface. |

---

## 3. Core Capabilities & User Journeys

```mermaid
flowchart LR
    Q1["Query: What do App/Report A, B, C share?"] --> Engine["Common-Mode Failure &\nLineage Analysis Engine"]
    Q2["Query: What is the blast radius if Component/Store/Job X fails?"] --> Engine
    Q3["Query: Trace provenance sources for Report / Action Y"] --> Engine
    Q4["Query: Rank top SPOFs & concentration risks"] --> Engine
    Q5["Query: What dependencies couple dev & prod (or cross env boundaries)?"] --> Engine

    Engine --> R1["Shared Dependencies\n(Software + Infrastructure +\nData/Event Platforms with paths)"]
    Engine --> R2["Blast Radius Report\n(Env-isolated impact: total_outage vs degraded)"]
    Engine --> R3["End-to-End Provenance\n(All source tables, triggers, jobs,\nstores & feedback-loop flags)"]
    Engine --> R4["Common-Mode Risk Ranking\n(Fan-in, criticality, AND/OR\nsemantics & coverage gaps)"]
    Engine --> R5["Cross-Environment Coupling Report\n(Shared infra/platforms/APIs & direct\nenv-boundary crossings with paths)"]
```

### Key Capabilities
- **Cross-Layer Commonality Analysis**: Given two or more applications, deployments, data assets, or business actions (or an entire portfolio/domain), compute all shared direct and transitive dependencies across software, infrastructure, data platforms, pipelines, and schedulers/event buses, returning concrete provenance paths for each shared node.
- **Cross-Environment Coupling & Isolation Analysis**: Compare two or more independent environments (e.g., `dev`, `staging`, `prod`—or all environments present in the graph) to uncover:
  - **Shared Cross-Environment Dependencies**: Shared runtime infrastructure (firewalls, clusters, NAT gateways, DNS, WAFs), data/streaming platforms (databases, SFTP servers, Kafka brokers), callable APIs, schedulers, or (optionally) software libraries depended upon by workloads across multiple environments—exposing noisy-neighbor and blast-radius bleed risks with per-environment provenance paths.
  - **Environment Boundary Crossings**: Direct or transitive links where a workload explicitly scoped to one environment (e.g., `prod`) depends on a component explicitly scoped to another environment (e.g., `dev` or `staging`), flagging accidental cross-environment leakage immediately.
  - **Configurable Layer Filtering**: Allow callers to focus operational isolation audits on runtime layers (`infrastructure`, `data`, `processing`, `event`) separately from expected shared `software` dependencies.
- **End-to-End Provenance & Dependency Exploration**: Starting from any application, dataset, report, stream, job, or triggered action, traverse all **dependency / provenance sources** deterministically (respecting each relation's dependency polarity) and surface cross-domain hops and detected feedback loops.
- **Blast-Radius / "What-If Failure" Simulation**: Given one or more failed components (e.g., a library version, firewall, load balancer, availability zone, DNS provider, cloud provider, source table, SFTP server, streaming broker, scheduler, or batch job), compute every affected deployment, application, dataset, report, stream, processing job, and triggered action along with provenance paths explaining *why* each is affected—preserving strict independence across environments.
- **Single Point of Failure (SPOF) & Concentration Risk Detection**: Identify high-fan-in nodes and shared bottlenecks where multiple applications, data flows, or triggered actions converge on a single dependency without redundancy (e.g., all production apps behind one WAF or DNS, or Billing and Sales pipelines sharing one SFTP server, Kafka cluster, or Airflow scheduler).
- **Layer-, Domain-, and Environment-Filtered Views**: Allow analysts to filter lineage, commonality, cross-environment coupling, and risk queries by layer (software, deployment/compute, network/security/edge, cloud/location, data/platform, processing/action, event/schedule, or full cross-layer), by business domain (e.g., `billing`, `sales`, `finance`), and by environment (e.g., `prod`, `dev`, `staging`).
- **Explainable Path Evidence**: Every risk finding, lineage trace, cross-environment coupling hit, and commonality result includes the concrete node/edge chains connecting affected targets to the shared failure point or data source so operators and chat interfaces can verify findings without guesswork.

---

## 4. Product Invariants & UX Edge / Error States

### Behavioral Invariants
- **Deterministic & Grounded Results**: Analysis outputs are computed deterministically from the persisted graph—never guessed or hallucinated.
- **Environment Independence in Failure & Redundancy Evaluation**: Distinct environments (`dev`, `staging`, `uat`, `prod`, etc.) are evaluated as independent operational failure domains. Sibling-deployment failover (`OR` redundancy) applies strictly within the same environment—a healthy `dev` or `staging` deployment never masks a `prod` failure as `degraded`.
- **Polarity-Normalized, Unambiguous Traversal**: Traversal always normalizes natural domain relations (`READS`, `WRITES`, `CALLS`, `TRIGGERS`, `EMITS`, `DEPENDS_ON`, `RUNS_ON`, etc.) via canonical dependency polarity and reports direction using unambiguous terms (**dependency / provenance sources** vs. **dependents / blast-radius impact**).
- **Explainable Provenance**: Every reported shared dependency, provenance source, blast-radius hit, cross-environment coupling finding, or SPOF includes the exact path(s) connecting the affected entities to the shared component or source.
- **Cycle-Safe Traversal & Feedback-Loop Flagging**: All lineage, commonality, cross-environment, blast-radius, and SPOF traversals handle cycles safely within configurable depth/result limits, explicitly reporting truncation and flagging any detected data/event feedback loops.
- **AND vs. OR, Optionality & Trigger-Condition Awareness**: Failure classification distinguishes:
  - **Required (AND) dependencies** (such as multi-input `join` / `aggregate` data inputs, required enrichment API `CALLS`, required execution triggers, or single non-redundant infrastructure paths): losing *any* required dependency results in `total_outage`.
  - **Optional / enrichment dependencies**: losing an optional data input or optional enrichment API call results in `degraded`.
  - **Redundant (OR) paths** (such as multi-AZ active-active deployments within the same environment, failover SFTP/storage sources, or primary/fallback enrichment APIs): losing one of N redundant paths results in `degraded`, while losing all paths or a shared bottleneck results in `total_outage`.
  - **Failure-activated triggers (`on_failure`)**: Error-handling or alerting actions triggered on failure are excluded from normal outage propagation so remediation paths are not misreported as broken.

### Edge, Failure & Degraded States
| Scenario | Expected User / Caller Experience |
| :--- | :--- |
| **No Shared Dependencies Found** | Return an explicit empty commonality or cross-environment coupling set (confirming independence within the modeled graph) rather than an error. |
| **Fewer Than Two Environments Modeled** | Cross-environment coupling analysis returns an empty coupling result with the list of discovered environments rather than failing. |
| **Unknown Entity in Query** | Fail fast with a clear error listing which requested application, infrastructure, data asset, callable API, job, or event identifiers do not exist in the graph. |
| **Large Graph / Depth Limit Reached** | Return results up to the configured traversal bound and include an explicit truncation flag and metadata so callers know to narrow filters. |
| **Feedback Loop Encountered** | Terminate traversal safely and include explicit feedback-loop metadata listing the cycle path(s). |
| **Disconnected / Incomplete Topology** | Clearly report applications missing deployment links and data pipelines/platforms/external APIs missing runtime or infrastructure bridges so unmodeled layers are never mistaken for "zero risk." |

---

## 5. Measurable Success Metrics & Benchmarks

| Metric / Benchmark | Target | How Measured |
| :--- | :--- | :--- |
| **SPOF & Common-Mode Detection Accuracy** | 100% precision & recall on reference cross-layer failure scenarios (shared lib, shared WAF/DNS/AZ, shared SFTP/broker/scheduler/enrichment API, same-env redundant vs. cross-env independent deployments, AND-join & required API call vs. optional enrichment, `on_failure` trigger exclusion) | Automated Robot Framework & unit test suites |
| **Cross-Environment Coupling & Boundary Detection** | 100% recall identifying shared `dev`/`prod` runtime dependencies and direct/transitive environment-boundary crossings with exact provenance paths | Automated unit & Robot Framework test suites |
| **Blast-Radius & Lineage Completeness** | 100% of transitively impacted applications, datasets, reports, streams, and triggered actions identified with valid provenance paths | Automated integration test suite |
| **Analysis Query Latency** | p95 < 500 ms for lineage, commonality, cross-environment coupling, and blast-radius queries on graphs up to 10,000 nodes | Performance / integration telemetry |

---

## 6. Explicit Non-Goals / Out of Scope

- Probabilistic Monte Carlo availability modeling, automated SLA percentage math, or wall-clock job-duration/cutoff time simulation in the initial release (focus first on deterministic structural lineage, commonalities, SPOFs, AND/OR criticality awareness, and concentration ranking).
- Live incident alerting or integration with PagerDuty/alerting pipelines.

---

## 7. Risks, Trade-offs & Open Questions

- **Risks & Mitigations**: Incomplete graph data (such as unmodeled DNS or unbridged data platforms) can create false confidence. Mitigation: report coverage/completeness indicators alongside risk summaries (e.g., how many queried apps have deployment/network/DNS edges and how many queried data platforms/jobs are bridged to deployments or infrastructure).
- **Key Trade-offs**: Exact path enumeration can explode combinatorially in dense enterprise graphs. Mitigation: return shortest paths (or capped K-shortest paths) per `(target, source/shared_node)` pair while preserving criticality evaluation across alternate paths.
- **Open Questions**:
  - [ ] Should risk ranking incorporate optional user-supplied `criticality` tiers on applications and business reports/actions (e.g., `tier-0`, `tier-1`, `tier-2`) to weight shared failure points?
  - [x] ~~Should multi-component simultaneous failure simulation ("what if Zone A AND Firewall B fail together?") be included in v1 or deferred to v2?~~ **Resolved**: Supported in v1 via multi-node failure input sets.

---

## 8. Cross-Repo Boundaries

| Dependency / Consumer | Direction | Canonical Contract |
| :--- | :--- | :--- |
| **Application & Version Dependency Graph** | Upstream data | [Application Dependency Graph PRD](./application-dependency-graph-prd.md) |
| **Deployment & Infrastructure Topology Graph** | Upstream data | [Deployment Topology Graph PRD](./deployment-topology-graph-prd.md) |
| **Enterprise Data & Event Dependency Graph** | Upstream data | [Enterprise Data & Event Dependency Graph PRD](./enterprise-data-flow-dependency-graph-prd.md) |
| **MCP HTTP Interface** | Consumer / Exposure layer | [MCP HTTP Interface PRD](./mcp-http-interface-prd.md) |

---

## PRD Quality Gate (Pre-Review Checklist)

- [x] Metadata header (`Status`, `Owner`, `Last Updated`, `Related Specs`) is complete.
- [x] Problem statement, personas, measurable metrics, explicit non-goals, and risks are filled in.
- [x] Contains **zero** source code, structs/interfaces, SQL DDL, CSS/Tailwind classes, CI/CD YAML, or file paths.
- [x] Indexed in [`spec/prds/README.md`](./README.md) with relative Markdown links.
