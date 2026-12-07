# PRD: Standalone Interactive Graph Viewer UI

- **Status**: `draft`
- **Owner**: `PolecatWorks`
- **Last Updated**: `2026-12-07`
- **Related Specs**: `[12-graph-viewer-ui-spec.md](../specs/12-graph-viewer-ui-spec.md)` (pending)
- **Canonical Contracts**: [Reference Production Scenarios, Structured Snapshot I/O & Validation](./scenario-snapshot-and-validation-prd.md)

> [!NOTE]
> **PRD Scope Rule**: A PRD defines **Why** and **What** (product intent, user journeys, behavioral invariants, and measurable outcomes). It must **not** contain source code, structs/interfaces, SQL DDL, CSS/Tailwind classes, CLI flags, CI/CD YAML, or unit-test checklists — those belong in [`spec/specs/`](../specs/README.md) or [`spec/architecture/`](../architecture/README.md).

---

## 1. Problem Statement & Why Now

The Dependency Graph MCP server stores rich multi-layer topologies spanning software artifacts, deployments, shared infrastructure, and enterprise data pipelines, and exposes them to AI agents via MCP and to operators via structured snapshot exports. While JSON/YAML snapshots and MCP queries are ideal for automation and LLM reasoning, humans auditing a complex scenario or debugging a newly ingested topology struggle to build a mental model from raw text alone.

Operators and engineers need a lightweight, independently launchable visual explorer that renders the live graph in a scrollable, zoomable canvas—without coupling UI assets, CORS configuration, or frontend runtime dependencies into the core backend service.

---

## 2. Target Personas & Access

| Persona | Goal / Job-to-be-Done | Role / Permission Boundary |
| :--- | :--- | :--- |
| **Platform / SRE Engineer** | Visually inspect a seeded or live dependency topology, verify relationships across layers and environments, and spot unexpected shared infrastructure. | Read-only consumer of the live graph snapshot API. |
| **Scenario Author / Evaluator** | Quickly verify that a newly imported scenario or LLM-constructed graph has the expected nodes, edges, and layer structure. | Read-only consumer of the live graph snapshot API. |
| **Risk / Architecture Analyst** | Filter the graph by environment, layer, or domain and inspect individual node and edge attributes (criticality, redundancy groups, metadata) interactively. | Read-only consumer of the live graph snapshot API. |

---

## 3. Core Capabilities & User Journeys

```mermaid
sequenceDiagram
    actor Operator
    participant Viewer as Standalone Graph Viewer
    participant Proxy as Local Same-Origin Proxy
    participant API as Dependency Graph Backend

    Operator->>Viewer: Launch viewer locally in browser
    Viewer->>Proxy: Request live graph snapshot (JSON)
    Proxy->>API: Forward read request
    API-->>Proxy: Return canonical graph snapshot
    Proxy-->>Viewer: Same-origin snapshot response (no CORS)
    Viewer-->>Operator: Render scrollable, zoomable graph canvas

    Operator->>Viewer: Filter by layer / environment / domain or search
    Viewer-->>Operator: Update visible subgraph & counts immediately

    Operator->>Viewer: Switch layout (Hierarchical ↔ Force-Directed)
    Viewer-->>Operator: Re-layout canvas & fit viewport

    Operator->>Viewer: Select node or edge
    Viewer-->>Operator: Open detail inspector with attributes & incident links
```

### Key Capabilities
- **Zero-Coupling Independent Launch**: Runs locally as a standalone static web application with a same-origin local proxy to the backend API, requiring zero backend code changes and avoiding browser CORS errors.
- **Boot-Time Fetch & On-Demand Refresh**: Automatically loads the live graph snapshot on startup and provides an explicit refresh action (with visible last-loaded timestamp and node/edge counts) to pull updates without reloading the page.
- **Scrollable & Zoomable Canvas**: Smooth pan, mouse-wheel/pinch zoom, zoom-in/zoom-out/reset-fit controls, and visual distinction by graph layer and node kind.
- **Switchable Graph Layouts**:
  - **Hierarchical / Layered (Default)**: Organizes nodes cleanly by dependency direction / architectural layer so cross-layer relationships are immediately legible.
  - **Force-Directed**: Organic network layout for spotting dense clusters, hubs, and shared-infrastructure fan-in.
- **Interactive Filtering & Search**: Filter visible nodes and edges by architectural layer, environment, and domain, plus instant text search to locate and focus/center on matching nodes.
- **Node & Edge Detail Inspector**: Clicking any node or edge displays its full identity (canonical key, name, layer, kind, environment, domain, metadata) and connected relationships; clicking a connected neighbor navigates focus to that node.

---

## 4. Product Invariants & UX Edge / Error States

