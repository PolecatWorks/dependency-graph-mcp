.PHONY: help all dev watch dg-be-watch dg-be-dev dg-be-migrate dg-be-test dg-be-docker dg-be-docker-run \
        migrate test test-robot robot-test docker build-docker docker-run helm-lint \
        garden-up garden-test garden-down kill-ports

CONFIG_FILE ?= dependency-graph-container/config.yaml
DATABASE_URL ?= postgres://postgres:mysecretpassword@localhost:5432/dependency_graph

BACKEND_PORT ?= 8080
BACKEND_HEALTH_PORT ?= 8079
ROBOT_REPORT_DIR ?= integration-tests/reports

all: build-docker

help:
	@echo "Dependency Graph MCP Make Targets:"
	@echo "  help                     - Display this help message"
	@echo "  dev                      - Run Rust backend dev server (alias for dg-be-dev)"
	@echo "  dg-be-dev                - Run Rust backend dev server with port cleanup"
	@echo "  watch                    - Run Rust backend with cargo watch (alias for dg-be-watch)"
	@echo "  dg-be-watch              - Run Rust backend with cargo watch auto-recompilation"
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
	@echo "  garden-up                - Deploy environment via Garden"
	@echo "  garden-test              - Run Garden integration tests"
	@echo "  garden-down              - Tear down Garden environment"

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

migrate: dg-be-migrate
dg-be-migrate:
	@if ! command -v sqlx >/dev/null 2>&1; then \
		echo "sqlx could not be found, installing..."; \
		cargo install sqlx-cli --no-default-features --features rustls,postgres; \
	fi
	sqlx database create --database-url $(DATABASE_URL)
	cd dependency-graph-container && sqlx migrate run --database-url $(DATABASE_URL)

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
	garden deploy --env local

garden-test:
	garden test --env local

garden-down:
	garden cleanup env --env local
