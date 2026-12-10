# Research: PostgreSQL Graph Plugins vs. In-Memory Rust Analysis (`GraphSnapshot`)

**Date:** 2026-12-10
**Status:** `reference`
**Related Docs:**
- [Backend Foundations Architecture](../architecture/backend-foundations.md)
- [Spec 02: PostgreSQL Database Layer & Property-Graph Schema](../specs/02-database-and-graph-schema-spec.md)
- [Commonality & Common-Mode Failure Risk Analysis PRD](../prds/common-mode-failure-analysis-prd.md)

---

## Executive Summary

**Question:** Does PostgreSQL support graph queries via a plugin so we can extend query complexity, or is our current pattern better — and why?

**Verdict:** PostgreSQL does have mature graph extensions (most notably **Apache AGE** for openCypher and **pgRouting** for weighted routing), and native **SQL/PGQ** is under development for future PostgreSQL releases. However, **our current hybrid pattern (normalized PostgreSQL tables + in-memory Rust `GraphSnapshot`) is the stronger architecture for `dependency-graph-mcp`.**

Moving graph analysis into a Postgres graph plugin would add operational friction, weaken relational schema enforcement and `sqlx` type safety, and **still fail to express our hardest domain algorithms** (fixed-point AND/OR redundancy lattices, mixed-polarity bridges, and environment-scoped rollups) cleanly. To extend query complexity, we should instead project `GraphSnapshot` into **`petgraph`** in Rust and add lightweight revision-based snapshot caching when graph size warrants it.

---

## 1. Current Architecture Baseline

`dependency-graph-mcp` uses a **two-tier relational-persistence + in-memory Rust graph engine** pattern:

1. **PostgreSQL (`postgres:16-alpine`)** stores the canonical unified property graph in two strictly constrained tables, `graph_nodes` and `graph_edges` ([initial migration](../../dependency-graph-container/migrations/20261130000000_initial_graph_schema.up.sql)), enforcing `UNIQUE (canonical_key)`, `UNIQUE (source_id, target_id, relation)`, `CHECK` constraints (`layer`, `criticality`, `redundancy`, `trigger_condition`, `source_id <> target_id`), and B-tree indexes.
2. **Targeted SQL Recursive CTE** handles uniform, single-relation software dependency trees in [`src/graph/software.rs`](../../dependency-graph-container/src/graph/software.rs) (`WITH RECURSIVE dep_tree` over `DEPENDS_ON`).
3. **In-Memory Rust Analysis Engine (`GraphSnapshot`)** loads `graph_nodes` and `graph_edges` in two bulk queries ([`GraphSnapshot::load`](../../dependency-graph-container/src/analysis/graph_view.rs)), normalizes mixed-direction relations via [`src/graph/polarity.rs`](../../dependency-graph-container/src/graph/polarity.rs), builds bidirectional adjacency lists (`deps_of`, `dependents_of`), and executes all cross-layer risk algorithms deterministically in Rust memory.

```mermaid
flowchart LR
    PG[("PostgreSQL 16\ngraph_nodes & graph_edges\n(ACID + CHECK + UNIQUE)")]

    subgraph Rust["Rust Backend (dependency-graph-container)"]
        CTE["Targeted SQL CTE\n(software.rs: DEPENDS_ON tree)"]
        Load["GraphSnapshot::load\n(2 bulk SELECTs)"]
        Norm["Polarity & Bridge Normalization\n(polarity.rs + per-env DEPLOYED_AS)"]
        Adj["In-Memory Adjacency Lists\n(deps_of / dependents_of)"]

        subgraph Engines["Deterministic Analysis Engines"]
            Lin["Lineage & Cycle Detection\n(lineage.rs)"]
            Blast["Fixed-Point Blast Radius\n(blast_radius.rs)"]
            Spof["All-Candidate SPOF Ranking\n(spof.rs)"]
            Common["Common-Mode Shared Deps\n(commonality.rs)"]
            Env["Env Coupling & Crossings\n(env_coupling.rs)"]
        end
    end

    PG -->|"Single-relation traversal"| CTE
    PG -->|"Bulk snapshot read"| Load
    Load --> Norm --> Adj
    Adj --> Lin
    Adj --> Blast
    Adj --> Spof
    Adj --> Common
    Adj --> Env
```

---

