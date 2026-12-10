# Spec 14: Robot Framework Tag Filtering & Graph Viewer UI E2E Suite (`robotframework-browser`)

- **Status**: `draft`
- **Source Architecture**: [Unified Robot Framework Testing](../architecture/robot-testing-and-llm-eval.md), [CI/CD, Multi-Arch Docker Publish & Ephemeral K8s Integration Testing](../architecture/ci-cd-container-integration.md)
- **Related PRDs / Specs**: [Standalone Interactive Graph Viewer UI PRD](../prds/graph-viewer-ui-prd.md), [Spec 06 — CI/CD, Container & Robot Integration](./06-ci-cd-container-and-robot-integration-spec.md), [Spec 12 — Standalone Interactive Graph Viewer UI](./12-graph-viewer-ui-spec.md), [Spec 13 — UI Pull Request CI Validation](./13-ui-ci-pr-validation-spec.md)

---

## 1. Objective

1. Establish explicit Robot Framework tag filtering across all existing API integration suites (`api`, `ci`) so CI/K8s and default local runs remain 100% deterministic and lightweight.
2. Add isolated `robotframework-browser` (Playwright engine under native Robot keywords) support and a deterministic UI E2E test suite (`08_ui_graph_viewer.robot`, tagged `ui`) verifying the standalone Svelte Graph Viewer (`ui/`) against a live backend seeded via `DependencyGraphApiLibrary`.

---

## 2. Tag Taxonomy & Runner Filtering

### 2.1 Existing API Suites (`integration-tests/tests/01_*.robot` – `07_*.robot`)
Add `Test Tags    api    ci` under `*** Settings ***` in each of the 7 existing backend suites:
- `01_health_and_foundation.robot`
- `02_mcp_protocol_and_hello.robot`
- `03_crates_and_common_mode_analysis.robot`
- `04_enterprise_data_enrichment_and_events.robot`
- `05_mcp_prompts_and_resources.robot`
- `06_edge_curation_and_env_isolation.robot`
- `07_scenario_snapshot_and_validation.robot`

### 2.2 In-Cluster K8s Runner (`integration-tests/run-tests.sh`)
- Update the `robot` invocation to enforce deterministic CI-only execution:
  ```bash
  robot --outputdir /reports --loglevel INFO --include ci --exclude llm --exclude ui /tests/tests
  ```
- Keeps `integration-tests/requirements.txt` strictly pure-Python (`robotframework`, `robotframework-requests`, `requests`) for `python:3.12-slim` pods.

### 2.3 Local Runner (`integration-tests/run-tests-local.sh`)
Support profile-based virtualenv isolation and tag filtering via environment variables / arguments:
- `ROBOT_PROFILE` (default: `api`):
  - `api`: uses `integration-tests/.venv` + `requirements.txt`, defaults to `--exclude llm --exclude ui` when no explicit `--include` is provided in `ROBOT_ARGS`.
  - `ui`: uses `integration-tests/.venv-ui` + `requirements-ui.txt`, runs `rfbrowser init chromium` once (marker file `.venv-ui/.rfbrowser-chromium-initialized`), defaults to `--include ui`.
  - `llm`: reserved for Spec 15 (`integration-tests/.venv-llm` + `requirements-llm.txt`, defaults to `--include llm`).
- `ROBOT_ARGS`: optional extra Robot CLI flags forwarded verbatim (e.g., `--variable HEADLESS:false`, `--test "..."`, `--include ...`).
- `UI_BASE_URL`: default `http://127.0.0.1:4173` (matches `make ui-preview`, overridable for `make ui-dev` on `:5173`).

### 2.4 Isolated UI Requirements (`integration-tests/requirements-ui.txt`)
```text
-r requirements.txt
robotframework-browser==19.12.2
```
*(Exact pinned `19.x` version verified during TDD implementation against Node 22 and Python 3.12.)*

### 2.5 Root `Makefile` Targets
- `test-robot` / `robot-test`: runs `ROBOT_PROFILE=api ./integration-tests/run-tests-local.sh` (deterministic API/CI suites only).
- `test-robot-ui`: runs `ROBOT_PROFILE=ui UI_BASE_URL=$(UI_BASE_URL) ./integration-tests/run-tests-local.sh` (default `UI_BASE_URL ?= http://127.0.0.1:4173`).

---

## 3. UI `data-testid` Selector Contract (`ui/src/components/`)

Add stable, non-visual `data-testid` attributes to existing Svelte components (preserving all existing markup, styling, and unit tests):

| Component | `data-testid` Attributes |
| :--- | :--- |
| `ui/src/components/Toolbar.svelte` | `toolbar-stats`, `toolbar-search-input`, `toolbar-search-dropdown`, `toolbar-search-item`, `layout-hierarchical-btn`, `layout-force-btn`, `zoom-in-btn`, `zoom-out-btn`, `zoom-fit-btn`, `refresh-btn`, `sidebar-toggle-btn` |
| `ui/src/components/FilterSidebar.svelte` | `filter-sidebar`, `filter-reset-btn`, `filter-layer-{layer}`, `filter-env-{env}`, `filter-domain-{domain}` |
| `ui/src/components/GraphCanvas.svelte` | `graph-canvas` |
| `ui/src/components/InspectorPanel.svelte` | `inspector-panel`, `inspector-title`, `inspector-canonical-key`, `inspector-close-btn`, `inspector-outgoing-btn`, `inspector-incoming-btn` |
| `ui/src/components/StatusOverlay.svelte` | `status-empty`, `status-no-matches`, `status-error`, `status-reset-filters-btn`, `status-retry-btn` |

