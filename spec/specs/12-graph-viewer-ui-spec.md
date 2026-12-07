# Spec 12: Standalone Interactive Graph Viewer UI (`ui/`)

- **Status**: `complete`
- **Derived From**: [PRD: Standalone Interactive Graph Viewer UI](../prds/graph-viewer-ui-prd.md)
- **Depends On**: [11. Reference Production Scenario, Structured Snapshot I/O, Prompt Pack Generator & Two-Layer Validator](./11-scenario-snapshot-io-and-validation-spec.md)

---

## 1. Objective & Architecture

Build a standalone, read-only, static-buildable Svelte + Vite + TypeScript web application under `ui/` that visualizes the live dependency graph from `GET /api/dependency-graph/v1/snapshot?format=json`.

Zero changes are made to the Rust backend (`dependency-graph-container/`), Docker image, or Helm chart. Both `vite dev` and `vite preview` proxy `/api` to `http://127.0.0.1:8080` (overridable via `API_TARGET` env var at launch), keeping all browser requests same-origin and avoiding CORS completely.

```mermaid
flowchart LR
    Browser["Browser (http://localhost:5173)"] --> Vite["Vite Dev / Preview Server (:5173)"]
    Vite -->|Static Svelte bundle| Browser
    Vite -->|"/api/* -> API_TARGET (default http://127.0.0.1:8080)"| Rust["Rust Axum Backend (:8080)"]
```

---

## 2. Module Layout (`ui/`)

```text
ui/
├── package.json
├── tsconfig.json
├── vite.config.ts
├── vitest.config.ts
├── index.html
└── src/
    ├── main.ts
    ├── app.css
    ├── App.svelte
    ├── lib/
    │   ├── types.ts          # CanonicalSnapshot, SnapshotNode, SnapshotEdge, Filter & Layout types
    │   ├── api.ts            # Strict runtime snapshot parser + fetchSnapshot()
    │   ├── api.test.ts       # Unit tests for snapshot parsing & HTTP error handling
    │   ├── graph.ts          # Facet extraction, filtering, search, Cytoscape mapping, neighbor lookup
    │   └── graph.test.ts     # Unit tests for filtering, cycles, facets, element mapping, neighbors
    └── components/
        ├── Toolbar.svelte        # Layout toggle, search + jump, zoom/fit controls, refresh & status
        ├── FilterSidebar.svelte  # Layer, environment, and domain filter toggles + reset
        ├── GraphCanvas.svelte    # Cytoscape.js canvas (dagre hierarchical + cose force layouts)
        ├── InspectorPanel.svelte # Node & edge detail inspector with clickable neighbor navigation
        └── StatusOverlay.svelte  # Loading, error/retry, empty graph, and zero-filter-matches states
```

---

## 3. Data Contract (`GET /api/dependency-graph/v1/snapshot?format=json`)

The UI consumes the exact `CanonicalSnapshot` schema produced by `dependency-graph-container/src/scenario/model.rs`:

```ts
export interface SnapshotNode {
  canonical_key: string;
  layer: string;
  node_kind: string;
  name: string;
  domain: string | null;
  version: string | null;
  ecosystem: string | null;
  environment: string | null;
  metadata: Record<string, unknown>;
}

export interface SnapshotEdge {
  source_key: string;
  target_key: string;
  relation: string;
  criticality: string;
  redundancy: string | null;
  redundancy_group: string | null;
  trigger_condition: string | null;
  dependency_scope: string | null;
  metadata: Record<string, unknown>;
}

export interface CanonicalSnapshot {
  format_version: number;
  nodes: SnapshotNode[];
  edges: SnapshotEdge[];
}
```

### Runtime Parsing Rules (`src/lib/api.ts`)
- `parseSnapshot(raw: unknown): CanonicalSnapshot` validates:
  - Top-level object with numeric `format_version`, array `nodes`, and array `edges`.
  - Every node has non-empty string `canonical_key`, `layer`, `node_kind`, `name`, optional string/null `domain`, `version`, `ecosystem`, `environment`, and object `metadata` (defaulting to `{}` only if omitted/null).
  - Every edge has non-empty string `source_key`, `target_key`, `relation`, `criticality`, optional string/null `redundancy`, `redundancy_group`, `trigger_condition`, `dependency_scope`, and object `metadata`.
  - Malformed responses throw a typed `SnapshotApiError` with kind `'parse' | 'http' | 'network'`.

---

## 4. Graph Filtering, Search & Layout Rules (`src/lib/graph.ts`)

