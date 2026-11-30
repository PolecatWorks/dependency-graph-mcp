# Spec 01: Developer Tooling, CLI, Configuration Loader & Typed Errors

**Status:** `complete`
**Derived From:**
* [Backend Foundations](../architecture/backend-foundations.md)
* [AGENTS.md](../../AGENTS.md)

## Objective
Establish the Rust crate skeleton (`dependency-graph-container/`), standardized root `Makefile`, `clap` derive CLI (`src/cli.rs`), centralized fail-fast `AppConfig` loader (`src/config.rs`) with `DEPGRAPH_BE__` environment overrides and `--secrets-dir` file-based secret resolution, `LoggingConfig` (`src/logging.rs`), and modular `thiserror` typed error enums.

---

## Detailed Requirements & Contracts

### 1. Crate Layout & Dependencies (`dependency-graph-container/Cargo.toml`)
- Package name: `dependency-graph-mcp` (binary `app` or `dependency-graph-mcp` — keep binary name `app` for Dockerfile parity with `PolecatWorks/Graphrag`, or explicit `[[bin]] name = "app"`).
- Edition: `2024`.
- Core crates for Spec 01:
  - `clap = { version = "4", features = ["derive"] }`
  - `figment = { version = "0.10", features = ["yaml", "env"] }`
  - `figment_file_provider_adapter = "~0.1"`
  - `serde = { version = "1", features = ["derive"] }`
  - `serde_json = "1"`
  - `thiserror = "2"`
  - `tracing = "0.1"`
  - `tracing-subscriber = { version = "0.3", features = ["env-filter"] }`
  - `url = { version = "2.5", features = ["serde"] }`
- Dev-dependencies: `tempfile = "3"`, `rstest = "0.27"`.

### 2. Root `Makefile`
- Default variables:
  - `CONFIG_FILE ?= dependency-graph-container/config.yaml`
  - `DATABASE_URL ?= postgres://postgres:mysecretpassword@localhost:5432/dependency_graph`
  - `BACKEND_PORT ?= 8080`
  - `BACKEND_HEALTH_PORT ?= 8079`
  - `ROBOT_REPORT_DIR ?= integration-tests/reports`
- Targets (with `dg-be-*` aliases matching `Graphrag`):
  - `help`: Lists all targets.
  - `kill-ports`: Frees `8080` and `8079`.
  - `dev` / `dg-be-dev`: Runs `cargo run --manifest-path dependency-graph-container/Cargo.toml -- serve -c $(CONFIG_FILE)`.
  - `watch` / `dg-be-watch`: Runs `cd dependency-graph-container && DEPGRAPH_BE__LOGGING__LEVEL=debug cargo watch -w src -w config.yaml -x "run -- serve -c config.yaml"`.
  - `migrate` / `dg-be-migrate`: Ensures `sqlx-cli` is installed, runs `sqlx database create` and `sqlx migrate run`.
  - `test` / `dg-be-test`: Runs `cd dependency-graph-container && cargo test -- --test-threads=1`.
  - `test-robot` / `robot-test`: Runs `./integration-tests/run-tests-local.sh`.
  - `docker` / `build-docker`, `docker-run`, `helm-lint`, `garden-up`, `garden-test`, `garden-down`.

### 3. CLI (`src/cli.rs`)
```rust
#[derive(Debug, Clone, PartialEq, clap::Parser)]
#[command(name = "dependency-graph-mcp", version, about = "Dependency Graph MCP HTTP Server")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Clone, PartialEq, clap::Subcommand)]
pub enum Commands {
    /// Print application name and version and exit
    Version,

    /// Start the HTTP MCP server and HaMS health sidecar
    Serve(ServeArgs),
}

#[derive(Debug, Clone, PartialEq, clap::Args)]
pub struct ServeArgs {
    /// Path to YAML configuration file
    #[arg(short = 'c', long = "config", value_name = "FILE")]
    pub config: std::path::PathBuf,

    /// Optional base directory for file-based secrets (username_file / password_file)
    #[arg(short = 's', long = "secrets-dir", value_name = "DIR")]
    pub secrets_dir: Option<std::path::PathBuf>,
}
```
- `app version` prints `<pkg_name> <pkg_version>` (e.g., `dependency-graph-mcp 0.1.0`) and exits `0` without loading config or connecting to PostgreSQL.
- `app serve -c <FILE>` requires `--config` (no `Option<PathBuf>` and no silent fallback path) per `AGENTS.md`.