### Behavioral Invariants
- **Read-Only Guarantee**: The viewer never mutates graph state; it only issues read requests against the snapshot export API.
- **Zero Backend Modification**: The viewer works against an unmodified backend instance without requiring backend CORS headers or embedded static-file serving.
- **Faithful Graph Representation**: Every node and edge returned in the active snapshot (within the active filters) is represented accurately—no silent dropping of unknown node kinds, layers, or metadata fields.
- **Filter Consistency**: Hiding a node via layer, environment, or domain filters automatically hides edges whose endpoints are no longer both visible, while preserving the underlying fetched snapshot for instant filter toggling.

### Edge, Failure & Degraded States
| Scenario | Expected User / Caller Experience |
| :--- | :--- |
| **Empty Graph (0 nodes)** | Clear empty-state message explaining that the backend returned no graph data, with guidance to seed a scenario and a one-click **Refresh** button. |
| **Backend Unreachable / Network Error** | Prominent non-crashing error banner indicating the backend API could not be reached, showing the HTTP/network reason and a **Retry** button. |
| **Malformed / Unexpected Payload** | Explicit error state reporting that the snapshot response could not be parsed, without blanking out the chrome or throwing an unhandled white-screen error. |
| **Zero Filter Matches** | Distinct "No nodes match current filters" overlay with a one-click **Reset Filters** action (distinguished from a genuinely empty backend). |
| **Large Graph (Hundreds of Nodes)** | Layout computation remains responsive and viewport automatically fits the graph; users can narrow via layer/environment/domain filters at any time. |
| **Cyclic Dependencies** | Graphs containing dependency cycles render cleanly in both hierarchical and force-directed layouts without infinite loops or layout crashes. |

---

## 5. Measurable Success Metrics & Benchmarks

| Metric / Benchmark | Target | How Measured |
| :--- | :--- | :--- |
| **CORS & Backend Coupling** | `0` backend code changes and `0` browser CORS errors in local dev and static preview modes | Local end-to-end verification against running backend |
| **Initial Render Latency** | `< 1.5s` from page load to interactive fitted graph for reference scenarios (<= 200 nodes) | Local browser timing against seeded reference scenario |
| **Filter & Search Responsiveness** | `< 100ms` UI update when toggling layer/environment/domain filters or typing search queries | Interactive verification & unit tests on filter logic |
| **Data Fidelity** | `100%` of snapshot nodes and edges accounted for in canvas counts and inspector views | Automated unit tests on snapshot-to-graph transformation |

---

## 6. Explicit Non-Goals / Out of Scope

- **Graph Mutation / Editing**: Creating, editing, or deleting nodes and edges from the UI is out of scope for v1.
- **Live Backend Analysis Overlays**: Triggering MCP analysis tools (blast radius, SPOF, commonality, environment coupling) from the UI is deferred to a future iteration.
- **Embedding in the Backend Container / Helm Chart**: Shipping or serving the UI from the production Rust container image is explicitly out of scope.
- **Authentication / Multi-Tenant Access Control**: The viewer targets local/operator workflows alongside a locally reachable backend; browser auth flows are out of scope for v1.
- **Real-Time Streaming / WebSockets**: Live push updates from the backend are out of scope; explicit manual refresh is sufficient for v1.

---

## 7. Risks, Trade-offs & Open Questions

- **Risks & Mitigations**:
  - *Visual clutter on dense multi-layer graphs*: Mitigated by defaulting to hierarchical/layered layout, providing immediate layer/environment/domain filter toggles, and offering fit-to-view + search-to-focus.
  - *Layout performance on larger graphs*: Mitigated by keeping filtering client-side and allowing users to scope the view before re-running layout.
- **Key Trade-offs**:
  - *Local same-origin proxy vs. backend CORS / static serving*: Chose the standalone local proxy to keep the backend completely untouched and production-lean, trading away single-process launch in favor of clean separation.
  - *Client-side filtering over full snapshot vs. server-side re-query on every toggle*: Fetching the full snapshot once on boot/refresh enables instant filter toggles and accurate facet lists (available environments, layers, domains) without extra round-trips.
- **Open Questions**:
  - None blocking v1; future iterations may evaluate optional read-only analysis overlays (blast radius / SPOF highlighting) once core visual exploration is validated.

---

## 8. Cross-Repo Boundaries

| Dependency / Consumer | Direction | Canonical Contract |
| :--- | :--- | :--- |
| **Dependency Graph Backend (Snapshot Export API)** | Upstream | [Reference Production Scenarios, Structured Snapshot I/O & Validation](./scenario-snapshot-and-validation-prd.md) |

---

## PRD Quality Gate (Pre-Review Checklist)

- [x] Metadata header (`Status`, `Owner`, `Last Updated`, `Related Specs`) is complete.
- [x] Problem statement, personas, measurable metrics, explicit non-goals, and risks are filled in.
- [x] Contains **zero** source code, structs/interfaces, SQL DDL, CSS/Tailwind classes, CI/CD YAML, or file paths.
- [x] Indexed in [`spec/prds/README.md`](./README.md) with relative Markdown links.