1. **Facet Extraction (`extractFacets`)**:
   - Returns sorted unique `layers` (ordered with the 6 canonical layers `software`, `deployment`, `infrastructure`, `data`, `processing`, `event` first, followed alphabetically by any additional layers present in the snapshot), sorted unique `environments` (with a dedicated `__unscoped__` sentinel if any node has `environment === null`), and sorted unique `domains` (with `__unscoped__` if any node has `domain === null`).
2. **Client-Side Filtering (`filterSnapshot`)**:
   - A node is included iff:
     - `filters.layers` is empty OR `filters.layers.has(node.layer)`
     - `filters.environments` is empty OR `filters.environments.has(node.environment ?? UNSCOPED_VALUE)`
     - `filters.domains` is empty OR `filters.domains.has(node.domain ?? UNSCOPED_VALUE)`
   - An edge is included iff **both** `source_key` and `target_key` are in the included node set.
   - Text search (`searchNodes`) matches case-insensitively against `name`, `canonical_key`, `node_kind`, `layer`, `environment`, and `domain` on the currently visible nodes, returning ordered matches for quick focus/jump.
3. **Cytoscape Mapping (`toCytoscapeElements`)**:
   - Maps each visible `SnapshotNode` to a Cytoscape node (`id: canonical_key`, `label: name` with optional `@version` suffix, `layer`, `node_kind`, `color` per layer).
   - Maps each visible `SnapshotEdge` to a Cytoscape edge with a deterministic unique `id` (`${source_key}::${relation}::${target_key}::${idx}`), `source: source_key`, `target: target_key`, `label: relation`, and `criticality` styling (`required` solid, `optional` dashed, `redundant` teal/double-accent).
   - Handles cyclic graphs cleanly without throwing or infinite recursion.
4. **Layouts (`GraphCanvas.svelte`)**:
   - **`hierarchical` (default)**: `dagre` top-to-bottom (`TB`) layout with generous node/rank spacing and viewport fit.
   - **`force`**: `cose` spring-embedder layout with deterministic seed/animation off for fast, stable rendering and viewport fit.
5. **Neighbor Inspection (`getNeighborSummary`)**:
   - Given a `canonical_key` and the active snapshot, returns `{ incoming, outgoing }` lists pairing each incident `SnapshotEdge` with the connected `SnapshotNode` (if present).

---

## 5. Same-Origin Proxy & Launch Ergonomics

### `vite.config.ts`
- `API_TARGET` defaults to `http://127.0.0.1:8080`.
- Both `server.proxy['/api']` and `preview.proxy['/api']` forward to `API_TARGET` with `changeOrigin: true`.
- Default UI port: `5173` (overridable via Vite `--port`).

### `Makefile` Targets
- `ui-install`: Install Node dependencies in `ui/`.
- `ui` / `ui-dev`: Launch Vite dev server with HMR and same-origin proxy.
- `ui-build`: Build static production bundle into `ui/dist/`.
- `ui-preview`: Build static bundle and serve via `vite preview` with same-origin proxy.
- `ui-test`: Run TypeScript check (`svelte-check` / `tsc`) and Vitest unit test suite.

---

## 6. Test Strategy (Strict TDD)

### Unit Tests (`ui/src/lib/*.test.ts`, run via `make ui-test`)
1. **`api.test.ts`**:
   - Valid `CanonicalSnapshot` parses with 100% fidelity (all node/edge fields and metadata preserved).
   - Empty snapshot (`nodes: [], edges: []`) parses cleanly.
   - Malformed JSON / missing required fields / wrong types throw `SnapshotApiError` with `kind === 'parse'`.
   - Non-2xx HTTP status throws `SnapshotApiError` with `kind === 'http'` and status code.
   - Network rejection throws `SnapshotApiError` with `kind === 'network'`.
2. **`graph.test.ts`**:
   - `extractFacets` orders canonical 6 layers first, includes unknown layers without dropping them, and tracks unscoped (`null`) environments/domains.
   - `filterSnapshot` filters by layer, environment (including unscoped), and domain; drops dangling edges whenever either endpoint is filtered out.
   - `searchNodes` matches case-insensitively across `name`, `canonical_key`, `node_kind`, `environment`, and `domain`.
   - `toCytoscapeElements` preserves 100% of nodes and edges, handles multi-edges and cyclic graphs (`A -> B -> A`) without error.
   - `getNeighborSummary` returns accurate incoming and outgoing edges with resolved neighbor nodes.

### Build & Regression Verification Gate
- `make ui-test`: All Vitest unit tests pass + TypeScript typecheck passes cleanly.
- `make ui-build`: Static bundle builds cleanly into `ui/dist/` with zero errors.
- `make test`: Rust backend unit tests still pass with zero modifications to backend code.