### 4. Centralized Configuration (`src/config.rs`) & Domain Configs
- `AppConfig` composes:
  - `api_prefix: String` (e.g., `"/api/dependency-graph/v1"`)
  - `server_host: String`
  - `server_port: u16`
  - `database: DatabaseConfig` (owned by `src/db.rs`)
  - `hams: HamsConfig` (owned by `src/hams_tools.rs` / `hams::config::HamsConfig`)
  - `mcp: McpConfig` (owned by `src/mcp/mod.rs`)
  - `logging: LoggingConfig` (owned by `src/logging.rs`)
- No `#[serde(default)]` for required operational fields.
- Loading order in `AppConfig::load(config_path: &Path, secrets_dir: Option<&Path>) -> Result<Self, figment::Error>`:
  1. `Yaml::file(config_path)` wrapped with `FileAdapter` if `secrets_dir` is provided (or resolving `username_file` / `password_file` relative to `secrets_dir`).
  2. `Env::prefixed("DEPGRAPH_BE__").split("__")`
- Validation (`AppConfig::validate(&self) -> Result<(), ConfigError>`):
  - Rejects `server_host.trim().is_empty()` (`ConfigError::EmptyServerHost`).
  - Rejects `server_port == 0` (`ConfigError::ZeroServerPort`).
  - Rejects `api_prefix` that is empty, does not start with `'/'`, or ends with `'/'` when `len() > 1` (`ConfigError::InvalidApiPrefix`).
  - Delegates to `self.database.validate()?`, `self.mcp.validate()?`, `self.logging.validate()?`.
- `ConfigError` (`thiserror::Error`):
  - Wraps `DatabaseError`, `McpError`, and `LoggingError` via `#[error(transparent)]` and `#[from]`.

### 5. Logging (`src/logging.rs`)
- `LoggingConfig { pub level: String, pub filter: Option<String> }`
- `LoggingError` (`thiserror::Error`): `EmptyLevel`, `InvalidFilter(String)`.
- `validate()` rejects empty/unrecognized log levels (`trace`, `debug`, `info`, `warn`, `error`) and validates that `build_env_filter()` parses cleanly into `tracing_subscriber::EnvFilter`.

### 6. Default Local Config (`dependency-graph-container/config.yaml`)
```yaml
database:
  url: "postgres://postgres:mysecretpassword@localhost:5432/dependency_graph"
  pool_size: 10
  timeout_seconds: 30
api_prefix: "/api/dependency-graph/v1"
server_host: "127.0.0.1"
server_port: 8080
hams:
  address: "127.0.0.1:8079"
  name: "dependency-graph-mcp"
  version: "0.1.0"
  logging: true
mcp:
  enabled: true
  server_name: "dependency-graph-mcp"
  instructions: "Dependency Graph MCP Server for modeling application crate dependencies, deployment topologies, and common-mode failure risk analysis."
logging:
  level: "info"
```

---

## Test Strategy (TDD)

### Unit Tests
1. **`src/cli.rs`**:
   - Parses `app version` into `Commands::Version`.
   - Parses `app serve -c config.yaml` and `app serve --config /path/to/config.yaml --secrets-dir /run/secrets` into `Commands::Serve(...)`.
   - Fails cleanly when no subcommand is provided or when `serve` omits `-c/--config`.
2. **`src/config.rs`**:
   - Loads valid YAML from a temporary file and passes `validate()`.
   - Verifies `DEPGRAPH_BE__SERVER_PORT` and `DEPGRAPH_BE__LOGGING__LEVEL` override YAML values.
   - Rejects `server_port = 0`, empty `server_host`, invalid `api_prefix` (`""`, `"api/v1"`, `"/api/v1/"`).
   - Verifies delegated validation errors propagate typed `DatabaseError`, `McpError`, and `LoggingError`.
3. **`src/logging.rs`**:
   - Accepts valid levels (`trace`, `debug`, `info`, `warn`, `error`) and custom `EnvFilter` strings.
   - Rejects empty level, invalid level string, and malformed filter directives.

### Verification Gate
- `make test` passes cleanly with zero compiler warnings.
