# Spec 13: UI Pull Request CI Validation (`ci.yml` & `skip-merge-queue.yml`)

- **Status**: `complete`
- **Source Architecture**: [CI/CD, Multi-Arch Docker Publish & Ephemeral K8s Integration Testing](../architecture/ci-cd-container-integration.md)
- **Related Specs**: [Spec 06 — CI/CD, Container & Robot Integration](./06-ci-cd-container-and-robot-integration-spec.md), [Spec 12 — Standalone Interactive Graph Viewer UI](./12-graph-viewer-ui-spec.md)

---

## 1. Objective

Add a fast, path-filtered Pull Request CI job (`Build & Test UI`) to `.github/workflows/ci.yml` (and a matching merge-queue stub in `.github/workflows/skip-merge-queue.yml`) so every PR touching `ui/**`, `Makefile`, or `.github/workflows/ci.yml` automatically validates that the Svelte + TypeScript UI installs cleanly, passes unit tests and `svelte-check`, and compiles a production Vite bundle.

---

## 2. Workflow Changes

### 2.1 `.github/workflows/ci.yml`
1. **`detect-changes` job**:
   - Export an additional output: `ui: ${{ steps.filter.outputs.ui }}`.
   - Add a `ui` filter under `dorny/paths-filter@v3`:
     - `ui/**`
     - `Makefile`
     - `.github/workflows/ci.yml`
2. **`ui-test` job (`name: Build & Test UI`)**:
   - `needs: detect-changes`
   - `if: needs.detect-changes.outputs.ui == 'true'`
   - `runs-on: ubuntu-latest`
   - `defaults.run.working-directory: ui`
   - Steps:
     1. `actions/checkout@v4`
     2. `actions/setup-node@v4` with `node-version: 22`, `cache: 'npm'`, `cache-dependency-path: ui/package-lock.json`
     3. `npm ci` (Install UI dependencies cleanly from lockfile)
     4. `npm test` (Run Vitest unit tests and `svelte-check --tsconfig ./tsconfig.json`)
     5. `npm run build` (Build static production bundle via `vite build` and verify `dist/index.html` exists)

### 2.2 `.github/workflows/skip-merge-queue.yml`
- Add matching `ui-test` (`name: Build & Test UI`) job stub so merge queue checks align with PR validation checks.

### 2.3 `AGENTS.md`
- Update Phase 3 bullet 5 ("Pull Request Validation Checks") to list `Build & Test UI` alongside `Backend Build & Test` and `Helm Chart Lint`.

---

## 3. Verification Strategy

1. **Workflow YAML Validation**: Parse `.github/workflows/ci.yml` and `.github/workflows/skip-merge-queue.yml` to confirm valid YAML syntax and matching job names (`Build & Test UI`).
2. **Local CI Command Parity**: Run `cd ui && npm ci && npm test && npm run build` (or `make ui-test && make ui-build`) and verify `ui/dist/index.html` is produced with exit code 0.
3. **GitHub Actions PR Check**: Confirm the `Build & Test UI` check triggers and passes on the PR touching `.github/workflows/ci.yml`.
