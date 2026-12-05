# PRD: Deployment & Infrastructure Topology Graph

- **Status**: `draft`
- **Owner**: `PolecatWorks`
- **Last Updated**: `2026-12-05`
- **Related Specs**: [02-database-and-graph-schema-spec.md](../specs/02-database-and-graph-schema-spec.md), [05-deployment-topology-and-risk-analysis-spec.md](../specs/05-deployment-topology-and-risk-analysis-spec.md)
- **Canonical Contracts**: [Backend Foundations](../architecture/backend-foundations.md)

> [!NOTE]
> **PRD Scope Rule**: A PRD defines **Why** and **What** (product intent, user journeys, behavioral invariants, and measurable outcomes). It does not contain source code, data schemas, CLI flags, CI/CD definitions, or unit-test checklists.

---

## 1. Problem Statement & Why Now

Two applications with completely different codebases and zero shared software libraries can still fail simultaneously because their deployments share underlying runtime or network infrastructure—the same Kubernetes cluster, bare-metal host, availability zone, cloud region, cloud provider, VPC/network, WAF, traffic filter, firewall, load balancer, or DNS provider.

Without capturing deployment instances and their full infrastructure dependency chains alongside the software dependency graph and enterprise data flows, teams are blind to hidden operational coupling across their application and data estate.

---

## 2. Target Personas & Access

| Persona | Goal / Job-to-be-Done | Role / Permission Boundary |
| :--- | :--- | :--- |
| **SRE / Infrastructure Engineer** | Model deployments of application versions and connect them to compute, orchestration, network, edge, and cloud components. | Read & write deployment and infrastructure topology. |
| **Cloud / Enterprise Architect** | Review multi-region and multi-cloud placement of critical applications and data platforms to verify resilience and isolation assumptions. | Read & analyze deployment topology. |
| **Incident Commander** | Quickly trace which running deployments, data platforms, and downstream pipelines sit behind a degraded load balancer, WAF, firewall, zone, or DNS provider. | Read & traverse infrastructure impact. |
| **AI Chat Assistant (via MCP)** | Interactively capture infrastructure topologies described in conversation or architecture notes and answer placement questions. | Delegated caller permissions via MCP interface. |

---

## 3. Core Capabilities & User Journeys

```mermaid
flowchart TD
    AppVer["Application Version\n(e.g., checkout-svc v3.1.0)"]
    Dep["Deployment Instance\n(e.g., checkout-prod-eu)"]

    subgraph Compute["Compute & Orchestration Path"]
        Pod["Pod / Workload"]
        Host["Host / Node"]
        Cluster["Cluster"]
        Zone["Availability Zone"]
        Region["Region"]
        Cloud["Cloud Provider"]
    end

    subgraph EdgeNet["Network, Edge & Security Path"]
        DNS["DNS Provider / Zone"]
        WAF["WAF / Edge Filter"]
        LB["Load Balancer"]
        FW["Firewall / Security Gateway"]
        Net["Network / VPC / Subnet"]
    end

    AppVer -->|DEPLOYED_AS| Dep
    Dep -->|RUNS_ON| Pod
    Pod -->|SCHEDULED_ON| Host
    Host -->|MEMBER_OF| Cluster
    Cluster -->|LOCATED_IN| Zone
    Zone -->|PART_OF| Region
    Region -->|PROVIDED_BY| Cloud

    Dep -->|EXPOSED_VIA| LB
    LB -->|PROTECTED_BY| WAF
    WAF -->|RESOLVED_BY| DNS
    Dep -->|ROUTES_THROUGH| FW
    FW -->|ATTACHED_TO| Net
    Net -->|LOCATED_IN| Region
```

