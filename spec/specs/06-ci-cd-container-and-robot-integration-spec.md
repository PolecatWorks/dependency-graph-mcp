# Spec 06: Containerization, Helm Chart, Garden, CI/CD & Robot Framework Integration Tests

**Status:** `complete`
**Derived From:**
* [CI/CD, Multi-Arch Docker Publish & Ephemeral K8s Integration Testing](../architecture/ci-cd-container-integration.md)
* [Backend Foundations](../architecture/backend-foundations.md)

## Objective
Implement the production container build (`dependency-graph-container/Dockerfile`), Kubernetes Helm chart (`charts/dependency-graph-mcp/`), Garden ephemeral environments (`garden.yml`), GitHub Actions CI/CD workflows (`.github/workflows/`), and Robot Framework end-to-end integration test suites (`integration-tests/`), matching the proven patterns of `PolecatWorks/Graphrag`.

---

## Detailed Requirements & Contracts

### 1. Multi-Stage `cargo-chef` Dockerfile (`dependency-graph-container/Dockerfile`)
- Builder base: `lukemathwalker/cargo-chef:latest-rust-1-bookworm` (`chef` → `planner` → `buildcache` → `buildcacherelease` → `build`).
- Verifies compiled binary with `RUN /app/target/release/app version`.
- Runtime base: `debian:bookworm-slim` installing only `libssl3` and `ca-certificates`.
- Copies `/usr/local/bin/app`, `/app/migrations`, and `/app/config.yaml`.
- `EXPOSE 8080 8079`, `ENTRYPOINT ["/usr/local/bin/app"]`, `CMD ["serve", "-c", "/app/config.yaml"]`.
- Includes `.dockerignore` excluding `target/`, `.git/`, and local artifacts.

### 2. Helm Chart (`charts/dependency-graph-mcp/`)
- `Chart.yaml`: `name: dependency-graph-mcp`, `version: 0.1.0`, `appVersion: "0.1.0"`.
- `values.yaml`: `image`, `service` (`port: 80`, `targetPort: 8080`, `hamsPort: 8079`), `virtualService` (`enabled: false`, `apiPrefix: "/api/dependency-graph/v1"`), `config`, `resources`.
- `configs/config.yaml` & `templates/configmap.yaml`: Renders `config.yaml` mounted at `/app/config.yaml` with checksum annotation in `deployment.yaml`.
- `templates/deployment.yaml`: Configures HaMS probes (`GET /hams/alive` and `GET /hams/ready` on port `hams` `8079`).
- `templates/service.yaml`: Exposes HTTP (`80 -> 8080`) and HaMS (`8079 -> 8079`).
- `templates/virtualservice.yaml`: Zero-rewrite Istio `VirtualService` gated by `.Values.virtualService.enabled`.

### 3. Garden Ephemeral Environments (`garden.yml` & `integration-tests/garden.yml`)
- Environments: `local` (`dependency-graph-mcp-${local.env.USER}`) and `pr` (`dependency-graph-mcp-pr-${var.pr-number}`).
- Deploys:
  - `ghcr-external-secret`
  - `postgres-test` (`postgres:16-alpine`)
  - `dependency-graph-mcp` (Helm chart wired to `postgres-test:5432`)
  - `robot-test-runner` (Python 3.12 runner pod)
- `integration-all` (`kind: Test`, `type: exec`) invoking `./integration-tests/run-tests.sh`.

### 4. GitHub Actions Workflows (`.github/workflows/`)
- `ci.yml` (`on: pull_request`): Path-filtered (`dorny/paths-filter@v3`) `Build & Test Backend` (`postgres:16` service container, `cargo check`, `cargo test -- --test-threads=1`, `cargo build`, and `./dependency-graph-container/target/debug/app version` smoke check).
- `skip-merge-queue.yml` (`on: merge_group`): Fast passing status stubs for PR-validated checks.
- `docker-publish.yml` (`on: merge_group`, `push` to `main`): Content-SHA-addressed multi-arch (`linux/amd64`, `linux/arm64`) Buildx builds pushed to `ghcr.io/polecatworks/dependency-graph-mcp`, zero-rebuild retagging to `:main`/`:latest`, and `kubectl rollout restart` in `dependency-graph-dev`.
- `helm-ci-pr.yaml` & `helm-ci-main.yaml`: PR chart lint and OCI push to `oci://ghcr.io/polecatworks/dependency-graph-mcp/helm`.
- `integration-test.yaml`: Ephemeral K8s Garden test execution, `actions/upload-artifact@v6` (`continue-on-error: true`), `gh-pages` HTML report publication, PR comment, and `if: always()` namespace teardown.
- `cleanup-dev-packages.yml`: Daily 2-week package retention policy.

### 5. Robot Framework Integration Test Harness (`integration-tests/`)
- `integration-tests/requirements.txt`: Pure-Python only (`robotframework`, `robotframework-requests`, `requests`).
- `integration-tests/lib/DependencyGraphApiLibrary.py`: Keywords for HaMS probes, `/hello`, and MCP JSON-RPC 2.0 (`Mcp Initialize`, `Mcp Notify Initialized`, `Mcp Ping`, `Mcp List Tools`, `Mcp Call Tool`).
- `integration-tests/run-tests-local.sh` (`make test-robot`): Targets `http://localhost:8080` and `http://localhost:8079`.
- `integration-tests/run-tests.sh` (in-cluster): Discovers pod IP for direct HaMS `:8079` verification and executes suites against `http://dependency-graph-mcp:80`.
- Test Suites (`integration-tests/tests/`):
  1. `01_health_and_foundation.robot`: HaMS `/hams/alive`, `/hams/ready`, `/hams/version`, `/hams/metrics`, and `GET /hello` + `GET /api/dependency-graph/v1/hello`.
  2. `02_mcp_protocol_and_hello.robot`: MCP handshake (`initialize`, `notifications/initialized`, `ping`, `tools/list`), `hello` tool (valid, trimmed, empty error), and JSON-RPC error codes (`-32600`, `-32601`, `-32602`).
  3. `03_crates_and_common_mode_analysis.robot`: End-to-end journey registering `dependency-graph-mcp` and a second Rust service with `crates.io` dependencies + deployment topologies (pods, hosts, clusters, zones, region, cloud, WAF, firewall, LB, DNS), running commonality, blast-radius, and SPOF analysis tools, and tearing down all fixtures cleanly.
  4. `04_enterprise_data_enrichment_and_events.robot`: End-to-end journey registering the Billing + Sales batch export, SFTP/object store, ingest+split stream, API-driven enrichment (required internal API + optional external API), AND-join, report, timed schedule, action-triggered events, and `on_failure` alert handler via `dataflow_register_pipeline`, bridging to apps/crates/infrastructure, verifying `analyze_lineage`, `analyze_blast_radius` (`total_outage` vs `degraded` + `activated_failure_handlers`), `analyze_common_mode_failures`, `analyze_spof_risks`, feedback-loop flagging, and clean teardown.

---

## Test Strategy (TDD)

### Verification Gate
1. `make helm-lint` passes with 0 errors/warnings.
2. `make build-docker` succeeds and `--help` verification passes inside the build.
3. `make test` passes all Rust unit and repository integration tests.
4. `make test-robot` passes all Robot Framework suites against the live local server with 0 leftover test records in PostgreSQL.
