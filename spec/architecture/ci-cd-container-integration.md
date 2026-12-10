# CI/CD, Multi-Arch Docker Publish & Ephemeral K8s Integration Testing

## Overview
This document defines the Continuous Integration (CI), Multi-Architecture Container Publishing (`docker-publish`), Helm Chart OCI Packaging, and Ephemeral Kubernetes Integration Testing (`integration-test`) architecture for **Dependency Graph MCP**, modeled directly on [`PolecatWorks/Graphrag`](https://github.com/PolecatWorks/Graphrag).

Every code, chart, or integration test change is automatically validated via path-filtered PR checks, packaged into content-SHA-addressed multi-arch (`linux/amd64` + `linux/arm64`) OCI images using `cargo-chef`, deployed into isolated per-PR Kubernetes namespaces via **Garden** and **Helm**, verified end-to-end by **Robot Framework** suites with HTML reports published to GitHub Pages, and rolled out to the dev cluster on merge to `main`.

---

## End-to-End CI/CD & Integration Pipeline Architecture

```mermaid
flowchart TD
    subgraph Triggers["GitHub Event Triggers"]
        PR["pull_request -> main"]
        MG["merge_group -> main"]
        PushMain["push -> refs/heads/main"]
        Cron["schedule (Daily 00:00 UTC)"]
    end

    subgraph PRValidation["Fast PR Validation (.github/workflows/)"]
        CI["ci.yml\n(dorny/paths-filter -> Backend + UI Build & Test)"]
        HelmPR["helm-ci-pr.yaml\n(helm lint charts/dependency-graph-mcp)"]
        SkipMQ["skip-merge-queue.yml\n(Fast status stubs on merge_group)"]
    end

    subgraph DockerPipeline["Multi-Arch Container Pipeline (docker-publish.yml)"]
        CheckSHA["check-image\nCompute Git Content SHA & Inspect GHCR"]
        BuildMatrix["build (Matrix: linux/amd64 + linux/arm64)\ncargo-chef + Buildx Registry Cache -> Push by Digest"]
        MergeManifest["merge\ndocker buildx imagetools create (sha-<CONTENT_SHA>)"]
        RetagMain["retag (on push to main)\nRetag existing sha-<CONTENT_SHA> -> :main & :latest"]
        RolloutDev["rollout-dev (polecatworks-runner)\nkubectl rollout restart deployment/dependency-graph-mcp -n dependency-graph-dev"]
    end

    subgraph K8sIntegration["Ephemeral K8s Integration Testing (integration-test.yaml)"]
        WaitImage["Wait for ghcr.io/polecatworks/dependency-graph-mcp:sha-<CONTENT_SHA>"]
        GardenDeploy["garden test --env pr (Namespace: dependency-graph-mcp-pr-<PR>)\nDeploy postgres-test + Helm chart + robot-test-runner"]
        RunRobot["integration-tests/run-tests.sh\nPod IP Discovery (:8079 HaMS) + Robot Suites"]
        PublishPages["Publish HTML Reports to gh-pages (pr/<PR>/log.html)\n& Comment Report Link on PR"]
        TeardownNS["Teardown Ephemeral Namespace\ngarden cleanup namespace + kubectl delete ns"]
    end

    subgraph HelmAndRetention["Helm OCI & Package Retention"]
        HelmMain["helm-ci-main.yaml\nPush OCI Chart to ghcr.io/polecatworks/dependency-graph-mcp/helm"]
        Cleanup["cleanup-dev-packages.yml\nsnok/container-retention-policy (2-week cutoff)"]
    end

    PR --> CI
    PR --> HelmPR
    MG --> SkipMQ

    MG --> CheckSHA
    PushMain --> CheckSHA
    CheckSHA -->|"Image Missing"| BuildMatrix
    BuildMatrix --> MergeManifest
    CheckSHA -->|"Image Exists on push to main"| RetagMain
    MergeManifest -->|"on push to main"| RolloutDev
    RetagMain --> RolloutDev

    MG --> WaitImage
    WaitImage --> GardenDeploy
    GardenDeploy --> RunRobot
    RunRobot --> PublishPages
    PublishPages --> TeardownNS

    PushMain --> HelmMain
    Cron --> Cleanup
```

---

## Core Components & Standards

### 1. Multi-Stage `cargo-chef` Container Build (`dependency-graph-container/Dockerfile`)
- **Builder Base (`lukemathwalker/cargo-chef:latest-rust-1-bookworm`)**:
  - `chef` stage: Base toolchain environment.
  - `planner` stage: Runs `cargo chef prepare --recipe-path recipe.json`.
  - `buildcache` / `buildcacherelease` stages: Pre-compiles release dependencies (`cargo chef cook --release --recipe-path recipe.json`) for deterministic layer caching.
  - `build` stage: Copies source tree, builds release binary (`cargo build --release`), and verifies binary execution (`--help`).
- **Runtime Image (`debian:bookworm-slim`)**:
  - Installs minimal runtime libraries (`libssl3`, `ca-certificates`).
  - Copies compiled binary (`/usr/local/bin/app`), `/app/migrations`, and `/app/config.yaml`.
  - Exposes ports `8080` (Axum API & MCP HTTP JSON-RPC 2.0) and `8079` (HaMS health & Prometheus metrics).

### 2. Kubernetes Helm Chart (`charts/dependency-graph-mcp/`)
```text
charts/dependency-graph-mcp/
├── Chart.yaml                  # Chart metadata (name: dependency-graph-mcp, version: 0.1.0)
├── values.yaml                 # Default image, service, virtualService, resources & config
├── configs/
│   └── config.yaml             # Mounted ConfigMap template (api_prefix: "/api/dependency-graph/v1")
└── templates/
    ├── _helpers.tpl            # Labels, names & config checksum annotations
    ├── configmap.yaml          # ConfigMap mounted into container
    ├── deployment.yaml         # Deployment with HaMS liveness/readiness probes on :8079
    ├── service.yaml            # ClusterIP Service exposing port 80 (-> 8080) and hamsPort 8079
    └── virtualservice.yaml     # Optional zero-rewrite Istio VirtualService matching apiPrefix
```
- **HaMS Health Probes**: Liveness `HTTP GET /hams/alive` and Readiness `HTTP GET /hams/ready` on port `hams` (`8079`).
- **Zero-Rewrite Istio `VirtualService`**: Gated by `.Values.virtualService.enabled` (default `false`), routing `uri.prefix: /api/dependency-graph/v1` directly to the Kubernetes `Service` without path rewrites.

### 3. Pull Request CI (`ci.yml`) & Merge Queue Stubs (`skip-merge-queue.yml`)
- **`.github/workflows/ci.yml` (`on: pull_request`)**:
  - Uses `dorny/paths-filter@v3` with two parallel path filters:
    - `backend` (`dependency-graph-container/**`, `Makefile`, `.github/workflows/ci.yml`)
    - `ui` (`ui/**`, `Makefile`, `.github/workflows/ci.yml`)
  - **`Build & Test Backend`** (`backend-test`): Spins up a `postgres:16` service container with `pg_isready` health checks, configures `dtolnay/rust-toolchain@stable` and `Swatinem/rust-cache@v2`, and executes:
    1. `cargo check --manifest-path dependency-graph-container/Cargo.toml`
    2. `cargo test --manifest-path dependency-graph-container/Cargo.toml -- --test-threads=1`
    3. `cargo build --manifest-path dependency-graph-container/Cargo.toml`
    4. `./dependency-graph-container/target/debug/app version` (verifying the compiled binary runs and outputs its version via the `version` subcommand).
  - **`Build & Test UI`** (`ui-test`): Configures `actions/setup-node@v4` (Node 22 with `cache: 'npm'` and `cache-dependency-path: ui/package-lock.json`) and executes in `ui/`:
    1. `npm ci` (clean deterministic lockfile install)
    2. `npm test` (`vitest run && npm run check` — unit tests + `svelte-check` TypeScript diagnostics)
    3. `npm run build` (`vite build` — verifies static production bundle compiles cleanly)
- **`.github/workflows/skip-merge-queue.yml` (`on: merge_group`)** *(when merge queue is enabled)*: Emits fast passing status checks for PR-level checks (`Build & Test Backend`, `Build & Test UI`, `Helm Chart Lint`) already validated prior to entering the merge queue.

### 4. Multi-Arch Docker Publish (`docker-publish.yml`) & Package Retention (`cleanup-dev-packages.yml`)
- Computes `CONTENT_SHA` via `git log -1 --format=%H -- dependency-graph-container/ .github/workflows/docker-publish.yml`.
- Inspects GHCR for `ghcr.io/polecatworks/dependency-graph-mcp:sha-${CONTENT_SHA}`:
  - If absent: builds `linux/amd64` (`ubuntu-24.04`) and `linux/arm64` (`ubuntu-24.04-arm`) in parallel, pushes platform digests + registry cache (`:buildcache-linux-amd64`, `:buildcache-linux-arm64`), and merges the manifest list via `docker buildx imagetools create`.
  - If already present on `push` to `main`: retags `:sha-${CONTENT_SHA}` to `:main` and `:latest` with zero rebuild.
- Triggers `kubectl rollout restart` in `dependency-graph-dev` on `main` pushes via `polecatworks-runner`.
- `cleanup-dev-packages.yml` runs daily at `00:00 UTC` via `snok/container-retention-policy` with a 2-week cutoff, preserving `main`, `latest`, and semver tags.

### 5. Ephemeral K8s Integration Testing (`integration-test.yaml` & `garden.yml`)
- **Garden Environments (`garden.yml`)**:
  - `local` (`dependency-graph-mcp-${USER}`) and `pr` (`dependency-graph-mcp-pr-${PR_NUMBER}`).
  - Deploys `ghcr-external-secret`, ephemeral `postgres-test` (`postgres:16` / `postgres:18`), the `charts/dependency-graph-mcp` Helm release, and `robot-test-runner`.
- **In-Cluster Robot Runner (`integration-tests/run-tests.sh`)**:
  - Installs pure-Python Robot dependencies (`robotframework`, `robotframework-requests`, `requests`) — avoiding packages requiring C/C++ compilers.
  - Resolves the `dependency-graph-mcp` Pod IP for direct HaMS `:8079` probe & metrics checks (`HAMS_BE_URL=http://$BE_POD_IP:8079`, `BE_BASE_URL=http://dependency-graph-mcp:80`).
  - Copies suites and fixtures to the runner pod, runs deterministic CI-tagged `.robot` tests (`--include ci --exclude llm --exclude ui`; see [robot-testing-and-llm-eval.md](./robot-testing-and-llm-eval.md)), and retrieves HTML/XML reports.
- **Authoritative Reporting & Teardown**:
  - Standardizes on `actions/upload-artifact@v6` / `actions/download-artifact@v6` with `continue-on-error: true` on self-hosted runner uploads.
  - Publishes HTML reports to the `gh-pages` branch (`pr/${PR_NUMBER}/log.html`) and posts an idempotent PR comment with the report link.
  - Always cleans up the ephemeral namespace (`garden cleanup namespace --env pr` + `kubectl delete ns ... --ignore-not-found`).