### Key Capabilities
- **Deployment Instance Modeling**: Link a specific `(application, version)` to one or more named deployments (e.g., `prod-us-east`, `prod-eu-west`, `dr-standby`), capturing environment and criticality attributes.
- **Rich Infrastructure Taxonomy (Extensible)**: Support first-class infrastructure node types covering compute, orchestration, networking, edge, security, and cloud hierarchy—including pods, hosts/nodes, clusters, availability zones, regions, cloud providers, networks/VPCs/subnets, WAFs, traffic filters, firewalls, load balancers, DNS providers/zones, ingress controllers, CDNs, and custom user-defined component types.
- **Multi-Dimensional Topology Relationships**: Allow a deployment (or a bridged data platform/processing job) to depend on multiple parallel infrastructure paths simultaneously (e.g., compute containment hierarchy, ingress/egress network path, DNS resolution, security/filtering controls, and shared backing services).
- **Bidirectional Topology Exploration**: Traverse both **dependencies** (from an application deployment or bridged data platform down through pods, hosts, clusters, networks, firewalls, WAFs, load balancers, DNS, zones, regions, and cloud providers) and **dependents / blast-radius impact** (from any infrastructure component—such as a specific firewall, zone, or cloud provider—out to every affected deployment, application, data platform, and downstream data/event pipeline).
- **Flexible Attributes & Metadata**: Store structured key-value properties on infrastructure nodes and relationships (e.g., redundancy mode such as active-active vs. active-passive, CIDR/subnet, vendor, tier, failover capability) to enrich risk analysis.

- **Independent Environment Modeling**: Treat operational environments (such as `dev`, `staging`, `uat`, `prod`) as independent failure domains. Deployments and environment-dedicated infrastructure belong to their declared environment, while shared or global infrastructure (such as a corporate egress firewall, shared DNS provider, or multi-tenant cluster) can be modeled explicitly as shared across environments so cross-environment coupling can be audited.
- **Granular Node & Edge Inspection and Deletion**: Allow operators and assistants to inspect a specific deployment or infrastructure node alongside all of its immediate incoming and outgoing relationships (including criticality, redundancy, and metadata) and to delete an individual directed edge cleanly without removing either endpoint node.

---

## 4. Product Invariants & UX Edge / Error States

### Behavioral Invariants
- **Deployment-to-Version Grounding**: Every deployment instance explicitly references an application (and version) so software-layer and infrastructure-layer graphs form a single connected network.
- **Environment-Scoped Redundancy Independence**: Redundant failover (`OR`) across sibling deployments of an application version applies **only within the same environment**. A healthy deployment in `dev` or `staging` never acts as a failover peer for `prod` and must never downgrade a `prod` outage to `degraded`.
- **Extensible Yet Normalized Taxonomy**: Core infrastructure categories (compute, network, security, edge, location/provider) use canonical names to ensure consistent grouping, while permitting custom component types so operators are never blocked from modeling specialized gear or SaaS dependencies.
- **Relationship Direction Semantics**: Infrastructure dependency edges preserve clear directional semantics ("A depends on / runs on / routes through B") and align with the graph engine's canonical dependency-polarity rules so provenance/dependency and blast-radius/dependent queries remain unambiguous across infrastructure and data layers.
- **No Silent Orphan Deletion & Clean Edge Removal**: Deleting an infrastructure node that still has active dependent deployments or bridged data platforms requires explicit confirmation/cascade or returns a clear conflict listing dependent entities; deleting a single directed relationship removes only that edge while leaving both endpoint nodes intact.

### Edge, Failure & Degraded States
| Scenario | Expected User / Caller Experience |
| :--- | :--- |
| **Empty / First-Run State** | Topology queries return empty results with clear guidance rather than errors. |
| **Invalid Relationship or Missing Target** | Linking a deployment to a non-existent infrastructure node either explicitly creates the node (when requested) or returns a clear validation error identifying the missing endpoint. |
| **Duplicate Infrastructure Node** | Re-registering an existing infrastructure component within the same environment scope merges/updates attributes idempotently rather than creating duplicates; distinct environments with the same logical name must remain separable rather than silently overwriting each other's environment ownership. |
| **Deleting a Non-Existent Edge** | Removing a directed relationship that does not exist returns a clear not-found error identifying the source, relation, and target rather than failing silently. |
| **Partial Topology Depth** | Deployments may be modeled at coarse granularity first (e.g., directly to a region and WAF) and refined later (adding clusters, hosts, and pods) without breaking existing queries. |

