.PHONY: help all dev watch dg-be-watch dg-be-dev dg-be-migrate dg-be-test dg-be-docker dg-be-docker-run \
        db-up db-down compose-db-up compose-db-down compose-db-clean \
        migrate test test-robot robot-test docker build-docker docker-run helm-lint \
        garden-up garden-test garden-down kill-ports \
        scenario-seed scenario-export scenario-prompts scenario-check scenario-check-behavioral \
        ui-install ui ui-dev ui-build ui-preview ui-test

CONFIG_FILE ?= dependency-graph-container/config.yaml
DATABASE_URL ?= postgres://postgres:mysecretpassword@localhost:5432/dependency_graph
API_BASE_URL ?= http://127.0.0.1:8080/api/dependency-graph/v1
SCENARIO_FILE ?= examples/acme-finops/environment.yaml
ASSERTIONS_FILE ?= examples/acme-finops/assertions.yaml
PROMPTS_OUTPUT ?= examples/acme-finops/PROMPTS.md

BACKEND_PORT ?= 8080
BACKEND_HEALTH_PORT ?= 8079
UI_API_TARGET ?= http://127.0.0.1:$(BACKEND_PORT)
ROBOT_REPORT_DIR ?= integration-tests/reports
GHCR_USER ?= bengreen
GHCR_TOKEN ?= $(shell gh auth token 2>/dev/null)

all: build-docker

help:
	@echo "Dependency Graph MCP Make Targets:"
	@echo "  help                     - Display this help message"
	@echo "  dev                      - Run Rust backend dev server (alias for dg-be-dev)"
	@echo "  dg-be-dev                - Run Rust backend dev server with port cleanup"
	@echo "  watch                    - Run Rust backend with cargo watch (alias for dg-be-watch)"
	@echo "  dg-be-watch              - Run Rust backend with cargo watch auto-recompilation"
	@echo "  db-up                    - Alias for compose-db-up (Start Postgres via Docker Compose)"
	@echo "  db-down                  - Alias for compose-db-down (Stop Postgres)"
	@echo "  compose-db-up            - Start Postgres container via docker-compose/postgres.yaml"
	@echo "  compose-db-down          - Stop Postgres container"
	@echo "  compose-db-clean         - Stop Postgres container and remove volumes"
	@echo "  migrate                  - Run database migrations (alias for dg-be-migrate)"
	@echo "  dg-be-migrate            - Run database migrations against PostgreSQL"
	@echo "  test                     - Run backend unit tests via cargo test (alias for dg-be-test)"
	@echo "  dg-be-test               - Run backend unit tests via cargo test"
	@echo "  docker                   - Build backend Docker image (alias for build-docker)"
	@echo "  build-docker             - Build backend Docker image (dependency-graph-mcp:latest)"
	@echo "  docker-run               - Run backend container locally"
	@echo "  dg-be-docker             - Alias for build-docker"
	@echo "  dg-be-docker-run         - Alias for docker-run"
	@echo "  test-robot               - Run Robot Framework integration tests"
	@echo "  robot-test               - Alias for test-robot"
	@echo "  helm-lint                - Lint Helm chart"
	@echo "  scenario-seed            - Import reference scenario YAML into running server (--replace)"
	@echo "  scenario-export          - Export live graph canonical snapshot as YAML"
	@echo "  scenario-prompts         - Generate multi-turn LLM Markdown prompt pack from scenario YAML"
	@echo "  scenario-check           - Run Layer 1 structural diff + Layer 2 behavioral assertions"
	@echo "  scenario-check-behavioral- Run Layer 2 behavioral assertions only (ideal for LLM evaluation)"
	@echo "  garden-up                - Deploy environment via Garden"
	@echo "  garden-test              - Run Garden integration tests"
	@echo "  garden-down              - Tear down Garden environment"
	@echo "  ui-install               - Install standalone Graph Viewer UI dependencies"
	@echo "  ui                       - Run standalone Graph Viewer UI dev server with API proxy (alias for ui-dev)"
	@echo "  ui-dev                   - Run standalone Graph Viewer UI dev server with API proxy"
	@echo "  ui-build                 - Build static production bundle for Graph Viewer UI"
	@echo "  ui-preview               - Build and serve static Graph Viewer UI locally with API proxy"
	@echo "  ui-test                  - Run Graph Viewer UI unit tests and TypeScript check"

kill-ports:
	@echo "Killing processes on ports $(BACKEND_PORT) and $(BACKEND_HEALTH_PORT)..."
	-@lsof -t -i:$(BACKEND_PORT) | xargs -r kill -9 2>/dev/null || true
	-@lsof -t -i:$(BACKEND_HEALTH_PORT) | xargs -r kill -9 2>/dev/null || true