## 2. PostgreSQL Graph Options Evaluated (as of December 2026)

| Option | Capabilities | Operational & Technical Trade-offs |
| :--- | :--- | :--- |
| **Apache AGE** (openCypher extension) | Top-level Apache project supporting PostgreSQL 11–18. Adds labeled property graphs and `openCypher` (`MATCH ...`) queries inside PostgreSQL transactions via `cypher(...)` table functions. | Stores vertices/edges in its own schema tables as JSON-like `agtype` rather than directly querying existing relational tables (`graph_nodes`/`graph_edges`). Still executes relational scans/joins underneath (no true index-free adjacency). Requires custom Postgres packaging (`apache/age` image instead of stock `postgres:16-alpine`) and lacks support on some managed Postgres services (e.g., AWS RDS/Aurora; Azure Flexible Server supports it). |
| **pgRouting** | Mature extension providing Dijkstra, A*, all-pairs shortest path, connected components, and flow/min-cut directly over relational edge tables. | Designed for numeric weighted routing networks (e.g., GIS/road graphs). Cannot natively evaluate boolean/lattice criticality semantics (`required` vs. grouped `redundant` vs. `optional`), dual-polarity bridges, or `on_failure` trigger separation. |
| **Native SQL/PGQ** (`CREATE PROPERTY GRAPH` / `GRAPH_TABLE`) | ISO SQL:2023 standard defining read-only property graph views over existing relational tables with Cypher-like `MATCH` syntax. | **Reverted from PostgreSQL 19 Beta 4 (Sep 2026)** and excluded from PG 19 GA (Nov 2026); earliest availability is **PostgreSQL 20+**. Even when released, initial versions rewrite fixed-depth `MATCH` patterns into standard SQL `JOIN`s rather than providing a native graph execution engine. |
| **Built-in `WITH RECURSIVE` CTEs** | Standard SQL in stock PostgreSQL; zero extensions required. | Well-suited for shallow or uniform single-relation traversals (already used in `software.rs`). Rapidly becomes unreadable, hard to test, and expensive when state must accumulate across grouped OR-redundancy sets and multi-pass convergence. |
| **Native Graph DB** (Neo4j, Memgraph) | Index-free adjacency, full Cypher/GQL, mature graph algorithm libraries (GDS / MAGE), built for millions+ edges. | Introduces a second stateful database to operate, back up, secure, and synchronize with PostgreSQL. Overkill unless graph size exceeds in-memory bounds or ad-hoc Cypher querying becomes a first-class product feature. |

---

## 3. Why the Current Pattern Wins for `dependency-graph-mcp`

### 3.1 Our Hard Queries Are Stateful Fixed-Point Algorithms, Not Pattern Matching

Declarative graph languages (Cypher / SQL/PGQ) excel at **structural pattern matching** (e.g., *"find all paths of shape `(app)-[:DEPLOYED_AS]->(dep)-[:ROUTES_THROUGH]->(fw)`"*).

By contrast, [`evaluate_blast_radius`](../../dependency-graph-container/src/analysis/blast_radius.rs) computes a **monotone fixed-point lattice** (`None < Degraded < TotalOutage`) over normalized edges:
- `required` edges propagate `TotalOutage` / `Degraded` directly (AND semantics).
- `redundant` edges are dynamically partitioned by `redundancy_group` and per-environment `DEPLOYED_AS` sibling counts so `TotalOutage` occurs only when **every** path in a group fails, while partial group loss yields `Degraded` (OR semantics).
- `optional` edges cap propagation at `Degraded`.
- `DEPLOYED_AS` bridges propagate software failures **downward** (`app_version -> deployment`) and availability failures **upward** (`deployment -> app_version`) without bouncing across sibling environments.
- `on_failure` edges are excluded from normal impact propagation and activated in a separate post-convergence pass (`activated_failure_handlers`).

Expressing this multi-pass lattice in Apache AGE's openCypher subset would be brittle, opaque, and harder to verify than our deterministic, unit-tested Rust implementation.

### 3.2 Mixed Edge Polarity Normalizes Cleanly Once in Rust