---

## 5. Measurable Success Metrics & Benchmarks

| Metric / Benchmark | Target | How Measured |
| :--- | :--- | :--- |
| **Full-Stack Path Completeness** | 100% accurate dependency and dependent/impact traversal across 6+ infrastructure hops | Automated integration test suite |
| **Entity Deduplication** | 0 split-brain duplicates when two applications or data platforms independently reference the same shared cluster, WAF, firewall, or DNS | Automated integration test suite |
| **Environment Isolation Accuracy** | 100% separation of sibling-deployment redundancy by environment (losing the sole `prod` deployment always reports `total_outage` for `prod` regardless of `dev`/`staging` instances) | Automated unit & integration test suite |
| **Incremental Refinement & Edge Curation** | Inserting intermediate layers, inspecting exact edge attributes, and removing individual edges preserve graph integrity without deleting unrelated nodes | Integration test suite |

---

## 6. Explicit Non-Goals / Out of Scope

- Live Kubernetes cluster scraping, cloud provider API discovery agents, or real-time infrastructure telemetry ingestion in the initial release (operators and external automation/chat agents populate the graph via MCP).
- Automated remediation, traffic shifting, or infrastructure-as-code provisioning.

---

## 7. Risks, Trade-offs & Open Questions

- **Risks & Mitigations**: Ephemeral pods change names frequently in Kubernetes. Mitigation: allow modeling at either workload/deployment/replica-set level or pod level depending on operator preference.
- **Key Trade-offs**: Strict predefined schema per infrastructure type vs. a flexible typed graph model with canonical type labels and JSON metadata. A flexible typed graph avoids schema churn every time a new network/security appliance type is introduced. Similarly, environment-scoped vs. global infrastructure identities must balance preventing accidental `dev`/`prod` overwrites against keeping shared global components (e.g., a single global WAF or DNS) easy to reference.
- **Open Questions**:
  - [x] ~~Should relationships carry an optional `redundancy` / `failover` attribute (e.g., `single`, `active-active`, `active-passive`) from day one to distinguish hard SPOFs from redundant pairs?~~ **Resolved**: Yes — supported alongside dependency criticality (`required`, `optional`, `redundant`).
  - [x] ~~Should we support grouping multiple deployments into an environment or logical service boundary (e.g., `production`, `payments-suite`)?~~ **Resolved**: Yes — environments (`dev`, `staging`, `uat`, `prod`, etc.) are modeled as independent operational failure domains with environment-scoped redundancy and explicit cross-environment shared-dependency analysis.

---

## 8. Cross-Repo Boundaries

| Dependency / Consumer | Direction | Canonical Contract |
| :--- | :--- | :--- |
| **Application & Version Dependency Graph** | Internal sibling domain | [Application Dependency Graph PRD](./application-dependency-graph-prd.md) |
| **Enterprise Data & Event Dependency Graph** | Internal sibling domain (infrastructure hosting bridge) | [Enterprise Data & Event Dependency Graph PRD](./enterprise-data-flow-dependency-graph-prd.md) |
| **Commonality & Common-Mode Failure Analysis** | Downstream consumer | [Common-Mode Failure Analysis PRD](./common-mode-failure-analysis-prd.md) |
| **MCP HTTP Interface** | Upstream transport | [MCP HTTP Interface PRD](./mcp-http-interface-prd.md) |

---

## PRD Quality Gate (Pre-Review Checklist)

- [x] Metadata header (`Status`, `Owner`, `Last Updated`, `Related Specs`) is complete.
- [x] Problem statement, personas, measurable metrics, explicit non-goals, and risks are filled in.
- [x] Contains **zero** source code, structs/interfaces, SQL DDL, CSS/Tailwind classes, CI/CD YAML, or file paths.
- [x] Indexed in [`spec/prds/README.md`](./README.md) with relative Markdown links.