dev: dg-be-dev
dg-be-dev: kill-ports
	cargo run --manifest-path dependency-graph-container/Cargo.toml -- serve -c $(CONFIG_FILE)

watch: dg-be-watch
dg-be-watch:
	-@lsof -t -i:$(BACKEND_PORT) | xargs -r kill -9 2>/dev/null || true
	-@lsof -t -i:$(BACKEND_HEALTH_PORT) | xargs -r kill -9 2>/dev/null || true
	cd dependency-graph-container && DEPGRAPH_BE__LOGGING__LEVEL=debug cargo watch -w src -w config.yaml -x "run -- serve -c config.yaml"

compose-db-up:
	docker compose -f docker-compose/postgres.yaml up -d --wait

compose-db-down:
	docker compose -f docker-compose/postgres.yaml down

compose-db-clean:
	docker compose -f docker-compose/postgres.yaml down -v

db-up: compose-db-up

db-down: compose-db-down

migrate: dg-be-migrate
dg-be-migrate:
	@if ! command -v sqlx >/dev/null 2>&1; then \
		echo "sqlx could not be found, installing..."; \
		cargo install sqlx-cli --no-default-features --features rustls,postgres; \
	fi
	sqlx database create --database-url $(DATABASE_URL)
	cd dependency-graph-container && sqlx migrate run --database-url $(DATABASE_URL)

lint:
	cd dependency-graph-container && cargo fmt --check && cargo clippy --all-targets -- -D warnings

test: dg-be-test
dg-be-test:
	cd dependency-graph-container && cargo test -- --test-threads=1

test-robot:
	./integration-tests/run-tests-local.sh

robot-test: test-robot

docker: build-docker
dg-be-docker: build-docker
build-docker:
	docker build -t dependency-graph-mcp:latest dependency-graph-container

docker-run:
	docker run -it --rm --name dependency-graph-mcp \
		-p $(BACKEND_PORT):8080 \
		-p $(BACKEND_HEALTH_PORT):8079 \
		dependency-graph-mcp:latest

dg-be-docker-run: docker-run

helm-lint:
	helm lint charts/dependency-graph-mcp

garden-up:
	@echo "Logging Helm into GHCR and running Garden deploy..."
	@echo "$${GHCR_TOKEN:-$(GHCR_TOKEN)}" | helm registry login ghcr.io -u "$${GHCR_USER:-$(GHCR_USER)}" --password-stdin 2>/dev/null || true
	GHCR_TOKEN="$${GHCR_TOKEN:-$(GHCR_TOKEN)}" GHCR_USER="$${GHCR_USER:-$(GHCR_USER)}" garden deploy --env local

garden-test: garden-up
	@echo "Running Garden tests..."
	GHCR_TOKEN="$${GHCR_TOKEN:-$(GHCR_TOKEN)}" GHCR_USER="$${GHCR_USER:-$(GHCR_USER)}" garden test --env local

garden-down:
	garden cleanup env --env local

scenario-seed:
	cargo run --manifest-path dependency-graph-container/Cargo.toml -- scenario import --url $(API_BASE_URL) --file $(SCENARIO_FILE) --replace

scenario-export:
	cargo run --manifest-path dependency-graph-container/Cargo.toml -- scenario export --url $(API_BASE_URL) --format yaml

scenario-prompts:
	cargo run --manifest-path dependency-graph-container/Cargo.toml -- scenario generate-prompts --scenario $(SCENARIO_FILE) --assertions $(ASSERTIONS_FILE) --output $(PROMPTS_OUTPUT)

scenario-check:
	cargo run --manifest-path dependency-graph-container/Cargo.toml -- scenario check --url $(API_BASE_URL) --scenario $(SCENARIO_FILE) --assertions $(ASSERTIONS_FILE)

scenario-check-behavioral:
	cargo run --manifest-path dependency-graph-container/Cargo.toml -- scenario check --url $(API_BASE_URL) --scenario $(SCENARIO_FILE) --assertions $(ASSERTIONS_FILE) --behavioral-only

ui-install:
	cd ui && npm install

ui: ui-dev
ui-dev:
	cd ui && API_TARGET=$(UI_API_TARGET) npm run dev

ui-build:
	cd ui && npm run build

ui-preview:
	cd ui && npm run build && API_TARGET=$(UI_API_TARGET) npm run preview

ui-test:
	cd ui && npm test