---

## 4. Robot UI E2E Suite (`integration-tests/tests/08_ui_graph_viewer.robot`)

- **Settings**:
  - `Test Tags    ui`
  - `Library    Browser`
  - `Library    OperatingSystem`
  - `Library    DependencyGraphApiLibrary`
  - Variables: `${UI_BASE_URL}` (from `%{UI_BASE_URL=http://127.0.0.1:4173}`), `${HEADLESS}` (default `${True}`).
  - Suite Setup / Teardown manages headless Chromium browser lifecycle and cleans up seeded graph state via `Snapshot Import` (empty snapshot).

### Test Cases
1. **`Empty Graph State Renders And Live Refresh Loads Seeded Scenario`**:
   - Seed empty graph via `Snapshot Import` (`{"format_version": 1, "nodes": [], "edges": []}`, `replace=${True}`).
   - Open `${UI_BASE_URL}` in Chromium (`New Page`).
   - Assert `[data-testid="status-empty"]` is visible and `[data-testid="toolbar-stats"]` reports `0/0 nodes`.
   - Seed `examples/acme-finops/environment.yaml` via `Snapshot Import` (`replace=${True}`).
   - Click `[data-testid="refresh-btn"]`.
   - Assert `[data-testid="status-empty"]` becomes hidden, `[data-testid="graph-canvas"] canvas` is visible, and `[data-testid="toolbar-stats"]` shows `>= 30` nodes and `>= 35` edges.
2. **`Layer And Environment Filters Update Visible Counts And Recover From Zero Matches`**:
   - With Acme FinOps seeded, verify `[data-testid="filter-sidebar"]` is visible.
   - Click `[data-testid="filter-layer-software"]` and verify visible node count drops strictly below total node count.
   - Toggle `[data-testid="filter-env-dev"]` and verify visible counts update accordingly.
   - Apply a mutually exclusive filter combination (e.g., `filter-layer-data` + `filter-env-dev` if zero, or `filter-layer-events` + `filter-env-dev`) to trigger `[data-testid="status-no-matches"]`.
   - Click `[data-testid="status-reset-filters-btn"]` and verify full node/edge counts are restored and overlay disappears.
3. **`Layout Switching And Zoom Controls Work Without Console Errors`**:
   - Click `[data-testid="layout-force-btn"]` and assert active state (`active` class).
   - Click `[data-testid="layout-hierarchical-btn"]` and assert active state returns.
   - Click `[data-testid="zoom-in-btn"]`, `[data-testid="zoom-out-btn"]`, `[data-testid="zoom-fit-btn"]`.
   - Toggle `[data-testid="sidebar-toggle-btn"]` off and back on, verifying `[data-testid="filter-sidebar"]` visibility toggles cleanly.
4. **`Search Focuses Node Opens Inspector And Navigates To Connected Neighbor`**:
   - Fill `[data-testid="toolbar-search-input"]` with `billing-api`.
   - Wait for `[data-testid="toolbar-search-dropdown"]` and click the matching `[data-testid="toolbar-search-item"]` for `app:billing-api`.
   - Assert `[data-testid="inspector-panel"]` becomes visible and `[data-testid="inspector-canonical-key"]` equals `app:billing-api`.
   - Click the first `[data-testid="inspector-outgoing-btn"]` or `[data-testid="inspector-incoming-btn"]` and assert `[data-testid="inspector-canonical-key"]` changes to the neighbor's key.
   - Click `[data-testid="inspector-close-btn"]` and assert `[data-testid="inspector-panel"]` is hidden.

---

## 5. TDD & Verification Strategy

1. **Tag Isolation Verification (Dry-Run)**:
   - Run `robot --dryrun --include ci --exclude llm --exclude ui integration-tests/tests` → confirms only suites `01`–`07` are selected (0 `ui` tests).
   - Run `robot --dryrun --include ui integration-tests/tests` → confirms only `08_ui_graph_viewer.robot` is selected.
2. **UI Unit & Build Regression Gate**:
   - Run `make ui-test` and `make ui-build` to confirm zero regressions to Vitest tests, Svelte/TypeScript types, or production bundle output.
3. **Backend & API Robot Regression Gate**:
   - Run `make test` and `make test-robot` (against running backend + PostgreSQL) and confirm all existing unit and API Robot tests pass cleanly with zero `ui` tests triggered.
4. **Live UI Robot E2E Verification**:
   - Start backend + `make ui-preview` (serving built bundle on `:4173` proxying `/api` to `:8080`).
   - Run `make test-robot-ui` and verify all 4 UI E2E tests pass in headless Chromium with clean `integration-tests/reports/log.html`.