Our domain model intentionally preserves natural human/authoring direction on edges ([`polarity.rs`](../../dependency-graph-container/src/graph/polarity.rs)):
- `SourceDependsOnTarget`: `READS`, `CALLS`, `RUNS_ON`, `STORED_IN`, `ROUTES_THROUGH`, etc.
- `TargetDependsOnSource`: `WRITES`, `EMITS`, `TRIGGERS`
- `DeploymentBridge`: `DEPLOYED_AS` (bidirectional with asymmetric failure-origin rules)

`GraphSnapshot::load` resolves polarity once when constructing `deps_of` and `dependents_of`. In Cypher, traversing mixed-polarity edges requires verbose multi-branch path expressions or duplicating reversed edges in storage.

### 3.3 Performance Favors In-Memory Rust at Enterprise Graph Scale

Enterprise architecture, software dependency, and data-lineage graphs typically contain **hundreds to tens of thousands** of nodes and edges — not hundreds of millions of social-network edges.
- Loading 10k–50k rows into a Rust `HashMap` adjacency structure takes a few milliseconds.
- [`rank_common_mode_risks`](../../dependency-graph-container/src/analysis/spof.rs) runs `evaluate_blast_radius` across **every candidate failure node** in a single MCP call. In Rust memory this executes with **zero per-candidate database round-trips**; executing *N* deep variable-length Cypher traversals in Apache AGE (compiled to relational joins) incurs far higher latency and planner overhead.

### 3.4 Relational Integrity & `sqlx` Ergonomics

- Our relational tables enforce domain invariants directly in PostgreSQL (`CHECK` constraints, `UNIQUE` keys, `ON DELETE CASCADE`), matching our fail-fast philosophy in [Backend Foundations](../architecture/backend-foundations.md).
- Apache AGE requires either storing data in schemaless `agtype` vertex/edge tables (losing native constraints and degrading `sqlx` ergonomics to untyped `SELECT * FROM cypher(...) AS (v agtype)` wrappers) or maintaining a fragile dual-write pipeline between relational tables and an AGE graph.

### 3.5 Zero Deployment & Portability Friction

Stock `postgres:16-alpine` works identically across [docker-compose/postgres.yaml](../../docker-compose/postgres.yaml), ephemeral Garden/Kubernetes test environments ([garden.yml](../../garden.yml)), and every managed PostgreSQL offering (RDS, Aurora, Cloud SQL, Azure Flexible Server, Neon, Supabase) without custom C extension builds.

---

## 4. Recommended Roadmap for Extending Query Complexity

Rather than adopting a PostgreSQL graph plugin, we can unlock much richer graph analytics cleanly on top of our existing architecture in three incremental steps:

```mermaid
flowchart TD
    PG[("PostgreSQL 16\n(Canonical Source of Truth)")]
    Cache["Revision-Keyed GraphSnapshot Cache\n(Arc, invalidated on write / revision bump)"]
    PGProj["petgraph::DiGraph Projection\n(Built from normalized GraphSnapshot)"]

    subgraph Current["Existing Custom Rust Engines"]
        E1["Lineage & Feedback Loops"]
        E2["AND/OR Blast Radius Lattice"]
        E3["SPOF & Common-Mode Risk"]
        E4["Environment Coupling"]
    end

    subgraph Next["New High-Complexity Analyses (petgraph)"]
        N1["Dominator Trees\n(Mandatory Choke Points)"]
        N2["Articulation Points & Bridges\n(Structural Cut Vertices)"]
        N3["Min-Cut / k-Failure Resilience\n(Dual-Failure & Quorum Gaps)"]
        N4["Tarjan SCCs\n(Circular Dependency Clusters)"]
        N5["Centrality & Weighted Critical Paths\n(Hidden Hubs & Latency/SLA Rollups)"]
    end

    PG -->|"Load on miss"| Cache
    Cache --> Current
    Cache --> PGProj --> Next
```

### 4.1 Project `GraphSnapshot` into `petgraph` (In-Memory Rust)

Adding the `petgraph` crate over [`GraphSnapshot`](../../dependency-graph-container/src/analysis/graph_view.rs) requires **zero database migrations or Postgres extensions** while enabling battle-tested graph theory algorithms:

| New Analysis Capability | Underlying Algorithm (`petgraph` / Rust) | Product Value for Dependency & Risk Analysis |
| :--- | :--- | :--- |
| **Mandatory Choke Points** | Lengauer–Tarjan **Dominator Tree** (`petgraph::algo::dominators::simple_fast`) | Identifies nodes that *every* path from an application or report must traverse — distinguishing true choke points from merely shared nodes. |
| **Structural Cut Vertices & Bridges** | Undirected / directed **Articulation Points & Bridges** | Pinpoints single nodes or links whose removal disconnects operational subgraphs, even before running full simulation. |
| **`k`-Failure / Min-Cut Resilience** | **Minimum Vertex/Edge Cut** (max-flow / Edmonds–Karp or Dinic over `GraphSnapshot`) | Answers *"what is the smallest combination of 2 or 3 failures (e.g., failing both sides of a redundant pair) that takes down `app:billing-api`?"* — extending single-node SPOF ranking to N-1 / N-2 fault-tolerance verification. |
| **Circular Dependency Clustering** | **Tarjan Strongly Connected Components** (`petgraph::algo::tarjan_scc`) | Groups complex overlapping feedback loops into canonical strongly connected clusters rather than enumerating individual cycle paths. |
| **Hidden Blast Hubs (Centrality)** | **Betweenness / Eigenvector / PageRank Centrality** | Surfaces indirect "bottleneck" infrastructure, data platforms, or libraries that sit on a disproportionate fraction of critical cross-domain paths. |
| **Weighted Critical Paths** | **Dijkstra / Bellman–Ford / DAG Longest Path** | Supports SLA latency budgets, RTO/RPO recovery-time accumulation, or cost/weight rollups using edge/node `metadata` attributes. |

### 4.2 Revision-Keyed `Arc<GraphSnapshot>` Caching

Currently every analysis MCP call executes `GraphSnapshot::load(pool)`. While fast for small-to-medium graphs, adding a lightweight `Arc<GraphSnapshot>` cache in `AppState` (invalidated whenever a write/delete/import mutates `graph_nodes` or `graph_edges`, or keyed on a monotonic PostgreSQL revision sequence / `LISTEN` + `NOTIFY` for multi-replica deployments) keeps repeated analyses sub-millisecond up through 100k+ edges.

### 4.3 Keep Targeted SQL (and Watch SQL/PGQ in PG 20+)

- Continue using PostgreSQL directly for filtered node/edge queries, aggregations (`mcp/resources.rs`), and simple single-relation `WITH RECURSIVE` lookups (`software.rs`).
- Re-evaluate native SQL/PGQ only once PostgreSQL 20+ ships with variable-length path support and only as syntactic sugar for simple SQL reads — not as a replacement for Rust domain analysis.

---

## 5. When to Re-Evaluate This Decision

```mermaid
flowchart TD
    Start["Future Scaling or Product Requirement"] --> Q1{"Do users / AI agents need\narbitrary ad-hoc Cypher\npattern queries as a feature?"}
    Q1 -->|Yes| A1["Evaluate Apache AGE\n(if staying single-DB)\nor Native Graph DB"]
    Q1 -->|No| Q2{"Does the active graph exceed\n~500k–1M edges or strain\nservice RAM / load latency?"}
    Q2 -->|No| Keep["Keep Current Pattern:\nPostgres + Cached GraphSnapshot + petgraph"]
    Q2 -->|Yes| Q3{"Can queries be scoped\nto bounded subgraphs\n(e.g. by domain / env)?"}
    Q3 -->|Yes| Scoped["Load Scoped Subgraphs\ninto Rust GraphSnapshot\n(via Postgres indexes / CTEs)"]
    Q3 -->|No| Native["Evaluate Native Graph DB\n(Memgraph / Neo4j)\nfor index-free adjacency"]
```

### Summary of Re-Evaluation Triggers
1. **Ad-hoc Cypher as a Product Feature:** If end-users or AI agents need to submit arbitrary declarative graph pattern queries directly via an MCP tool (`run_cypher_query`), Apache AGE (or a dedicated graph engine) becomes justified — though note that raw Cypher still bypasses our polarity normalization and redundancy-lattice rules unless modeled explicitly.
2. **Scale Beyond In-Memory Budgets (~500k–1M+ edges):** If graphs grow too large to hold a full `GraphSnapshot` in Rust memory, first prefer **domain/environment-scoped subgraph loading** from PostgreSQL; if full-graph deep traversals at multi-million-edge scale are required, a **native graph database** (with true index-free adjacency) is preferable to Apache AGE.
